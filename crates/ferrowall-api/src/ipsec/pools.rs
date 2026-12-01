//! `controllers/OPNsense/IPsec/Api/PoolsController.php`: the connections' address pools, as
//! the base controller keeps them.

use super::connections::SWANCTL;
use super::param;
use crate::mvc::router::Endpoints;

const POOLS: &str = "Pools.Pool";

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ipsec", "pools", "search", |call| {
        Box::pin(SWANCTL.search_base(call, POOLS, Some(&["name", "enabled"]), None))
    });
    api.route("ipsec", "pools", "get", |call| {
        let uuid = param(&call, 0);
        Box::pin(SWANCTL.get_base(call, "pool", POOLS, uuid))
    });
    api.route("ipsec", "pools", "add", |call| {
        Box::pin(SWANCTL.add_base(call, "pool", POOLS))
    });
    api.route("ipsec", "pools", "set", |call| {
        let uuid = param(&call, 0);
        Box::pin(SWANCTL.set_base(call, "pool", POOLS, uuid))
    });
    api.route("ipsec", "pools", "toggle", |call| {
        let (uuid, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
        Box::pin(SWANCTL.toggle_base(call, POOLS, uuid, enabled))
    });
    api.route("ipsec", "pools", "del", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(SWANCTL.del_base(call, POOLS, uuid))
    });
}
