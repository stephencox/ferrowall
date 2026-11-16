//! The ferrowall server: the API and web UI for an OPNsense system.
#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("--version") => {
            println!("ferrowall {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: ferrowall --version");
            ExitCode::from(2)
        }
    }
}
