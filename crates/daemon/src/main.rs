#![windows_subsystem = "windows"]

mod auth;
mod auto_apply;
mod health;
mod logging;
mod proxy;
mod response;
mod routes;
mod rpc;
mod server;
mod state;
mod watcher;

fn main() {
    if std::env::args().any(|arg| arg == "--version" || arg == "-V") {
        println!("{}", spicetify::VERSION);
        return;
    }

    spicetify::locale::localize();

    let spicetify_dir = spicetify::platform::default_spicetify_dir();
    let log_path = spicetify_dir.join("daemon.log");
    if let Err(error) = logging::init_for_file(&log_path) {
        eprintln!("failed to initialize daemon logging: {error}");
    }

    std::panic::set_hook(Box::new(|info| {
        tracing::error!("panic: {info}");
    }));

    if let Err(error) = server::run() {
        tracing::error!("daemon fatal error: {error:#}");
        std::process::exit(1);
    }
}
