//! `IDS/Api/ServiceController.php`: the service base over `ids` (enabled by
//! `general.enabled`, the `OPNsense/IDS` template) with its own reconfigure (the daily rule
//! update cron job made on the first one, the rules installed before a start or restart),
//! the rule update and reload (configd's answers untrimmed), and the alert logs: searched,
//! one alert by its file position, listed, and dropped.

use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::{param, query, ymd_gi, IDS};
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{read_only_refusal, ModelController};
use crate::base::api_mutable_service_controller_base::{Enabled, MutableServiceController};
use crate::base::search_recordset_base::posted_int;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;

const SERVICE: MutableServiceController = MutableServiceController {
    service: "ids",
    model: IDS,
    enabled: Enabled::Field("general.enabled"),
    template: Some("OPNsense/IDS"),
    force_restart: false,
    interface_registration: false,
    firewall_reload: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ids", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("ids", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("ids", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("ids", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
    api.route("ids", "service", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
    api.route("ids", "service", "update_rules", |call| {
        Box::pin(update_rules(call))
    });
    api.route("ids", "service", "reload_rules", |call| {
        Box::pin(reload_rules(call))
    });
    api.route("ids", "service", "query_alerts", |call| {
        Box::pin(query_alerts(call))
    });
    api.route("ids", "service", "get_alert_info", |call| {
        Box::pin(alert_info(call))
    });
    api.route("ids", "service", "get_alert_logs", |call| {
        Box::pin(alert_logs(call))
    });
    api.route("ids", "service", "drop_alert_log", |call| {
        Box::pin(drop_alert_log(call))
    });
}

fn configd(state: &AppState, event: &str) -> String {
    use ferrowall_model::Backend;
    state.configd.configd_run(event).unwrap_or_default()
}

fn json_object(answer: &str) -> Option<Map<String, Value>> {
    // json_decode(…, true): an object without keys (or keyed 0, 1, …) is a PHP list.
    match serde_json::from_str::<Value>(answer).map(crate::php::assoc) {
        Ok(Value::Object(object)) => Some(object),
        _ => None,
    }
}

/// `reconfigureAction()`: on a POST (refused to a read-only user), the update cron job made
/// when `UpdateCron` is empty, the running service stopped when IDS is off, the template
/// reloaded, then with IDS on the rules installed and the service restarted (or started);
/// the status is the last answer or why it stopped.
async fn reconfigure(call: Call) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({"status": "failed"}));
    }
    if let Some(refused) = read_only_refusal(&call) {
        return refused;
    }
    IDS.edit(call, move |edit| {
        let running = SERVICE.status_of(edit.state(), edit.call)? == "running";
        let enabled = |edit: &crate::base::api_mutable_model_controller_base::Edit| {
            edit.model
                .get_node_by_reference("general.enabled")
                .is_some_and(|field| field.value() == "1")
        };
        let cron_empty = edit
            .model
            .get_node_by_reference("general.UpdateCron")
            .is_none_or(|field| field.value().is_empty());
        if cron_empty {
            let uuid = new_daily_job(edit, "IDS", "ids update", "ids rule updates", "*", "0")?;
            if let Some(uuid) = uuid {
                if let Some(field) = edit.model.get_node_by_reference_mut("general.UpdateCron") {
                    field.set_value(&uuid);
                }
                edit.save_unvalidated()?;
            }
        }
        let state = edit.state();
        let on = enabled(edit);
        if running && !on {
            configd(state, &SERVICE.command("stop"));
        }
        let template = configd(state, "template reload OPNsense/IDS");
        let template = template.trim();
        let status = if template != "OK" {
            format!("error generating ids template ({template})")
        } else if on {
            let installed = configd(state, "ids install rules");
            let installed = installed.trim();
            if installed == "OK" {
                let verb = if running { "restart" } else { "start" };
                configd(state, &SERVICE.command(verb)).trim().to_string()
            } else {
                format!("error installing ids rules ({installed})")
            }
        } else {
            "OK".to_string()
        };
        Ok(json!({"status": status}))
    })
    .await
}

/// `Cron::newDailyJob()`: a disabled daily job added, saved into the locked config when
/// the Cron model then validates; its uuid then.
fn new_daily_job(
    edit: &mut crate::base::api_mutable_model_controller_base::Edit,
    origin: &str,
    command: &str,
    description: &str,
    weekdays: &str,
    enabled: &str,
) -> Result<Option<String>, crate::base::api_mutable_model_controller_base::Failure> {
    let (_, document, state, _, ctx) = edit.parts();
    let mut cron = crate::cron::settings::CRON.load(state, ctx)?;
    let jobs = cron
        .get_node_by_reference_mut("jobs.job")
        .ok_or_else(|| ferrowall_model::Error::Model("no jobs.job".into()))?;
    let job = jobs.add(None)?;
    let uuid = job.attribute("uuid").unwrap_or_default().to_string();
    for (tag, value) in [
        ("origin", origin),
        ("command", command),
        ("description", description),
        ("weekdays", weekdays),
        ("enabled", enabled),
    ] {
        if let Some(field) = job.child_mut(tag) {
            field.set_value(value);
        }
    }
    if !cron.perform_validation(ctx, false).is_empty() {
        return Ok(None);
    }
    cron.serialize_to_config(document, ctx, false, false)?;
    Ok(Some(uuid))
}

