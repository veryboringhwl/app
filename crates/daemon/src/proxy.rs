use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_encode};
use tokio_stream::StreamExt;

use crate::auth::{host_allowed, renderer_request};
use crate::response::error_response;
use crate::state::DaemonState;

const MAX_REQUEST_BODY: usize = 8 * 1024 * 1024;
const MAX_RESPONSE_BODY: usize = 16 * 1024 * 1024;

pub(crate) const PATH_ESCAPE: &AsciiSet =
    &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                                  (KHTML, like Gecko) Chrome/148.0.0.0 Safari/537.36";

const INFRA_HEADERS: &[&str] = &[
    "x-spicetify-client",
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
    "forwarded",
    "x-real-ip",
    "content-length",
];

const SENSITIVE_HEADERS: &[&str] = &["cookie", "authorization", "proxy-authorization"];

pub(crate) async fn status() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "message": format!("Proxy is working as expected (v{})", spicetify::VERSION)
    }))
}

pub(crate) async fn handler(
    State(_state): State<Arc<DaemonState>>,
    Path(url): Path<String>,
    method: Method,
    headers: HeaderMap,
    request: Request,
) -> Response {
    if method == Method::OPTIONS {
        return StatusCode::NO_CONTENT.into_response();
    }

    if !host_allowed(&headers) || !renderer_request(&headers) {
        tracing::warn!("proxy rejected request: not a renderer request");
        return error_response(StatusCode::FORBIDDEN, "forbidden".to_string());
    }

    let Ok(target) = url::Url::parse(&url) else {
        tracing::warn!(%url, "proxy received invalid URL");
        return error_response(StatusCode::BAD_REQUEST, spicetify::fl!("proxy-invalid-url"));
    };
    if !matches!(target.scheme(), "http" | "https") {
        tracing::warn!(%target, "proxy rejected non-http(s) URL");
        return error_response(StatusCode::BAD_REQUEST, spicetify::fl!("proxy-invalid-url"));
    }
    let Some(host) = target.host_str() else {
        tracing::warn!(%target, "proxy rejected URL without a host");
        return error_response(StatusCode::BAD_REQUEST, spicetify::fl!("proxy-invalid-url"));
    };
    if spicetify::net::is_private_host(host) {
        tracing::warn!(%target, "proxy rejected private host");
        return error_response(StatusCode::BAD_REQUEST, spicetify::fl!("proxy-invalid-url"));
    }

    let port = target.port_or_known_default().unwrap_or(443);
    let Ok(resolved) = tokio::net::lookup_host((host, port)).await else {
        tracing::warn!(%target, "proxy failed to resolve host");
        return error_response(StatusCode::BAD_GATEWAY, spicetify::fl!("proxy-request-failed"));
    };
    let addrs: Vec<_> = resolved.collect();
    let Some(addr) = addrs.first().copied() else {
        tracing::warn!(%target, "proxy resolved host to no addresses");
        return error_response(StatusCode::BAD_GATEWAY, spicetify::fl!("proxy-request-failed"));
    };
    if addrs.iter().any(|addr| spicetify::net::is_private_ip(addr.ip())) {
        tracing::warn!(%target, "proxy rejected host that resolves to a private address");
        return error_response(StatusCode::BAD_REQUEST, spicetify::fl!("proxy-invalid-url"));
    }

    let client = match spicetify::http::proxy_client_for(host, addr) {
        Ok(client) => client,
        Err(error) => {
            tracing::warn!(%target, %error, "failed to build pinned proxy client");
            return error_response(StatusCode::BAD_GATEWAY, spicetify::fl!("proxy-request-failed"));
        }
    };

    let Ok(body_bytes) = axum::body::to_bytes(request.into_body(), MAX_REQUEST_BODY).await else {
        tracing::warn!(%target, "proxy request body exceeds {} bytes limit", MAX_REQUEST_BODY);
        return error_response(StatusCode::PAYLOAD_TOO_LARGE, spicetify::fl!("proxy-invalid-body"));
    };

    let upstream = build_upstream_request(&client, method, &target, body_bytes, &headers);

    let Ok(upstream) = upstream.send().await else {
        tracing::warn!(%target, "upstream proxy request failed");
        return error_response(StatusCode::BAD_GATEWAY, spicetify::fl!("proxy-request-failed"));
    };

    let status = upstream.status();
    let upstream_headers = upstream.headers().clone();

    if upstream.content_length().is_some_and(|length| length > MAX_RESPONSE_BODY as u64) {
        tracing::warn!(%target, "upstream response exceeds the size limit");
        return error_response(StatusCode::BAD_GATEWAY, spicetify::fl!("proxy-request-failed"));
    }

    let mut body = Vec::new();
    let mut stream = upstream.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let Ok(chunk) = chunk else {
            tracing::warn!(%target, "upstream body error");
            return error_response(StatusCode::BAD_GATEWAY, spicetify::fl!("proxy-request-failed"));
        };
        if body.len() + chunk.len() > MAX_RESPONSE_BODY {
            tracing::warn!(%target, "upstream response exceeds the size limit");
            return error_response(StatusCode::BAD_GATEWAY, spicetify::fl!("proxy-request-failed"));
        }
        body.extend_from_slice(&chunk);
    }

    let mut response = match Response::builder().status(status).body(Body::from(body)) {
        Ok(r) => r,
        Err(e) => {
            return error_response(StatusCode::BAD_GATEWAY, format!("response builder error: {e}"));
        }
    };
    apply_response_headers(response.headers_mut(), &upstream_headers);
    response
}

