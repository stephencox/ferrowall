//! `controllers/OPNsense/IPsec/Api`: the connections and pools, the key pairs and pre-shared
//! keys, Mobile & Advanced Settings, the VTIs, manual SPDs and legacy tunnels, and the service.

mod connections;
mod key_pairs;
mod legacy_subsystem;
mod manual_spd;
mod pools;
mod pre_shared_keys;
mod service;
mod settings;
mod tunnel;
mod vti;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints};

/// `$internalModelClass` IPsec, `$internalModelName` `ipsec`.
const IPSEC: ModelController = ModelController {
    class: ferrowall_model::ipsec::IPSEC,
    name: "ipsec",
};

pub fn routes(api: &mut Endpoints) {
    connections::routes(api);
    key_pairs::routes(api);
    legacy_subsystem::routes(api);
    manual_spd::routes(api);
    pools::routes(api);
    pre_shared_keys::routes(api);
    service::routes(api);
    settings::routes(api);
    tunnel::routes(api);
    vti::routes(api);
}

/// The route's parameter at `at`.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
