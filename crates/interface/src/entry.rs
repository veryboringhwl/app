use std::io::IsTerminal;

use anyhow::Result;
use i18n_embed_fl as _;
use spicetify::fl;

use crate::{cli, tui};

pub fn run() {
    spicetify::locale::localize();

    if let Err(err) = run_inner() {
        eprintln!("{} {err:#}", fl!("fatal-prefix"));
        std::process::exit(1);
    }
}

fn run_inner() -> Result<()> {
    let cli = cli::parse();
    spicetify::update::startup_cleanup();

    match cli.command.clone() {
        Some(command) => cli::run_command(&cli, command),
        None if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() => tui::run(
            cli.mirror,
            cli.spotify_data_dir.as_deref(),
            cli.spotify_exec.as_deref(),
            cli.offline_bnk_dir.as_deref(),
        ),
        None => cli::print_help(),
    }
}