fn build_upstream_request(
    client: &reqwest::Client,
    method: Method,
    target: &url::Url,
    body_bytes: axum::body::Bytes,
    headers: &HeaderMap,
) -> reqwest::RequestBuilder {
    let mut upstream = client.request(method, target.as_str()).body(body_bytes);

    let mut has_user_agent = false;
    for (name, value) in headers {
        if name == "host" || name == "x-set-headers" {
            continue;
        }
        let name_str = name.as_str();
        if INFRA_HEADERS.iter().any(|h| name_str.eq_ignore_ascii_case(h))
            || SENSITIVE_HEADERS.iter().any(|h| name_str.eq_ignore_ascii_case(h))
        {
            continue;
        }
        if name_str.eq_ignore_ascii_case("user-agent") {
            has_user_agent = true;
        }
        upstream = upstream.header(name, value);
    }
    if let Some(raw) = headers.get("x-set-headers")
        && let Ok(raw) = raw.to_str()
        && let Ok(extra) = serde_json::from_str::<HashMap<String, String>>(raw)
    {
        for (k, v) in extra {
            if k.eq_ignore_ascii_case("host")
                || k.eq_ignore_ascii_case("content-length")
                || k.eq_ignore_ascii_case("x-set-headers")
                || k.eq_ignore_ascii_case("x-spicetify-client")
                || SENSITIVE_HEADERS.iter().any(|h| k.eq_ignore_ascii_case(h))
            {
                continue;
            }
            if k.eq_ignore_ascii_case("user-agent") || k.eq_ignore_ascii_case("x-user-agent") {
                has_user_agent = true;
                upstream = upstream.header("User-Agent", if v == "undefined" { "" } else { &v });
            } else {
                upstream =
                    if v == "undefined" { upstream.header(&k, "") } else { upstream.header(&k, v) };
            }
        }
    }
    if !has_user_agent {
        upstream = upstream.header("User-Agent", DEFAULT_USER_AGENT);
    }
    upstream
}

fn apply_response_headers(h: &mut HeaderMap, upstream_headers: &HeaderMap) {
    for (k, v) in upstream_headers {
        let name = k.as_str();
        if name.eq_ignore_ascii_case("set-cookie") || name.starts_with("access-control-") {
            continue;
        }
        drop(h.insert(k, v.clone()));
    }
    let cookie_vals: Vec<_> =
        upstream_headers.get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).collect();
    for val in &cookie_vals {
        if let Ok(v) = HeaderValue::from_str(val)
            && !h.append("x-set-cookie", v)
        {
            tracing::debug!("failed to append x-set-cookie header");
        }
    }
    if let Some(loc) = h.get("location").and_then(|v| v.to_str().ok()) {
        let escaped = percent_encode(loc.as_bytes(), PATH_ESCAPE);
        let redirect = format!("http://{}/proxy/{escaped}", spicetify::daemon_control::bind_addr());
        if let Ok(v) = HeaderValue::from_str(&redirect) {
            drop(h.insert("location", v));
        }
    }
}
