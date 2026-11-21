//! `controllers/OPNsense/Firewall/Api/FilterUtilController.php`: the rules' statistics.

use ferrowall_model::Backend;
use serde_json::{json, Value};

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("firewall", "filter_util", "rule_stats", |call| {
        Box::pin(rule_stats(call))
    });
}

/// `ruleStatsAction()`: `!filter rule stats` (asked for afresh), or `failed` when it
/// doesn't answer JSON.
async fn rule_stats(call: Call) -> Reply {
    ModelController::run(call, |state, _| {
        let answer = state
            .configd
            .configd_run("!filter rule stats")
            .unwrap_or_default();
        Ok(match serde_json::from_str::<Value>(&answer) {
            Ok(Value::Null) | Err(_) => json!({ "status": "failed" }),
            Ok(stats) => json!({ "status": "ok", "stats": stats }),
        })
    })
    .await
}
