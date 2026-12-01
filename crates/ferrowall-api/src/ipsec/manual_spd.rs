//! `controllers/OPNsense/IPsec/Api/ManualSpdController.php`: the manual SPD entries (the
//! legacy phase 2 entries' networks among them, read-only), as the base controller keeps
//! them.

use super::connections::SWANCTL;
use super::param;
use crate::mvc::router::Endpoints;

const ITEMS: &str = "SPDs.SPD";

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ipsec", "manual_spd", "search", |call| {
        Box::pin(SWANCTL.search_base(call, ITEMS, None, None))
    });
    api.route("ipsec", "manual_spd", "get", |call| {
        let uuid = param(&call, 0);
        Box::pin(SWANCTL.get_base(call, "spd", ITEMS, uuid))
    });
    api.route("ipsec", "manual_spd", "add", |call| {
        Box::pin(SWANCTL.add_base(call, "spd", ITEMS))
    });
    api.route("ipsec", "manual_spd", "set", |call| {
        let uuid = param(&call, 0);
        Box::pin(SWANCTL.set_base(call, "spd", ITEMS, uuid))
    });
    api.route("ipsec", "manual_spd", "toggle", |call| {
        let (uuid, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
        Box::pin(SWANCTL.toggle_base(call, ITEMS, uuid, enabled))
    });
    api.route("ipsec", "manual_spd", "del", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(SWANCTL.del_base(call, ITEMS, uuid))
    });
}
