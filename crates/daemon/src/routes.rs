use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{any, get, post};
use spicetify::ModuleService;
use spicetify::commands::protocol;
use tokio_stream::StreamExt;
use tower_http::cors::{AllowHeaders, AllowOrigin, CorsLayer, ExposeHeaders};

use crate::server::DaemonState;
use crate::{health, proxy};

pub const ALLOWED_ORIGIN: &str = "https://xpui.app.spotify.com";

fn cors_layer() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::exact(HeaderValue::from_static(ALLOWED_ORIGIN)))
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE, Method::PATCH])
        .allow_headers(AllowHeaders::mirror_request())
        .expose_headers(ExposeHeaders::any())
        .allow_private_network(true)
        .max_age(Duration::from_hours(24))
}

pub fn build(state: Arc<DaemonState>) -> Router {
    Router::new()
        .route("/health", get(health::handler))
        .route("/catalog", get(catalog_handler))
        .route("/modules/disable-plan", get(disable_plan_handler))
        .route("/modules/updates", get(updates_handler))
        .route("/modules/update", post(update_handler))
        .route("/rpc", get(ws_handler))
        .route("/shutdown", post(shutdown_handler))
        .route("/proxy", get(proxy::status))
        .route("/proxy/{*url}", any(proxy::handler))
        .layer(cors_layer())
        .with_state(state)
}

pub(crate) fn error_response(
    status: StatusCode,
    message: impl Into<String>,
) -> axum::response::Response {
    (status, Json(serde_json::json!({ "error": message.into() }))).into_response()
}

fn catalog_unavailable(error: &anyhow::Error) -> axum::response::Response {
    tracing::warn!(error = %error, "failed to load module catalog");
    error_response(StatusCode::SERVICE_UNAVAILABLE, format!("{error:#}"))
}

async fn catalog_handler(
    State(state): State<Arc<DaemonState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !renderer_request(&headers) {
        tracing::warn!("catalog request rejected: not a local renderer request");
        return error_response(StatusCode::FORBIDDEN, "forbidden");
    }

    if let Err(error) = state.ensure_catalog().await {
        return catalog_unavailable(&error);
    }

    let catalog = state.catalog.read().await;
    let Some(catalog) = catalog.as_ref() else {
        return catalog_unavailable(&anyhow::anyhow!("module catalog is not loaded"));
    };

    Json(catalog.snapshot()).into_response()
}

async fn disable_plan_handler(
    State(state): State<Arc<DaemonState>>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !renderer_request(&headers) {
        tracing::warn!("disable-plan request rejected: not a local renderer request");
        return error_response(StatusCode::FORBIDDEN, "forbidden");
    }

    let Some(id) = query.get("id") else {
        return error_response(StatusCode::BAD_REQUEST, "missing id");
    };

    let ctx = state.ctx.load_full();
    match ModuleService::new(&ctx.config_root).disable_plan(id) {
        Ok(dependants) => Json(serde_json::json!({ "dependants": dependants })).into_response(),
        Err(error) => {
            tracing::warn!(%error, "failed to plan module disable");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "failed to plan disable")
        }
    }
}

async fn updates_handler(
    State(state): State<Arc<DaemonState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !renderer_request(&headers) {
        return error_response(StatusCode::FORBIDDEN, "forbidden");
    }
    if let Err(error) = state.ensure_catalog().await {
        return catalog_unavailable(&error);
    }

    let ctx = state.ctx.load_full();
    let catalog = state.catalog.read().await;
    let Some(catalog) = catalog.as_ref() else {
        return catalog_unavailable(&anyhow::anyhow!("module catalog is not loaded"));
    };

    match ModuleService::new(&ctx.config_root).updates(catalog) {
        Ok(updates) => Json(updates).into_response(),
        Err(error) => {
            tracing::warn!(%error, "failed to read module updates");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "failed to read updates")
        }
    }
}

