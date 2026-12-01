//! `controllers/OPNsense/IPsec/Api/VtiController.php`: the virtual tunnel interfaces (the
//! legacy tunnels' among them, read-only), as the base controller keeps them.

use super::connections::SWANCTL;
use super::param;
use crate::mvc::router::Endpoints;

const ITEMS: &str = "VTIs.VTI";

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ipsec", "vti", "search", |call| {
        Box::pin(SWANCTL.search_base(call, ITEMS, None, None))
    });
    api.route("ipsec", "vti", "get", |call| {
        let uuid = param(&call, 0);
        Box::pin(SWANCTL.get_base(call, "vti", ITEMS, uuid))
    });
    api.route("ipsec", "vti", "add", |call| {
        Box::pin(SWANCTL.add_base(call, "vti", ITEMS))
    });
    api.route("ipsec", "vti", "set", |call| {
        let uuid = param(&call, 0);
        Box::pin(SWANCTL.set_base(call, "vti", ITEMS, uuid))
    });
    api.route("ipsec", "vti", "toggle", |call| {
        let (uuid, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
        Box::pin(SWANCTL.toggle_base(call, ITEMS, uuid, enabled))
    });
    api.route("ipsec", "vti", "del", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(SWANCTL.del_base(call, ITEMS, uuid))
    });
}
