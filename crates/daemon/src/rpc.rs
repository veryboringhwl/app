use std::sync::Arc;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use spicetify::commands::pkg::{self, CascadeHint, PkgAction, PkgActionName};
use spicetify::context::AppContext;
use spicetify::error::Result;
use spicetify::module::Catalog;
use spicetify::spotify::lifecycle;
use tokio_stream::StreamExt;

use crate::auth;
use crate::response::error_response;
use crate::state::DaemonState;

#[derive(Debug)]
pub(crate) struct Request {
    id: String,
    action: Action,
    query: Vec<(String, String)>,
}

impl Request {
    pub(crate) fn parse(frame: &str) -> Result<Self> {
        let url = url::Url::parse(frame).map_err(|_| anyhow::anyhow!("invalid protocol URI"))?;
        if url.scheme() != "spicetify" {
            anyhow::bail!("unsupported scheme");
        }
        if url.host_str().is_some() {
            anyhow::bail!("daemon frames use spicetify:<request-id>:<action>, not spicetify://");
        }

        let Some((id, name)) = url.path().split_once(':') else {
            anyhow::bail!("missing request id; expected spicetify:<request-id>:<action>");
        };
        if id.is_empty() {
            anyhow::bail!("missing request id; expected spicetify:<request-id>:<action>");
        }

        let action = Action::parse(name).ok_or_else(|| {
            anyhow::anyhow!("unknown action '{name}'; expected one of: {}", Action::names())
        })?;
        let query =
            url.query_pairs().map(|(key, value)| (key.into_owned(), value.into_owned())).collect();

        Ok(Self { id: id.to_string(), action, query })
    }

    #[must_use]
    pub(crate) const fn needs_catalog(&self) -> bool {
        self.action.needs_catalog()
    }

    #[must_use]
    pub(crate) fn success_frame(&self) -> String {
        self.frame(true)
    }

    #[must_use]
    pub(crate) fn failure_frame(&self) -> String {
        self.frame(false)
    }

    pub(crate) fn execute(&self, ctx: &AppContext, catalog: Option<&Catalog>) -> Result<()> {
        match self.action {
            Action::Restart => lifecycle::restart(ctx),
            Action::Pkg(name) => {
                let action = self.pkg_action(name)?;
                pkg::run_with(ctx, &action, catalog, CascadeHint::Wire)
            }
        }
    }

    fn pkg_action(&self, name: PkgActionName) -> Result<PkgAction> {
        let id = require_param(&self.query, "id")?;
        let cascade = self.query.iter().any(|(key, value)| key == "cascade" && value == "true");
        Ok(name.with_params(id, cascade))
    }

    fn frame(&self, ok: bool) -> String {
        format!("spicetify:{}:{}", self.id, u8::from(ok))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Pkg(PkgActionName),
    Restart,
}

impl Action {
    fn parse(name: &str) -> Option<Self> {
        if name == "restart" {
            return Some(Self::Restart);
        }
        PkgActionName::parse(name).map(Self::Pkg)
    }

    fn names() -> String {
        PkgActionName::names_with_restart()
    }

    const fn needs_catalog(self) -> bool {
        match self {
            Self::Pkg(name) => name.needs_catalog(),
            Self::Restart => false,
        }
    }
}

fn require_param(query: &[(String, String)], key: &str) -> Result<String> {
    query
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.clone())
        .ok_or_else(|| anyhow::anyhow!("missing '{key}' query parameter"))
}

pub(crate) async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<DaemonState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !auth::host_allowed(&headers) {
        tracing::warn!("WebSocket connection rejected: host not allowed");
        return error_response(StatusCode::FORBIDDEN, "host not allowed");
    }

    let origin = headers.get("origin").and_then(|value| value.to_str().ok());
    if origin != Some(auth::ALLOWED_ORIGIN) {
        tracing::warn!(?origin, "WebSocket connection rejected: origin not allowed");
        return error_response(StatusCode::FORBIDDEN, "origin not allowed");
    }

    ws.on_upgrade(move |socket| handle_ws(socket, state))
}

async fn handle_ws(mut socket: WebSocket, state: Arc<DaemonState>) {
    while let Some(Ok(message)) = socket.next().await {
        if let Message::Text(text) = message {
            tracing::info!("{}", spicetify::fl!("rpc-received", msg = text.as_str()));

            let request = match Request::parse(&text) {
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
