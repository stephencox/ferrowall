//! `controllers/OPNsense/Firewall/Api`: aliases and their tables, categories and interface
//! groups, and the rules: the filter rules and NAT (Source, Destination, One-to-One, NPTv6)
//! over what the rule controllers share.

mod alias;
mod alias_util;
mod category;
mod d_nat;
mod filter;
mod filter_base;
mod filter_util;
mod group;
mod migration;
mod npt;
mod one_to_one;
mod source_nat;

use crate::mvc::router::{Call, Endpoints};

pub fn routes(api: &mut Endpoints) {
    alias::routes(api);
    alias_util::routes(api);
    category::routes(api);
    d_nat::routes(api);
    filter::routes(api);
    filter_util::routes(api);
    group::routes(api);
    migration::routes(api);
    npt::routes(api);
    one_to_one::routes(api);
    source_nat::routes(api);
}

/// The route's parameter at `at`.
fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
