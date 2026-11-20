//! The Trust helper (`port/files/ferrowall-trust.php`) through configd: OPNsense's own
//! `Trust\Store` makes keys, signs certificates and exports PKCS#12. A call's input is a JSON
//! file written 0600 in a 0700 directory and removed on every path, so no key, CSR or
//! passphrase is ever an argument configd sees or logs: the action is
//! `ferrowall trust '<step>' '<path>'` only.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use crate::{Backend, Error};

static CALLS: AtomicU64 = AtomicU64::new(0);

/// The input file, removed when the call ends however it ends.
struct Input(PathBuf);

impl Drop for Input {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// `escapeshellarg()`.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Runs `step` with `input` and answers the helper's JSON; configd's `Execute error` (the
/// helper refused the step or its input) and an answer that is no JSON are errors.
pub fn call(backend: &dyn Backend, dir: &Path, step: &str, input: &Value) -> Result<Value, Error> {
    helper(backend, dir, "trust", step, input)
}

/// One of ferrowall's helpers (`ferrowall <helper> '<step>' '<path>'`, port/files/ferrowall-
/// <helper>.php) run the same way: its input in a 0600 file in the 0700 `dir`, removed after.
pub fn helper(
    backend: &dyn Backend,
    dir: &Path,
    helper: &str,
    step: &str,
    input: &Value,
) -> Result<Value, Error> {
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    let name = format!(
        "{helper}-{step}-{}-{}.json",
        std::process::id(),
        CALLS.fetch_add(1, Ordering::Relaxed)
    );
    let input_file = Input(dir.join(name));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&input_file.0)?;
    file.write_all(input.to_string().as_bytes())?;
    drop(file);
    let action = format!(
        "ferrowall {helper} {} {}",
        quoted(step),
        quoted(&input_file.0.to_string_lossy())
    );
    let answer = backend.configd_run(&action)?;
    drop(input_file);
    let answer = answer.trim();
    if answer.starts_with("Execute error") {
        return Err(Error::Model(format!("{helper} {step}: {answer}")));
    }
    serde_json::from_str(answer).map_err(|_| Error::Model(format!("{helper} {step}: {answer}")))
}