/// `updateRulesAction($wait)`: on a POST, the template reloaded, then `ids update` (detached
/// with `wait`), its answer untrimmed.
async fn update_rules(call: Call) -> Reply {
    let wait = param(&call, 0);
    ModelController::run(call, move |state, call| {
        if call.method != Method::POST {
            return Ok(json!({"status": "failed"}));
        }
        if configd(state, "template reload OPNsense/IDS").trim() != "OK" {
            return Ok(json!({"status": "template error"}));
        }
        let status = if wait
            .as_deref()
            .is_some_and(|wait| !crate::php::loose_eq(wait, ""))
        {
            state.configd.run_detached("ids update").unwrap_or_default()
        } else {
            configd(state, "ids update")
        };
        Ok(json!({"status": status}))
    })
    .await
}

/// `reloadRulesAction()`: on a POST, the template reloaded, then `ids reload` (untrimmed).
async fn reload_rules(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({"status": "failed"}));
        }
        if configd(state, "template reload OPNsense/IDS").trim() != "OK" {
            return Ok(json!({"status": "template error"}));
        }
        Ok(json!({"status": configd(state, "ids reload")}))
    })
    .await
}

/// `queryAlertsAction()`: on a POST, configd's alerts for the page, the phrase (over the
/// alert, its action and addresses) and the log file, `total_rows` as `total`.
async fn query_alerts(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!([]));
        }
        let post = &call.post;
        let items = posted_int(post, "rowCount", 9999);
        let current = posted_int(post, "current", 1);
        let phrase = match post.get("searchPhrase") {
            Some(value) if !crate::php::string(value).is_empty() => format!(
                "alert,alert_action,src_ip,dest_ip/\"*{}*\"",
                query(&crate::php::string(value))
            ),
            _ => String::new(),
        };
        let fileid = match post.get("fileid") {
            Some(value) if !crate::php::string(value).is_empty() => {
                posted_int(post, "fileid", -1).to_string()
            }
            _ => String::new(),
        };
        let answer = configd(
            state,
            &configdp(
                "ids query alerts",
                &[
                    &items.to_string(),
                    &((current - 1) * items).to_string(),
                    &phrase,
                    &fileid,
                ],
            ),
        );
        let Some(mut result) = json_object(&answer) else {
            return Ok(json!([]));
        };
        let count = match result.get("rows") {
            Some(Value::Array(rows)) => rows.len(),
            Some(Value::Object(rows)) => rows.len(),
            _ => 0,
        };
        result.insert("rowCount".into(), json!(count));
        let total = result.get("total_rows").cloned().unwrap_or(Value::Null);
        result.insert("total".into(), total);
        result.insert("current".into(), json!(current));
        result.shift_remove("total_rows");
        Ok(Value::Object(result))
    })
    .await
}

/// `getAlertInfoAction($alertId, $fileid)`: the first alert configd finds at `filepos/<id>`
/// (the id as an integer) in the log, `[]` without one.
async fn alert_info(call: Call) -> Reply {
    let id = param(&call, 0).unwrap_or_default();
    let fileid = param(&call, 1).unwrap_or_default();
    ModelController::run(call, move |state, _| {
        let id = crate::base::search_recordset_base::posted_int(&json!({"id": id}), "id", 0);
        let answer = configd(
            state,
            &configdp(
                "ids query alerts",
                &["1", "0", &format!("filepos/{id}"), &fileid],
            ),
        );
        let first = json_object(&answer).and_then(|result| match result.get("rows") {
            Some(Value::Array(rows)) => rows.first().cloned(),
            _ => None,
        });
        Ok(first.unwrap_or_else(|| json!([])))
    })
    .await
}

/// `getAlertLogsAction()`: configd's alert logs, each one's time as `Y/m/d G:i`.
async fn alert_logs(call: Call) -> Reply {
    ModelController::run(call, |state, _| {
        let answer = configd(state, "ids list alertlogs");
        let logs: Vec<Value> = match serde_json::from_str::<Value>(&answer) {
            Ok(Value::Array(logs)) => logs,
            Ok(Value::Object(logs)) => logs.into_iter().map(|(_, log)| log).collect(),
            _ => return Ok(json!([])),
        };
        let logs: Vec<Value> = logs
            .into_iter()
            .map(|mut log| {
                let modified = crate::php::string(&log["modified"])
                    .trim()
                    .parse::<f64>()
                    .unwrap_or(0.0) as i64;
                log["modified"] = json!(ymd_gi(state, modified));
                log
            })
            .collect();
        Ok(Value::Array(logs))
    })
    .await
}

/// `dropAlertLogAction()`: on a POST with a filename (refused to a read-only user), that
/// log dropped (its basename only); always `ok`.
async fn drop_alert_log(call: Call) -> Reply {
    if call.method == Method::POST {
        if let Some(refused) = read_only_refusal(&call) {
            return refused;
        }
    }
    ModelController::run(call, |state, call| {
        let filename = match call.post.get("filename") {
            Some(value) if call.method == Method::POST && !value.is_null() => {
                crate::mvc::response::htmlspecialchars_quotes(&crate::php::string(value))
            }
            _ => return Ok(json!({"status": "failed"})),
        };
        let base = filename.rsplit('/').next().unwrap_or_default().to_string();
        configd(state, &configdp("ids drop alertlog", &[&base]));
        Ok(json!({"status": "ok"}))
    })
    .await
}
