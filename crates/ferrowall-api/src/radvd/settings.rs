//! `controllers/OPNsense/Radvd/Api/SettingsController.php`: the model's get and set, and the
//! base's actions over `entries` (its items posted as `entries` too).

use super::{param, RADVD};
use crate::mvc::router::{required, Endpoints, Reply};

const ENTRIES: &str = "entries";

pub(super) fn routes(api: &mut Endpoints) {
    api.route("radvd", "settings", "get", |call| Box::pin(RADVD.get(call)));
    api.route("radvd", "settings", "set", |call| Box::pin(RADVD.set(call)));
    api.route("radvd", "settings", "search_entry", |call| {
        Box::pin(RADVD.search_base(call, ENTRIES, None, None))
    });
    api.route("radvd", "settings", "get_entry", |call| {
        let uuid = param(&call, 0);
        Box::pin(RADVD.get_base(call, ENTRIES, ENTRIES, uuid))
    });
    api.route("radvd", "settings", "add_entry", |call| {
        Box::pin(RADVD.add_base(call, ENTRIES, ENTRIES))
    });
    api.route("radvd", "settings", "del_entry", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(RADVD.del_base(call, ENTRIES, uuid))
    });
    api.route("radvd", "settings", "set_entry", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(RADVD.set_base(call, ENTRIES, ENTRIES, Some(uuid)))
    });
    api.route("radvd", "settings", "toggle_entry", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        let enabled = param(&call, 1);
        Box::pin(RADVD.toggle_base(call, ENTRIES, uuid, enabled))
    });
}
