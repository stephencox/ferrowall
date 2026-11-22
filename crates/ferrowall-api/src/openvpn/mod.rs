//! `controllers/OPNsense/OpenVPN/Api`: the instances and their static keys, and the client
//! specific overrides, and Connection Status with the service.

mod client_overwrites;
mod instances;
mod service;

use crate::mvc::router::{Call, Endpoints};

pub fn routes(api: &mut Endpoints) {
    client_overwrites::routes(api);
    instances::routes(api);
    service::routes(api);
}

/// The route's parameter at `at`.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
