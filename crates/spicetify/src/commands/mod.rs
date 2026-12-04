use crate::context::AppContext;
use crate::error::Result;

pub mod apply;
mod config;
mod daemon;
mod dev;
mod init;
pub mod protocol;
mod recommended;
mod restore;
mod self_update;
mod sync;

#[derive(Debug, Clone, Copy)]
pub enum ConfigAction {
    Show,
    OpenFolder,
}

#[derive(Debug, Clone)]
pub enum ChecksumSource {
    Url(String),
    Value(String),
}

#[derive(Debug, Clone)]
pub enum SyncTarget {
    Auto,
    Url { url: String, checksum: Option<ChecksumSource>, allow_unsigned: bool },
}

#[derive(Debug, Clone)]
pub enum Command {
    Apply,
    ApplyAuto,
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
}

#[derive(Debug, Clone, Copy)]
pub enum DaemonAction {
    Start,
    Stop,
    Install,
    Uninstall,
    Status,
}

#[derive(Debug, Clone)]
pub enum PkgAction {
    InstallFromSource { id: String, source: String },
    Uninstall { id: String, cascade: bool },
    Forget { id: String, cascade: bool },
    Enable { id: String },
    Disable { id: String, cascade: bool },
}

pub fn dispatch(cmd: &Command, ctx: &AppContext) -> Result<()> {
    match cmd {
        Command::Apply => apply::run(ctx),
        Command::ApplyAuto => apply::run_auto(ctx),
        Command::InstallRecommended => recommended::run(ctx),
        Command::Config(action) => match action {
            ConfigAction::Show => config::run(ctx),
            ConfigAction::OpenFolder => config::open_folder(ctx),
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
        Command::Link(uri) => protocol::handle_link(ctx, uri),
        Command::Pkg(action) => match action {
            PkgAction::InstallFromSource { id, source } => {
                crate::module::install_from_source(&ctx.config_root, id, source)
            }
            PkgAction::Uninstall { id, cascade } => {
                run_pkg_action(ctx, protocol::Action::Uninstall, id, *cascade)?;
                tracing::info!("{}", crate::fl!("module-uninstalled"));
                Ok(())
            }
            PkgAction::Forget { id, cascade } => {
                run_pkg_action(ctx, protocol::Action::Forget, id, *cascade)
            }
            PkgAction::Enable { id } => run_pkg_action(ctx, protocol::Action::Enable, id, false),
            PkgAction::Disable { id, cascade } => {
                run_pkg_action(ctx, protocol::Action::Disable, id, *cascade)
            }
        },
        Command::Sync(target) => sync::run(ctx, target),
        Command::SelfUpdate => self_update::run(),
    }
}

fn run_pkg_action(
    ctx: &AppContext,
    action: protocol::Action,
    id: &str,
    cascade: bool,
) -> Result<()> {
    protocol::execute(ctx, action, &id_params(id, cascade), protocol::Transport::Cli)
}

fn id_params(id: &str, cascade: bool) -> Vec<(String, String)> {
    let mut params = vec![("id".to_string(), id.to_string())];
    if cascade {
        params.push(("cascade".to_string(), "true".to_string()));
    }
    params
}
