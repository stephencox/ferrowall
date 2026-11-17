//! The ferrowall server: the API and web UI for an OPNsense system.
#![forbid(unsafe_code)]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use ferrowall_api::backend::Configd;
use ferrowall_api::{endpoints, router, server, AppState};
use ferrowall_model::Config;

const USAGE: &str = "usage: ferrowall [--listen <addr:port>] [--no-tls] [--app <dir>] [--config <file>] [--ui <dir>] [--locale-dir <dir>]\n       ferrowall --version";

struct Options {
    listen: SocketAddr,
    tls: bool,
    app_dir: PathBuf,
    config_path: PathBuf,
    ui_dir: Option<PathBuf>,
    locale_dir: PathBuf,
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        listen: SocketAddr::from(([0, 0, 0, 0], 8443)),
        tls: true,
        app_dir: PathBuf::from("/usr/local/opnsense/mvc/app"),
        config_path: PathBuf::from("/conf/config.xml"),
        ui_dir: None,
        locale_dir: PathBuf::from("/usr/local/share/locale"),
    };
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--listen" => {
                options.listen = value()?
                    .parse()
                    .map_err(|_| "--listen needs addr:port".to_string())?
            }
            "--no-tls" => options.tls = false,
            "--app" => options.app_dir = PathBuf::from(value()?),
            "--config" => options.config_path = PathBuf::from(value()?),
            "--ui" => options.ui_dir = Some(PathBuf::from(value()?)),
            "--locale-dir" => options.locale_dir = PathBuf::from(value()?),
            _ => return Err(format!("unknown option {arg}")),
        }
    }
    Ok(options)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--version") {
        println!("ferrowall {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let options = match options(args.into_iter()) {
        Ok(options) => options,
        Err(err) => {
            eprintln!("ferrowall: {err}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("ferrowall: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(options: Options) -> std::io::Result<()> {
    let tls = if options.tls {
        let config = Config::open(&options.config_path).map_err(std::io::Error::other)?;
        Some(server::tls_config(&config.document)?)
    } else {
        None
    };
    let mut state = AppState::new(
        options.app_dir,
        options.config_path,
        options.ui_dir,
        tls.is_some(),
        Configd::installed(),
    );
    state.locale_dir = options.locale_dir;
    let state = Arc::new(state);
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        tokio::spawn(collect_sessions(Arc::clone(&state)));
        let listener = tokio::net::TcpListener::bind(options.listen).await?;
        server::serve(router(state, endpoints()), listener, tls).await
    })
}

/// PHP's session garbage collection (`session.gc_maxlifetime`, the web GUI's session
/// timeout): at start, then every ten minutes.
async fn collect_sessions(state: Arc<AppState>) {
    let mut every = tokio::time::interval(std::time::Duration::from_secs(600));
    loop {
        every.tick().await;
        let timeout = state.document().await.map_or(14400, |doc| {
            ferrowall_api::base::controller_root::session_timeout(&doc)
        });
        let sessions = state.sessions.clone();
        let _ = tokio::task::spawn_blocking(move || {
            sessions.collect_garbage(std::time::Duration::from_secs(timeout.unsigned_abs()))
        })
        .await;
    }
}
