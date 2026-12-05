//! `controllers/OPNsense/Wireguard/Api`: the instances, the peers (with the peer
//! generator), WireGuard's switch, and the service.

mod client;
mod general;
mod server;
mod service;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints};

/// `$internalModelClass` Server, `$internalModelName` `server`.
const SERVER: ModelController = ModelController {
    class: ferrowall_model::wireguard::SERVER,
    name: "server",
    save_requires_admin: false,
};

/// `$internalModelClass` Client, `$internalModelName` `client`.
const CLIENT: ModelController = ModelController {
    class: ferrowall_model::wireguard::CLIENT,
    name: "client",
    save_requires_admin: false,
};

/// `$internalModelClass` General, `$internalModelName` `general`.
const GENERAL: ModelController = ModelController {
    class: ferrowall_model::wireguard::GENERAL,
    name: "general",
    save_requires_admin: false,
};

pub fn routes(api: &mut Endpoints) {
    client::routes(api);
    general::routes(api);
    server::routes(api);
    service::routes(api);
}

/// The route's parameter at `at`.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
