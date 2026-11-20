//! The Trust helper for the controllers: [`ferrowall_model::trust::call`] with this system's
//! configd and input directory.

use ferrowall_model::Error;
use serde_json::Value;

use crate::AppState;

/// `ferrowall trust <step>` with `input`: the helper's answer.
pub fn trust(state: &AppState, step: &str, input: &Value) -> Result<Value, Error> {
    ferrowall_model::trust::call(&state.configd, state.system.trust_dir(), step, input)
}
