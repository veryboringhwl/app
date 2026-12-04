use crate::context::AppContext;
use crate::error::Result;

pub mod apply;
mod config;
mod daemon;
mod dev;
mod init;
mod install_recommended;
mod link;
pub mod pkg;
mod restore;
mod self_update;
mod sync;
mod uninstall;

pub use config::{ConfigAction, ConfigPath};
pub use daemon::DaemonAction;
pub use pkg::PkgAction;
pub use sync::{ChecksumSource, SyncTarget};

#[derive(Debug, Clone)]
pub enum Command {
    Apply,
    InstallRecommended,
    Config(ConfigAction),
    Daemon(DaemonAction),
    Dev,
    Restore,
    Init,
    Link(String),
    Pkg(PkgAction),
    SelfUpdate,
    Sync(SyncTarget),
    Uninstall,
}

pub fn dispatch(cmd: &Command, ctx: &AppContext) -> Result<()> {
    match cmd {
        Command::Apply => apply::run(ctx),
        Command::InstallRecommended => install_recommended::run(ctx),
        Command::Config(action) => match action {
            ConfigAction::Show => config::run(ctx),
            ConfigAction::OpenFolder => config::open_folder(ctx),
            ConfigAction::Print(path) => {
                config::print_path(ctx, *path);
                Ok(())
            }
        },
        Command::Daemon(action) => match action {
            DaemonAction::Start => daemon::start(),
            DaemonAction::Stop => daemon::stop(),
            DaemonAction::Install => daemon::install(),
            DaemonAction::Uninstall => daemon::uninstall(),
            DaemonAction::Status => daemon::status(),
        },
        Command::Dev => dev::run(ctx),
        Command::Restore => restore::run(ctx),
        Command::Init => init::run(ctx),
        Command::Link(uri) => link::run(ctx, uri),
        Command::Pkg(action) => {
            pkg::run(ctx, action)?;
            if matches!(action, PkgAction::Uninstall { .. }) {
                tracing::info!("{}", crate::fl!("module-uninstalled"));
            }
            Ok(())
        }
        Command::SelfUpdate => self_update::run(),
        Command::Sync(target) => sync::run(ctx, target),
        Command::Uninstall => uninstall::run(ctx),
    }
}
