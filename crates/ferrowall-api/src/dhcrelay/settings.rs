//! `controllers/OPNsense/DHCRelay/Api/SettingsController.php`: the model's get and set, the
//! relays (each row's `status` from `service list dhcrelay` by its uuid: green running, red
//! not, grey unknown) and the destinations; deletes refused for items in use
//! (`$internalModelUseSafeDelete`).

use serde_json::{json, Value};

use super::{param, DHCRELAY};
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{Failure, ModelController};
use crate::mvc::router::{required, Call, Endpoints, Reply};
use crate::php;
use ferrowall_model::Backend;
use ferrowall_model::Error;

const RELAYS: &str = "relays";
const DESTINATIONS: &str = "destinations";

pub(super) fn routes(api: &mut Endpoints) {
    api.route("dhcrelay", "settings", "get", |call| {
        Box::pin(DHCRELAY.get(call))
    });
    api.route("dhcrelay", "settings", "set", |call| {
        Box::pin(DHCRELAY.set(call))
    });
    api.route("dhcrelay", "settings", "search_relay", |call| {
        Box::pin(search_relay(call))
    });
    api.route("dhcrelay", "settings", "get_relay", |call| {
        let uuid = param(&call, 0);
        Box::pin(DHCRELAY.get_base(call, "relay", RELAYS, uuid))
    });
    api.route("dhcrelay", "settings", "add_relay", |call| {
        Box::pin(DHCRELAY.add_base(call, "relay", RELAYS))
    });
    api.route("dhcrelay", "settings", "del_relay", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(DHCRELAY.edit(call, move |edit| edit.del_base_safe(RELAYS, &uuid)))
    });
    api.route("dhcrelay", "settings", "set_relay", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(DHCRELAY.set_base(call, "relay", RELAYS, Some(uuid)))
    });
    api.route("dhcrelay", "settings", "toggle_relay", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        let enabled = param(&call, 1);
        Box::pin(DHCRELAY.toggle_base(call, RELAYS, uuid, enabled))
    });
    api.route("dhcrelay", "settings", "search_dest", |call| {
        Box::pin(DHCRELAY.search_base(call, DESTINATIONS, Some(&["name", "server"]), Some("name")))
    });
    api.route("dhcrelay", "settings", "get_dest", |call| {
        let uuid = param(&call, 0);
        Box::pin(DHCRELAY.get_base(call, "destination", DESTINATIONS, uuid))
    });
    api.route("dhcrelay", "settings", "add_dest", |call| {
        Box::pin(DHCRELAY.add_base(call, "destination", DESTINATIONS))
    });
    api.route("dhcrelay", "settings", "del_dest", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(DHCRELAY.edit(call, move |edit| edit.del_base_safe(DESTINATIONS, &uuid)))
    });
    api.route("dhcrelay", "settings", "set_dest", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(DHCRELAY.set_base(call, "destination", DESTINATIONS, Some(uuid)))
    });
}

/// `searchRelayAction()`: the base's search, each row given the status of the relay
/// `service list dhcrelay` names by its uuid (the last one naming it), green unless its
/// status says `not running` after its first character, grey for a relay it doesn't name.
/// PHP's warnings fall outside OPNsense's error_reporting: an answer it can't iterate leaves
/// every row grey, and an entry without an `id` or `status` reads them as null. Only a TypeError
/// stops it (an entry that is a string, an `id` or `status` that is an array): a 500.
async fn search_relay(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let mut result = DHCRELAY.search_value(
            state,
            call,
            RELAYS,
            Some(&[
                "enabled",
                "interface",
                "destination",
                "agent_info",
                "circuit_id",
                "remote_id",
            ]),
            Some("interface"),
        )?;
        let answer = call
            .configd()
            .configd_run(&configdp("service list", &["dhcrelay"]))
            .unwrap_or_default();
        let type_error = || {
            Failure::Other(Error::Model(format!(
                "searchRelayAction(): a TypeError over the service list: {answer}"
            )))
        };
        let services: Vec<Value> = match serde_json::from_str::<Value>(&answer) {
            Ok(Value::Array(services)) => services,
            Ok(Value::Object(services)) => services.into_iter().map(|(_, v)| v).collect(),
            _ => Vec::new(),
        };
        let mut status_by_uuid = std::collections::HashMap::new();
        for service in &services {
            let (id, status) = match service {
                Value::String(_) => return Err(type_error()),
                Value::Object(fields) => (fields.get("id"), fields.get("status")),
                _ => (None, None),
            };
            if matches!(id, Some(Value::Array(_) | Value::Object(_)))
                || matches!(status, Some(Value::Array(_) | Value::Object(_)))
            {
                return Err(type_error());
            }
            // strpos($status, 'not running') > 0: a match at the start doesn't count.
            let status = status.map(php::string).unwrap_or_default();
            let running = !status.find("not running").is_some_and(|at| at > 0);
            let id = id.map(php::string).unwrap_or_default();
            status_by_uuid.insert(id, if running { "green" } else { "red" });
        }
        if let Some(Value::Array(rows)) = result.get_mut("rows") {
            for row in rows {
                let uuid = php::string(&row["uuid"]);
                row["status"] = json!(status_by_uuid.get(&uuid).copied().unwrap_or("grey"));
            }
        }
        Ok(result)
    })
    .await
}
