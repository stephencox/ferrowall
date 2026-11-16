//! Saves config.xml unchanged through `Config::save()`, to check on an OPNsense VM that a
//! save is filed, logged and picked up by configd exactly like the PHP GUI's.
//!
//!     config_save [config.xml] [username] [uri]

use std::path::PathBuf;
use std::process::ExitCode;

use ferrowall_model::{Config, Revision};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let path = PathBuf::from(args.next().unwrap_or_else(|| "/conf/config.xml".into()));
    let revision = Revision {
        username: args.next().unwrap_or_else(|| "root@127.0.0.1".into()),
        uri: args.next().unwrap_or_else(|| "/api/core/model/test".into()),
        extra: Vec::new(),
    };
    let saved = Config::open(&path).and_then(|mut config| config.save(&revision));
    match saved {
        Ok(backup) => {
            println!("{}", backup.display());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{}: {err}", path.display());
            ExitCode::FAILURE
        }
    }
}
