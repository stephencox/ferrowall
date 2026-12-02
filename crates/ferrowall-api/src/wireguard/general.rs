//! `controllers/OPNsense/Wireguard/Api/GeneralController.php`: WireGuard's switch, as the
//! base controller keeps it.

use super::GENERAL;
use crate::mvc::router::Endpoints;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("wireguard", "general", "get", |call| {
        Box::pin(GENERAL.get(call))
    });
    api.route("wireguard", "general", "set", |call| {
        Box::pin(GENERAL.set(call))
    });
}
