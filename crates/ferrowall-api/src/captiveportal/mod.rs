//! `controllers/OPNsense/CaptivePortal/Api`: the zones, the templates, the service, the
//! sessions and the vouchers.
//! The portal's own API (`AccessController`, what the portal's login page calls on its
//! listener) is not served: its listeners reach PHP's own dispatcher, never the GUI.

mod service;
mod session;
mod settings;
mod template;
mod voucher;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints};

/// The settings controller's model: `$internalModelName` `zone`.
const ZONES: ModelController = ModelController {
    class: ferrowall_model::captiveportal::CLASS,
    name: "zone",
    save_requires_admin: false,
};

/// The template controller's model: `$internalModelName` `template`.
const TEMPLATES: ModelController = ModelController {
    class: ferrowall_model::captiveportal::CLASS,
    name: "template",
    save_requires_admin: false,
};

pub fn routes(api: &mut Endpoints) {
    settings::routes(api);
    template::routes(api);
    service::routes(api);
    session::routes(api);
    voucher::routes(api);
}

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
