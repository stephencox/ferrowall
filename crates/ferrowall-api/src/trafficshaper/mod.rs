//! `controllers/OPNsense/TrafficShaper/Api`: Firewall: Shaper's pipes, queues and rules
//! (`SettingsController`) and its service (`ServiceController`).

pub mod service;
pub mod settings;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints};

const SHAPER: ModelController = ModelController {
    class: r"OPNsense\TrafficShaper\TrafficShaper",
    name: "ts",
    save_requires_admin: false,
};

/// The route's `at`th parameter.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}

pub fn routes(api: &mut Endpoints) {
    settings::routes(api);
    service::routes(api);
}
