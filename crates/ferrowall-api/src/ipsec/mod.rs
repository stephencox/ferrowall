//! `controllers/OPNsense/IPsec/Api`: the key pairs and pre-shared keys, and the service.

mod key_pairs;
mod pre_shared_keys;
mod service;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints};

/// `$internalModelClass` IPsec, `$internalModelName` `ipsec`.
const IPSEC: ModelController = ModelController {
    class: ferrowall_model::ipsec::IPSEC,
    name: "ipsec",
};

pub fn routes(api: &mut Endpoints) {
    key_pairs::routes(api);
    pre_shared_keys::routes(api);
    service::routes(api);
}

/// The route's parameter at `at`.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
