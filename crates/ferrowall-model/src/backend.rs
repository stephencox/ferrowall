//! configd, as model fields reach it: `Backend::configdRun()` in the PHP.

use std::fmt::Debug;

use crate::Error;

/// Runs a configd action and returns what it printed. The server's implementation talks
/// to configd's socket; a failure is an error, never an empty answer.
pub trait Backend: Debug + Send + Sync {
    fn configd_run(&self, action: &str) -> Result<String, Error>;
}
