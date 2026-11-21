//! `controllers/OPNsense/Firewall/Api`: aliases, categories and interface groups.

mod alias;
mod category;
mod group;

use crate::mvc::router::{Call, Endpoints};

pub fn routes(api: &mut Endpoints) {
    alias::routes(api);
    category::routes(api);
    group::routes(api);
}

/// The route's parameter at `at`.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
