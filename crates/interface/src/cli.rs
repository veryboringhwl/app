use std::io::{self, Write};

use anyhow::Result;
use clap::{CommandFactory, Parser, Subcommand};
use i18n_embed_fl as _;
use spicetify::commands::{
    ChecksumSource, Command, ConfigAction, DaemonAction, PkgAction, SyncTarget,
};
use spicetify::logging;

#[derive(Debug, Parser)]
#[command(name = "spicetify", version, disable_help_subcommand = true)]
pub(crate) struct SpicetifyCli {
    #[arg(
        short = 'm',
        long,
        global = true,
        num_args = 0..=1,
        default_missing_value = "true"
    )]
    pub(crate) mirror: Option<bool>,
    #[arg(long, global = true)]
    pub(crate) spotify_data_dir: Option<String>,
    #[arg(long, global = true)]
    pub(crate) spotify_exec: Option<String>,
    #[arg(long, global = true)]
    pub(crate) offline_bnk_dir: Option<String>,

    #[command(subcommand)]
    pub(crate) command: Option<CliCommand>,
}

#[derive(Debug, Clone, Subcommand)]
pub(crate) enum CliCommand {
    #[command(about = "Apply Spicetify patches to Spotify")]
    Apply,
    #[command(name = "install-recommended", about = "Install the catalog's recommended modules")]
    InstallRecommended,
    #[command(about = "Manage Spicetify configuration")]
    Config {
        #[command(subcommand)]
        action: Option<CliConfigAction>,
    },
    #[command(about = "Manage the Spicetify daemon service")]
    #[command(subcommand)]
    Daemon(CliDaemonAction),
    #[command(about = "Enable developer mode (Inspect Element)")]
    Dev,
    #[command(about = "Restore stock Spotify")]
    Restore,
    #[command(about = "Initialize Spicetify (requires confirmation)")]
    Init {
        #[arg(long, help = "Skip the confirmation prompt")]
        yes: bool,
    },
    #[command(about = "Handle a spicetify:// link")]
    Link { uri: String },
    #[command(about = "Manage Spicetify modules")]
    Pkg {
        #[command(subcommand)]
        action: CliPkgAction,
    },
    #[command(about = "Update Spicetify and the daemon to the latest version")]
    SelfUpdate,
    #[command(about = "Update hooks to a specific version")]
    Sync {
        #[arg(long)]
        url: Option<String>,
        #[arg(long, requires = "url", conflicts_with = "checksum_url")]
        checksum: Option<String>,
        #[arg(long, requires = "url", conflicts_with = "checksum")]
        checksum_url: Option<String>,
        #[arg(long, requires = "url")]
        unsafe_url: bool,
    },
}

#[derive(Debug, Clone, Copy, Subcommand)]
pub(crate) enum CliConfigAction {
    #[command(about = "Open the configuration folder")]
    Open,
}

#[derive(Debug, Clone, Copy, Subcommand)]
pub(crate) enum CliDaemonAction {
    #[command(about = "Start the daemon")]
    Start,
    #[command(about = "Stop the daemon")]
    Stop,
    #[command(about = "Install the daemon service")]
    Install,
    #[command(about = "Uninstall the daemon service")]
    Uninstall,
    #[command(about = "Check daemon status")]
    Status,
}

#[derive(Debug, Clone, Subcommand)]
pub(crate) enum CliPkgAction {
    #[command(about = "Install a package from a local path or URL")]
    Install {
        id: String,
        #[arg(value_name = "SOURCE", help = "Local path or https:// URL")]
        source: String,
    },
    #[command(about = "Uninstall a package and disable enabled dependants")]
    Uninstall {
        id: String,
        #[arg(long, help = "Disable enabled dependants without stopping")]
        cascade: bool,
    },
    #[command(about = "Forget a stored package version and disable enabled dependants")]
    Forget {
        id: String,
        #[arg(long, help = "Disable enabled dependants without stopping")]
        cascade: bool,
    },
    #[command(about = "Enable a package")]
    Enable { id: String },
    #[command(about = "Disable a package and any enabled dependants")]
    Disable {
        id: String,
        #[arg(long, help = "Disable enabled dependants without stopping")]
        cascade: bool,
    },
}

