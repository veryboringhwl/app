pub mod commands;
pub mod context;
pub mod daemon_control;
pub mod error;
pub mod hooks;
pub mod http;
pub mod locale;
pub mod module;
pub mod net;
pub mod platform;
pub mod spotify;
pub mod update;

pub(crate) mod archive;
pub(crate) mod hash;
pub(crate) mod link;
pub(crate) mod process;

#[doc(hidden)]
pub use i18n_embed_fl;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
