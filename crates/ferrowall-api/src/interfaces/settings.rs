//! `controllers/OPNsense/Interfaces/Api/SettingsController.php`: Interfaces: Settings, the
//! base's `get` with DUIDs generated for the page to offer (`interface settings gen_duid`,
//! given the client's address, whose MAC an LLT or LL DUID is made from), and `reconfigure`.

use ferrowall_model::Backend;
use hyper::Method;
use serde_json::{json, Value};

use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

const SETTINGS: ModelController = ModelController {
    class: r"OPNsense\Interfaces\Settings",
    name: "settings",
    save_requires_admin: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("interfaces", "settings", "get", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let address = call.remote.to_string();
            let duids = state
                .configd
                .configd_run(&configdp("interface settings gen_duid", &[&address]))
                .ok()
                .and_then(|answer| serde_json::from_str::<Value>(&answer).ok())
                .unwrap_or(Value::Null);
            let mut result = SETTINGS.get_action(state, call)?;
            // `$result['duids'] = $duids`, on the empty answer of a non-GET too.
            if !result.is_object() {
                result = json!({});
            }
            result["duids"] = duids;
            Ok(result)
        }))
    });
    api.route("interfaces", "settings", "set", |call| {
        Box::pin(SETTINGS.set(call))
    });
    api.route("interfaces", "settings", "reconfigure", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            if call.method != Method::POST {
                return Ok(json!({ "status": "failed" }));
            }
            let answer = state
                .configd
                .configd_run("interface settings configure")
                .unwrap_or_default();
            Ok(json!({ "status": answer.trim().to_lowercase() }))
        }))
    });
}
