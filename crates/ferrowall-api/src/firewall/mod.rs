//! `controllers/OPNsense/Firewall/Api`: aliases and their tables, categories and interface
//! groups, and the rules: NAT (One-to-One, NPTv6) over what the rule controllers share.

mod alias;
mod alias_util;
mod category;
mod filter_base;
mod group;
mod npt;
mod one_to_one;

use crate::mvc::router::{Call, Endpoints};

pub fn routes(api: &mut Endpoints) {
    alias::routes(api);
    alias_util::routes(api);
    category::routes(api);
    group::routes(api);
    npt::routes(api);
    one_to_one::routes(api);
}

/// The route's parameter at `at`.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
