//! `controllers/OPNsense/Firewall/Api`: aliases.

mod alias;

use crate::mvc::router::{Call, Endpoints};

pub fn routes(api: &mut Endpoints) {
    alias::routes(api);
}

/// The route's parameter at `at`.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
