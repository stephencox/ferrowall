//! `controllers/OPNsense/Radvd/Api`: Router Advertisements' entries and service.

mod service;
mod settings;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints};

/// `$internalModelClass` Radvd, `$internalModelName` `radvd`.
const RADVD: ModelController = ModelController {
    class: ferrowall_model::radvd::CLASS,
    name: "radvd",
    save_requires_admin: false,
};

pub fn routes(api: &mut Endpoints) {
    settings::routes(api);
    service::routes(api);
}

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
