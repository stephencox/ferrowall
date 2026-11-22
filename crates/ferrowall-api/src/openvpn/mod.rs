//! `controllers/OPNsense/OpenVPN/Api`: the instances and their static keys.

mod instances;

use crate::mvc::router::{Call, Endpoints};

pub fn routes(api: &mut Endpoints) {
    instances::routes(api);
}

/// The route's parameter at `at`.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
