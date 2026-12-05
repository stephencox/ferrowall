//! `controllers/OPNsense/DHCRelay/Api`: the DHCP relays and their destinations, and the
//! relay's reconfigure.

mod service;
mod settings;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints};

/// `$internalModelClass` DHCRelay, `$internalModelName` `dhcrelay`.
const DHCRELAY: ModelController = ModelController {
    class: ferrowall_model::dhcrelay::CLASS,
    name: "dhcrelay",
    save_requires_admin: false,
};

pub fn routes(api: &mut Endpoints) {
    settings::routes(api);
    service::routes(api);
}

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
