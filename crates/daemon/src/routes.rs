use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{any, get, post};
use spicetify::module::ModuleService;
use tower_http::cors::{AllowHeaders, AllowOrigin, CorsLayer, ExposeHeaders};

use crate::auth;
use crate::response::error_response;
use crate::state::DaemonState;
use crate::{health, proxy, rpc};

fn cors_layer() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::exact(HeaderValue::from_static(auth::ALLOWED_ORIGIN)))
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE, Method::PATCH])
        .allow_headers(AllowHeaders::mirror_request())
        .expose_headers(ExposeHeaders::any())
        .allow_private_network(true)
        .max_age(Duration::from_hours(24))
}

pub(crate) fn build(state: Arc<DaemonState>) -> Router {
    Router::new()
        .route("/health", get(health::handler))
        .route("/catalog", get(catalog_handler))
        .route("/modules/disable-plan", get(disable_plan_handler))
        .route("/modules/updates", get(updates_handler))
        .route("/modules/update", post(update_handler))
        .route("/rpc", get(rpc::ws_handler))
        .route("/shutdown", post(shutdown_handler))
        .route("/proxy", get(proxy::status))
        .route("/proxy/{*url}", any(proxy::handler))
        .layer(cors_layer())
        .with_state(state)
}

fn catalog_unavailable(error: &anyhow::Error) -> axum::response::Response {
    tracing::warn!(error = %error, "failed to load module catalog");
    error_response(StatusCode::SERVICE_UNAVAILABLE, format!("{error:#}"))
}

async fn catalog_handler(
    State(state): State<Arc<DaemonState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !auth::renderer_request(&headers) {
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
    if !auth::renderer_request(&headers) {
        tracing::warn!("disable-plan request rejected: not a local renderer request");
        return error_response(StatusCode::FORBIDDEN, "forbidden");
    }

    let Some(id) = query.get("id") else {
        return error_response(StatusCode::BAD_REQUEST, "missing id");
    };

    let ctx = state.ctx.load_full();
    match ModuleService::new(&ctx.spicetify_dir).disable_plan(id) {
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
    if !auth::renderer_request(&headers) {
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

    match ModuleService::new(&ctx.spicetify_dir).updates(catalog) {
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
    if !auth::renderer_request(&headers) {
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

    match ModuleService::new(&ctx.spicetify_dir).update_all(catalog) {
        Ok(updates) => Json(updates).into_response(),
        Err(error) => {
            tracing::warn!(%error, "failed to apply module updates");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "failed to update modules")
        }
    }
}

async fn shutdown_handler(
    State(state): State<Arc<DaemonState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !auth::client_request(&headers) {
        tracing::warn!("shutdown rejected: not a local client request");
        return error_response(StatusCode::FORBIDDEN, "forbidden");
    }

    tracing::info!("{}", spicetify::fl!("shutdown-requested"));
    state.shutdown.notify_waiters();
    (StatusCode::ACCEPTED, spicetify::fl!("daemon-stopping-resp")).into_response()
}
