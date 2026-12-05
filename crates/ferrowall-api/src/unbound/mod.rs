//! `controllers/OPNsense/Unbound/Api`: Unbound's settings (host overrides and their
//! aliases, forwards and DNS over TLS, access lists, blocklist policies) and its service.

mod diagnostics;
mod overview;
mod service;
pub(crate) mod settings;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints};

/// `$internalModelClass` Unbound, `$internalModelName` `unbound`.
pub(crate) const UNBOUND: ModelController = ModelController {
    class: ferrowall_model::unbound::UNBOUND,
    name: "unbound",
    save_requires_admin: false,
};

pub fn routes(api: &mut Endpoints) {
    settings::routes(api);
    service::routes(api);
    diagnostics::routes(api);
    overview::routes(api);
}

/// The route's parameter at `at`.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
