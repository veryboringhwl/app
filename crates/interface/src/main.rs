use anyhow as _;
use clap as _;
use crossterm as _;
use i18n_embed_fl as _;
use ratatui as _;
use spicetify as _;
use tokio as _;
use tokio_stream as _;
use tracing as _;

fn main() {
    interface::entry::run();
}
