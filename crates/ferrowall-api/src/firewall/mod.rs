//! `controllers/OPNsense/Firewall/Api`: aliases and their tables, categories and interface
//! groups.

mod alias;
mod alias_util;
mod category;
mod group;

use crate::mvc::router::{Call, Endpoints};

pub fn routes(api: &mut Endpoints) {
    alias::routes(api);
    alias_util::routes(api);
    category::routes(api);
    group::routes(api);
}

/// The route's parameter at `at`.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
