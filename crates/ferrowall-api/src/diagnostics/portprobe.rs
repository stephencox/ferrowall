//! `controllers/OPNsense/Diagnostics/Api/PortprobeController.php`: Port Probe, the base's
//! `get`, and `set`: the posted settings validated, then `interface portprobe` run with them, its
//! answer under `response`.

use ferrowall_model::Backend;
use serde_json::{json, Value};

use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{Edit, ModelController, Outcome};
use crate::mvc::router::Endpoints;

const MODEL: ModelController = ModelController {
    class: r"OPNsense\Diagnostics\Portprobe",
    name: "portprobe",
    save_requires_admin: false,
};

/// The settings passed to configd, in the order PHP passes them.
const PARAMETERS: [&str; 6] = [
    "hostname",
    "port",
    "ipproto",
    "source_address",
    "source_port",
    "showtext",
];

pub fn routes(api: &mut Endpoints) {
    api.route("diagnostics", "portprobe", "get", |call| {
        Box::pin(MODEL.get(call))
    });
    api.route("diagnostics", "portprobe", "set", |call| {
        Box::pin(MODEL.edit(call, set))
    });
}

/// What configd answered, as JSON; an empty string when it isn't (`?? ''`).
fn decoded(answer: &str) -> Value {
    serde_json::from_str(answer).unwrap_or(json!(""))
}

/// `setAction()`.
fn set(edit: &mut Edit) -> Outcome {
    let mut result = edit.set_action()?;
    if result["result"] == "failed" {
        return Ok(result);
    }
    // "field validation passed, execute query"
    let values: Vec<String> = PARAMETERS
        .iter()
        .map(|field| {
            edit.model
                .get_node_by_reference(&format!("settings.{field}"))
                .map(|found| found.value().to_string())
                .unwrap_or_default()
        })
        .collect();
    let parameters: Vec<&str> = values.iter().map(String::as_str).collect();
    let (_, _, state, _, _) = edit.parts();
    let answer = state
        .configd
        .configd_run(&configdp("interface portprobe", &parameters))
        .unwrap_or_default();
    result["result"] = json!("ok");
    result["response"] = decoded(&answer);
    Ok(result)
}