async fn update_handler(
    State(state): State<Arc<DaemonState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !renderer_request(&headers) {
        return error_response(StatusCode::FORBIDDEN, "forbidden");
    }
    if let Err(error) = state.ensure_catalog().await {
        return catalog_unavailable(&error);
    }

    let ctx = state.ctx.load_full();
    let catalog = state.catalog.read().await;
    let Some(catalog) = catalog.as_ref() else {
        return catalog_unavailable(&anyhow::anyhow!("module catalog is not loaded"));
    };

    match ModuleService::new(&ctx.config_root).update_all(catalog) {
        Ok(updates) => Json(updates).into_response(),
        Err(error) => {
            tracing::warn!(%error, "failed to apply module updates");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "failed to update modules")
        }
    }
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<DaemonState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !host_allowed(&headers) {
        tracing::warn!("WebSocket connection rejected: host not allowed");
        return error_response(StatusCode::FORBIDDEN, "host not allowed");
    }

    let origin = headers.get("origin").and_then(|value| value.to_str().ok());
    if origin != Some(ALLOWED_ORIGIN) {
        tracing::warn!(?origin, "WebSocket connection rejected: origin not allowed");
        return error_response(StatusCode::FORBIDDEN, "origin not allowed");
    }

    ws.on_upgrade(move |socket| handle_ws(socket, state))
}

async fn handle_ws(mut socket: WebSocket, state: Arc<DaemonState>) {
    while let Some(Ok(msg)) = socket.next().await {
        if let Message::Text(text) = msg {
            tracing::info!("{}", spicetify::fl!("rpc-received", msg = text.as_str()));

            let request = match protocol::Request::parse(&text) {
                Ok(request) => request,
                Err(error) => {
                    tracing::warn!(error = %error, "invalid daemon request");
                    continue;
                }
            };

            if request.needs_catalog()
                && let Err(error) = state.ensure_catalog().await
            {
                tracing::warn!(error = %error, "failed to refresh module catalog");
            }

            let catalog = state.catalog.read().await.clone();
            let ctx = state.ctx.load_full();
            let success = request.success_frame();
            let failure = request.failure_frame();
            let result =
                tokio::task::spawn_blocking(move || request.execute(&ctx, catalog.as_ref())).await;

            let frame = match result {
                Ok(Ok(())) => success,
                Ok(Err(error)) => {
                    tracing::warn!("{}", spicetify::fl!("protocol-error", err = error.to_string()));
                    failure
                }
                Err(error) => {
                    tracing::warn!(error = %error, "protocol task failed");
                    failure
                }
            };
            if let Err(error) = socket.send(Message::Text(frame.into())).await {
                tracing::warn!(error = %error, "failed to send ws message");
            }
        }
    }
}

async fn shutdown_handler(
    State(state): State<Arc<DaemonState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !client_request(&headers) {
        tracing::warn!("shutdown rejected: not a local client request");
        return error_response(StatusCode::FORBIDDEN, "forbidden");
    }

    tracing::info!("{}", spicetify::fl!("shutdown-requested"));
    state.shutdown.notify_waiters();
    (StatusCode::ACCEPTED, spicetify::fl!("daemon-stopping-resp")).into_response()
}

pub(crate) fn host_allowed(headers: &HeaderMap) -> bool {
    let host = headers.get(axum::http::header::HOST).and_then(|value| value.to_str().ok());
    matches!(host, Some("localhost:7967" | "127.0.0.1:7967" | "[::1]:7967"))
}

fn origin_allowed(headers: &HeaderMap) -> bool {
    headers
        .get(axum::http::header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .is_none_or(|origin| origin == ALLOWED_ORIGIN)
}

pub(crate) fn client_request(headers: &HeaderMap) -> bool {
    headers.contains_key(spicetify::daemon::CLIENT_HEADER) && origin_allowed(headers)
}

pub(crate) fn renderer_request(headers: &HeaderMap) -> bool {
    client_request(headers)
        && headers.get(spicetify::daemon::CLIENT_HEADER).and_then(|value| value.to_str().ok())
            == Some("renderer")
}
