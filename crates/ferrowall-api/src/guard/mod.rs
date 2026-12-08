//! The update guard (spec: "Version mismatch"): the checksums of the OPNsense files each
//! release was verified with, what has changed on the installed box since, and which pages
//! stand on changed files and so are read-only in ferrowall.

pub mod manifest;
pub mod pages;
pub mod state;

use crate::base::api_mutable_model_controller_base::Failure;
use crate::mvc::router::Call;
use crate::AppState;
use pages::Target;

/// Why a write through `target`'s page is refused: the guard's message when the page
/// stands on a changed file.
pub(crate) fn refusal(state: &AppState, target: Target) -> Option<String> {
    state.guard.refusal(target)
}

/// [`refusal`] for an API call's controller, as the error a write answers with.
pub(crate) fn api(state: &AppState, call: &Call) -> Result<(), Failure> {
    match refusal(
        state,
        Target::Api {
            namespace: &call.route.namespace,
            controller: &call.route.controller,
        },
    ) {
        Some(message) => Err(Failure::User {
            message,
            title: "ferrowall".into(),
        }),
        None => Ok(()),
    }
}
