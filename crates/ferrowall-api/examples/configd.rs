//! Prints what configd answers to an action through ferrowall's client, to compare on an
//! OPNsense system with `configctl -- <action>`.
//!
//!     configd interface list ifconfig

use std::process::ExitCode;

use ferrowall_api::backend::Configd;
use ferrowall_model::Backend;

fn main() -> ExitCode {
    let action: Vec<String> = std::env::args().skip(1).collect();
    match Configd::installed().configd_run(&action.join(" ")) {
        Ok(answer) => {
            print!("{answer}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
