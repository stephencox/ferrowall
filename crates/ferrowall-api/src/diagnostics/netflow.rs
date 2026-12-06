//! `controllers/OPNsense/Diagnostics/Api/NetflowController.php`: Reporting › NetFlow. The
//! capture settings (`OPNsense\Diagnostics\Netflow`, its own `getconfig`/`setconfig` with
//! the local collector added as a target), whether capture and local collection are on,
//! reconfigure (capture restarted, the collector started only when it isn't running, the
//! aggregator restarted), the status and cache statistics, and the reset of the collected
//! data.

use hyper::Method;
use serde_json::{json, Value};

use crate::base::api_mutable_model_controller_base::{
    throw_read_only, with_context, ModelController, Outcome,
};
use crate::diagnostics::firewall::decoded;
use crate::mvc::router::{Call, Endpoints};
use crate::{php, AppState};

const NETFLOW: ModelController = ModelController {
    class: r"OPNsense\Diagnostics\Netflow",
    name: "netflow",
    save_requires_admin: false,
};

/// The local collector, which `setconfigAction()` adds when local collection is on.
const LOCAL: &str = "127.0.0.1:2056";

pub(super) fn routes(api: &mut Endpoints) {
    api.route("diagnostics", "netflow", "is_enabled", |call| {
        Box::pin(ModelController::run(call, is_enabled))
    });
    api.route("diagnostics", "netflow", "getconfig", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            NETFLOW.get_action(state, call)
        }))
    });
    api.route("diagnostics", "netflow", "setconfig", |call| {
        Box::pin(setconfig(call))
    });
    api.route("diagnostics", "netflow", "reconfigure", |call| {
        Box::pin(ModelController::run(call, reconfigure))
    });
    api.route("diagnostics", "netflow", "status", |call| {
        Box::pin(ModelController::run(call, status))
    });
    api.route("diagnostics", "netflow", "cache_stats", |call| {
        Box::pin(ModelController::run(call, cache_stats))
    });
    api.route("diagnostics", "netflow", "reset", |call| {
        Box::pin(ModelController::run(call, reset))
    });
}

/// The model's value at `path` (`capture.targets`), as `(string)` gives it.
fn value(
    state: &AppState,
    call: &Call,
    path: &str,
) -> Result<String, crate::base::api_mutable_model_controller_base::Failure> {
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    with_context(state, &doc, &call.catalog, |ctx| {
        let model = NETFLOW.load(state, ctx)?;
        Ok(model
            .get_node_by_reference(path)
            .map(|field| field.value().to_string())
            .unwrap_or_default())
    })
}

/// `isEnabledAction()`: capture on when it has targets and interfaces; local collection
/// on besides when `collect.enable` is 1.
fn is_enabled(state: &AppState, call: &Call) -> Outcome {
    let mut netflow = 0;
    let mut local = 0;
    if !value(state, call, "capture.targets")?.is_empty()
        && !value(state, call, "capture.interfaces")?.is_empty()
    {
        netflow = 1;
        if value(state, call, "collect.enable")? == "1" {
            local = 1;
        }
    }
    Ok(json!({ "netflow": netflow, "local": local }))
}

/// `setconfigAction()`: with `netflow` posted, the values set, the local collector added as
/// a target when local collection is on and no target contains it, the changed fields
/// validated (`netflow.` before each), then saved.
async fn setconfig(call: Call) -> crate::mvc::router::Reply {
    NETFLOW
        .edit(call, |edit| {
            let Some(posted) = edit.call.post.get("netflow").cloned() else {
                return Ok(json!({ "result": "failed" }));
            };
            throw_read_only(edit.state(), edit.call)?;
            edit.model.set_nodes(&posted)?;
            if edit
                .model
                .get_node_by_reference("collect.enable")
                .is_some_and(|field| field.value() == "1")
            {
                let targets = edit
                    .model
                    .get_node_by_reference("capture.targets")
                    .map(|field| field.value().to_string())
                    .unwrap_or_default();
                if !targets.contains(LOCAL) {
                    let mut list: Vec<String> = if targets.is_empty() {
                        Vec::new()
                    } else {
                        targets.split(',').map(String::from).collect()
                    };
                    list.push(LOCAL.into());
                    edit.model
                        .set_nodes(&json!({ "capture": { "targets": list.join(",") } }))?;
                }
            }
            // The model's own validate() (not the controller base's): one message per field,
            // a later one replacing an earlier.
            let validations: serde_json::Map<String, Value> = edit
                .model
                .validate(edit.ctx, None, "", false)
                .into_iter()
                .map(|(field, message)| (format!("netflow.{field}"), json!(message)))
                .collect();
            if !validations.is_empty() {
                return Ok(json!({ "result": "failed", "validations": validations }));
            }
            edit.save()
        })
        .await
}

/// configd's answer as `configdRun()` gives it.
fn configd(state: &AppState, event: &str) -> String {
    state.configd.php_answer(event)
}

/// `reconfigureAction()`: on a POST, capture stopped, its template reloaded and started;
/// with local collection on, the collector started only when not running (restarting it
/// loses data) and the aggregator restarted; off, both stopped.
fn reconfigure(state: &AppState, call: &Call) -> Outcome {
    if call.method != Method::POST {
        return Ok(json!({"status": "error"}));
    }
    configd(state, "netflow stop");
    configd(state, "template reload OPNsense/Netflow");
    configd(state, "netflow start");
    if value(state, call, "collect.enable")? == "1" {
        let response = configd(state, "netflow collect status");
        // strpos(…, "not running") > 0: found, and not at the very start.
        if response.find("not running").is_some_and(|at| at > 0) {
            configd(state, "netflow collect start");
        }
        configd(state, "netflow aggregate restart");
    } else {
        configd(state, "netflow collect stop");
        configd(state, "netflow aggregate stop");
    }
    Ok(json!({"status": "ok"}))
}

/// `statusAction()`: active with what follows the first `:` up to `)` (`netflow is active
/// (flows : 12)`), else inactive.
fn status(state: &AppState, _call: &Call) -> Outcome {
    let answer = configd(state, "netflow status");
    let answer = php::trim(&answer);
    if !answer.contains("netflow is active") {
        return Ok(json!({"status": "inactive"}));
    }
    let after = answer.split(':').nth(1).unwrap_or_default();
    let collectors = php::trim(after.split(')').next().unwrap_or_default());
    Ok(json!({"status": "active", "collectors": collectors}))
}

/// `cacheStatsAction()`: configd's statistics per netgraph node, `[]` when there are none
/// (PHP's `!= null` treats an empty array as null).
fn cache_stats(state: &AppState, _call: &Call) -> Outcome {
    let stats = decoded(&configd(state, "netflow cache stats json"));
    Ok(match stats {
        Value::Object(map) if !map.is_empty() => Value::Object(map),
        Value::Array(list) if !list.is_empty() => Value::Array(list),
        _ => json!([]),
    })
}

/// `resetAction()`: on a POST, configd's answer to `netflow flush` as it is.
fn reset(state: &AppState, call: &Call) -> Outcome {
    if call.method != Method::POST {
        return Ok(json!({"status": "failed"}));
    }
    Ok(json!({ "status": configd(state, "netflow flush") }))
}
