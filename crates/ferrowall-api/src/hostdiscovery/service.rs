//! `controllers/OPNsense/Hostdiscovery/Api/ServiceController.php`: the service base over
//! hostwatch, and `search`: the hosts `hostwatch dump_full` lists, each device named by its
//! interface's description (or its key in capitals).

use ferrowall_model::Backend;
use serde_json::{json, Value};

use super::settings::HOSTWATCH;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::base::api_mutable_service_controller_base::{Enabled, MutableServiceController};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::Endpoints;

const SERVICE: MutableServiceController = MutableServiceController {
    service: "hostwatch",
    model: HOSTWATCH,
    enabled: Enabled::Field("general.enabled"),
    template: Some("OPNsense/Hostdiscovery"),
    force_restart: true,
    interface_registration: false,
    firewall_reload: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("hostdiscovery", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("hostdiscovery", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("hostdiscovery", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("hostdiscovery", "service", "reconfigure", |call| {
        Box::pin(SERVICE.reconfigure(call))
    });
    api.route("hostdiscovery", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
    api.route("hostdiscovery", "service", "search", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let doc = ferrowall_model::Config::open(&state.config_path)?.document;
            let names = crate::interfaces::device_names(&doc);
            let data: Value = state
                .configd
                .configd_run("hostwatch dump_full")
                .ok()
                .and_then(|answer| serde_json::from_str(&answer).ok())
                .unwrap_or(Value::Null);
            let records: Vec<Value> = data["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|row| {
                    let device = crate::php::string(&row[0]);
                    let name = names
                        .iter()
                        .find(|(found, _)| *found == device && !found.is_empty())
                        .map_or_else(|| row[0].clone(), |(_, name)| json!(name));
                    json!({
                        "source": data["source"],
                        "interface_name": name,
                        "ether_address": row[1],
                        "ip_address": row[2],
                        "organization_name": row[3],
                        "first_seen": row[4],
                        "last_seen": row[5],
                    })
                })
                .collect();
            Ok(search_recordset_base(
                &call.post,
                &Value::Array(records),
                None,
                None,
                None,
            ))
        }))
    });
}
