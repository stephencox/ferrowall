#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use opn_api::App;
use opn_model::{coverage_dir, Model};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("coverage") => {
            let dir = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp/opnsense-core/src/opnsense/mvc/app/models"));
            let coverage = coverage_dir(&dir);
            println!(
                "parsed {} model files from {}",
                coverage.parsed,
                dir.display()
            );
            println!("failed {}", coverage.failed.len());
            for (path, message) in &coverage.failed {
                println!("  {path}: {message}");
            }
            println!("known field types:");
            for (name, count) in &coverage.known {
                println!("  {count:5} {name}");
            }
            println!("carried as text, not validated:");
            for (name, count) in &coverage.opaque {
                println!("  {count:5} {name}");
            }
            println!(
                "masks the regex engine could not compile: {}",
                coverage.masks_unsupported
            );
            if coverage.failed.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Some("serve") | None => serve(args),
        Some(other) => {
            eprintln!("unknown command {other}");
            eprintln!(
                "usage: opn-api serve [--config PATH] [--model PATH] [--listen ADDR] [--socket PATH] [--ui DIR] [--sessions PATH]"
            );
            eprintln!("       opn-api coverage [MODELS_DIR]");
            ExitCode::from(2)
        }
    }
}

fn serve(args: impl Iterator<Item = String>) -> ExitCode {
    let mut config = PathBuf::from("fixtures/config.xml");
    let mut model_path = PathBuf::from("fixtures/Cron.xml");
    let mut listen = "127.0.0.1:12745".to_string();
    let mut socket = std::env::var("CONFIGD_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/var/run/configd.socket"));
    let mut ui_dir = None;
    let mut sessions: Option<PathBuf> = None;
    let args: Vec<String> = args.collect();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--config" => {
                index += 1;
                config = PathBuf::from(args.get(index).map(String::as_str).unwrap_or(""));
            }
            "--model" => {
                index += 1;
                model_path = PathBuf::from(args.get(index).map(String::as_str).unwrap_or(""));
            }
            "--listen" => {
                index += 1;
                listen = args.get(index).cloned().unwrap_or(listen);
            }
            "--socket" => {
                index += 1;
                socket = PathBuf::from(args.get(index).map(String::as_str).unwrap_or(""));
            }
            "--ui" => {
                index += 1;
                ui_dir = args.get(index).map(PathBuf::from);
            }
            "--sessions" => {
                index += 1;
                sessions = args.get(index).map(PathBuf::from);
            }
            other => {
                eprintln!("unknown argument {other}");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    let model = match Model::load_file(&model_path) {
        Ok(model) => model,
        Err(err) => {
            eprintln!("model {}: {err}", model_path.display());
            return ExitCode::from(1);
        }
    };
    if !config.exists() {
        eprintln!("config {} does not exist", config.display());
        return ExitCode::from(1);
    }
    // One session file per listen address, so instances side by side keep their own.
    let sessions = sessions.unwrap_or_else(|| {
        let dir = if std::path::Path::new("/var/run").is_dir() { PathBuf::from("/var/run") } else { std::env::temp_dir() };
        let name: String = listen.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        dir.join(format!("opn-api-sessions-{name}.json"))
    });
    let app = App::enforced(config, model, socket, ui_dir).persist_sessions(sessions);
    let router = app.router();
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::from(1);
        }
    };
    println!("cron api listening on http://{listen}");
    if let Err(err) = runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(&listen).await?;
        // The peer address feeds the group `source_networks` check of the ACL.
        axum::serve(listener, router.into_make_service_with_connect_info::<std::net::SocketAddr>()).await
    }) {
        eprintln!("{err}");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
