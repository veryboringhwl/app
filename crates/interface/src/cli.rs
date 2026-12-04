use std::io::{self, Write};

use crate::logging;
use anyhow::Result;
use clap::{CommandFactory, Parser, Subcommand};
use spicetify::commands::{
    ChecksumSource, Command, ConfigAction, ConfigPath, DaemonAction, PkgAction, SyncTarget,
};

#[derive(Debug, Parser)]
#[command(name = "spicetify", version, disable_help_subcommand = true)]
pub(crate) struct SpicetifyCli {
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
    #[command(about = "Restore Spotify and remove Spicetify configuration (requires confirmation)")]
    Uninstall {
        #[arg(long, help = "Skip the confirmation prompt")]
        yes: bool,
    },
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
    #[command(about = "Open the Spicetify directory")]
    Open,
    #[command(about = "Print the path to config.toml")]
    ConfigFile,
    #[command(about = "Print the Spicetify directory")]
    SpicetifyDir,
    #[command(about = "Print the Spotify data directory")]
    SpotifyDataDir,
    #[command(about = "Print the Spotify executable")]
    SpotifyExec,
    #[command(about = "Print the offline.bnk directory")]
    OfflineBnkDir,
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
                    Some(CliConfigAction::ConfigFile) => {
                        ConfigAction::Print(ConfigPath::ConfigFile)
                    }
                    Some(CliConfigAction::SpicetifyDir) => {
                        ConfigAction::Print(ConfigPath::SpicetifyDir)
                    }
                    Some(CliConfigAction::SpotifyDataDir) => {
                        ConfigAction::Print(ConfigPath::SpotifyDataDir)
                    }
                    Some(CliConfigAction::SpotifyExec) => {
                        ConfigAction::Print(ConfigPath::SpotifyExec)
                    }
                    Some(CliConfigAction::OfflineBnkDir) => {
                        ConfigAction::Print(ConfigPath::OfflineBnkDir)
                    }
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
            CliCommand::Uninstall { .. } => Command::Uninstall,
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

    let confirmed = match &command {
        CliCommand::Init { yes: false } => {
            confirm("This will reset all Spicetify configuration. Continue? [y/N] ")?
        }
        CliCommand::Uninstall { yes: false } => confirm(
            "This will restore Spotify and remove all Spicetify configuration and data. \nContinue? [y/N] ",
        )?,
        _ => true,
    };
    if !confirmed {
        return Ok(());
    }

    let ctx = if matches!(command, CliCommand::Init { .. }) {
        spicetify::context::build_fresh_context()?
    } else {
        spicetify::context::build_context(
            cli.spotify_data_dir.as_deref(),
            cli.spotify_exec.as_deref(),
            cli.offline_bnk_dir.as_deref(),
        )?
    };

    spicetify::commands::dispatch(&Command::from(command), &ctx)
}

fn confirm(prompt: &str) -> Result<bool> {
    eprint!("{prompt}");
    io::stderr().flush()?;
    let mut input = String::new();
    if io::stdin().read_line(&mut input)? == 0 {
        return Ok(false);
    }
    Ok(input.trim().eq_ignore_ascii_case("y"))
}

pub(crate) fn print_help() -> Result<()> {
    SpicetifyCli::command().print_help()?;
    println!();
    Ok(())
}
