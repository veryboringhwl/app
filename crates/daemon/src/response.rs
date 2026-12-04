use axum::Json;
use axum::http::StatusCode;
use axum::response::IntoResponse;

pub(crate) fn error_response(
    status: StatusCode,
    message: impl Into<String>,
) -> axum::response::Response {
    (status, Json(serde_json::json!({ "error": message.into() }))).into_response()
}
