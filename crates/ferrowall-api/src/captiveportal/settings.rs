//! `CaptivePortal/Api/SettingsController.php`: the base's actions over the zones
//! (`zones.zone`, posted as `zone`), searched by description.

use super::{param, ZONES};
use crate::mvc::router::{required, Endpoints, Reply};

const PATH: &str = "zones.zone";

pub(super) fn routes(api: &mut Endpoints) {
    // The base's getAction() and setAction(), inherited.
    api.route("captiveportal", "settings", "get", |call| {
        Box::pin(ZONES.get(call))
    });
    api.route("captiveportal", "settings", "set", |call| {
        Box::pin(ZONES.set(call))
    });
    api.route("captiveportal", "settings", "search_zones", |call| {
        Box::pin(ZONES.search_base(call, PATH, None, Some("description")))
    });
    api.route("captiveportal", "settings", "get_zone", |call| {
        let uuid = param(&call, 0);
        Box::pin(ZONES.get_base(call, "zone", PATH, uuid))
    });
    api.route("captiveportal", "settings", "add_zone", |call| {
        Box::pin(ZONES.add_base(call, "zone", PATH))
    });
    api.route("captiveportal", "settings", "set_zone", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(ZONES.set_base(call, "zone", PATH, Some(uuid)))
    });
    api.route("captiveportal", "settings", "del_zone", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(ZONES.del_base(call, PATH, uuid))
    });
    api.route("captiveportal", "settings", "toggle_zone", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        let enabled = param(&call, 1);
        Box::pin(ZONES.toggle_base(call, PATH, uuid, enabled))
    });
}
