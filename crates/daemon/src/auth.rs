use axum::http::{HeaderMap, header};

pub(crate) const ALLOWED_ORIGIN: &str = "https://xpui.app.spotify.com";

pub(crate) fn host_allowed(headers: &HeaderMap) -> bool {
    let host = headers.get(header::HOST).and_then(|value| value.to_str().ok());
    matches!(host, Some("localhost:7967" | "127.0.0.1:7967" | "[::1]:7967"))
}

fn origin_allowed(headers: &HeaderMap) -> bool {
    headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .is_none_or(|origin| origin == ALLOWED_ORIGIN)
}

pub(crate) fn client_request(headers: &HeaderMap) -> bool {
    headers.contains_key(spicetify::daemon_control::CLIENT_HEADER) && origin_allowed(headers)
}

pub(crate) fn renderer_request(headers: &HeaderMap) -> bool {
    client_request(headers)
        && headers
            .get(spicetify::daemon_control::CLIENT_HEADER)
            .and_then(|value| value.to_str().ok())
            == Some("renderer")
}
