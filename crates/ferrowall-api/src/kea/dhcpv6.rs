//! `Kea/Api/Dhcpv6Controller.php`: the shared subnet actions over KeaDhcpv6, its PD pools,
//! and the base's `set`.

use super::subnets::{dispatch, item_action, not_found, Family};
use crate::mvc::router::{Call, Endpoints, Reply};

const PD_POOLS: &str = "pd_pools.pd_pool";

pub(super) fn routes(api: &mut Endpoints) {
    api.route_prefix("kea", "dhcpv6", |call| Box::pin(call_action(call)));
}

async fn call_action(call: Call) -> Reply {
    let action = call.route.action.to_ascii_lowercase();
    if action == "setaction" {
        return Family::V6.controller().set(call).await;
    }
    for verb in ["search", "get", "set", "add", "del"] {
        if action == format!("{verb}pdpoolaction") {
            return item_action(call, Family::V6, verb, "pd_pool", PD_POOLS, None).await;
        }
    }
    dispatch(call, Family::V6).await.unwrap_or_else(not_found)
}