impl From<CliCommand> for Command {
    fn from(c: CliCommand) -> Self {
        match c {
            CliCommand::Apply => Command::Apply,
            CliCommand::InstallRecommended => Command::InstallRecommended,
            CliCommand::Config { action } => {
                let action = match action {
                    Some(CliConfigAction::Open) => ConfigAction::OpenFolder,
                    None => ConfigAction::Show,
                };
                Command::Config(action)
            }
            CliCommand::Daemon(a) => Command::Daemon(a.into()),
            CliCommand::Dev => Command::Dev,
            CliCommand::Restore => Command::Restore,
            CliCommand::Init { .. } => Command::Init,
            CliCommand::Link { uri } => Command::Link(uri),
            CliCommand::Pkg { action } => Command::Pkg(action.into()),
            CliCommand::SelfUpdate => Command::SelfUpdate,
            CliCommand::Sync { url, checksum, checksum_url, unsafe_url } => {
                Command::Sync(match url {
                    Some(url) => SyncTarget::Url {
                        url,
                        checksum: checksum
                            .map(ChecksumSource::Value)
                            .or_else(|| checksum_url.map(ChecksumSource::Url)),
                        allow_unsigned: unsafe_url,
                    },
                    None => SyncTarget::Auto,
                })
            }
        }
    }
}

impl From<CliDaemonAction> for DaemonAction {
    fn from(a: CliDaemonAction) -> Self {
        match a {
            CliDaemonAction::Start => DaemonAction::Start,
            CliDaemonAction::Stop => DaemonAction::Stop,
            CliDaemonAction::Install => DaemonAction::Install,
            CliDaemonAction::Uninstall => DaemonAction::Uninstall,
            CliDaemonAction::Status => DaemonAction::Status,
        }
    }
}

impl From<CliPkgAction> for PkgAction {
    fn from(a: CliPkgAction) -> Self {
        match a {
            CliPkgAction::Install { id, source } => PkgAction::InstallFromSource { id, source },
            CliPkgAction::Uninstall { id, cascade } => PkgAction::Uninstall { id, cascade },
            CliPkgAction::Forget { id, cascade } => PkgAction::Forget { id, cascade },
            CliPkgAction::Enable { id } => PkgAction::Enable { id },
            CliPkgAction::Disable { id, cascade } => PkgAction::Disable { id, cascade },
        }
    }
}

pub(crate) fn parse() -> SpicetifyCli {
    SpicetifyCli::parse()
}

pub(crate) fn run_command(cli: &SpicetifyCli, command: CliCommand) -> Result<()> {
    logging::init_for_cli()?;

    if let CliCommand::Init { yes: false } = &command {
        eprint!("This will reset all Spicetify configuration. Continue? [y/N] ");
        io::stderr().flush()?;
        let mut input = String::new();
        if io::stdin().read_line(&mut input)? == 0 {
            return Ok(());
        }
        if !input.trim().eq_ignore_ascii_case("y") {
            return Ok(());
        }
    }

    let ctx = if matches!(command, CliCommand::Init { .. }) {
        spicetify::context::build_fresh_context()?
    } else {
        spicetify::context::build_context(
            cli.mirror,
            cli.spotify_data_dir.as_deref(),
            cli.spotify_exec.as_deref(),
            cli.offline_bnk_dir.as_deref(),
        )?
    };

    spicetify::commands::dispatch(&Command::from(command), &ctx)
}

pub(crate) fn print_help() -> Result<()> {
    SpicetifyCli::command().print_help()?;
    println!();
    Ok(())
}
