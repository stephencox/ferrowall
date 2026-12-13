//! configd, as model fields reach it: `Backend::configdRun()` in the PHP.

use std::fmt::Debug;

use crate::Error;

/// Runs a configd action and returns what it printed. The server's implementation talks
/// to configd's socket; a failure is an error, never an empty answer.
pub trait Backend: Debug + Send + Sync {
    fn configd_run(&self, action: &str) -> Result<String, Error>;

    /// Told the actions about to be asked one after another, a backend that keeps its
    /// answers may ask them together first; each then answers as it would have. Others
    /// ignore it.
    fn prefetch(&self, _actions: &[&str]) {}
}
