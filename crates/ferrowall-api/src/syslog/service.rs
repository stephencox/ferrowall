//! `controllers/OPNsense/Syslog/Api/ServiceController.php`: the service base over syslog-ng,
//! never forcing a restart, with `reset` (the local logs erased) and `stats`.

use std::cmp::Ordering;
use std::future::Future;
use std::pin::Pin;

use ferrowall_model::{Backend, Config};
use hyper::{Method, StatusCode};
use md5::Digest;
use serde_json::{json, Map, Value};

use super::settings::SYSLOG;
use crate::base::api_mutable_model_controller_base::{with_context, ModelController};
use crate::base::api_mutable_service_controller_base::{Enabled, MutableServiceController};
use crate::mvc::router::{Call, Endpoints, Reply};

const SERVICE: MutableServiceController = MutableServiceController {
    service: "syslog",
    model: SYSLOG,
    enabled: Enabled::Field("general.enabled"),
    template: Some("OPNsense/Syslog"),
    force_restart: false,
    interface_registration: false,
    firewall_reload: false,
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    api.route("syslog", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("syslog", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("syslog", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("syslog", "service", "reconfigure", |call| {
        Box::pin(SERVICE.reconfigure(call))
    });
    api.route("syslog", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
    api.route("syslog", "service", "reset", reset);
    api.route("syslog", "service", "stats", stats);
}

/// `resetAction()`: on a POST, `syslog reset`, ok only when configd answers `OK`.
fn reset(call: Call) -> Action {
    Box::pin(async move {
        let ok = call.method == Method::POST
            && call
                .state
                .configd
                .run_async("syslog reset")
                .await
                .is_ok_and(|answer| answer.trim() == "OK");
        Reply::Json(
            StatusCode::OK,
            json!({"status": if ok { "ok" } else { "failed" }}),
        )
    })
}

/// A posted number as `getPost($name, 'int', $default)` filters it.
fn posted_int(post: &Value, name: &str, default: i64) -> i64 {
    match post.get(name) {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(default),
        Some(Value::String(text)) => {
            let digits: String = text
                .trim()
                .chars()
                .enumerate()
                .take_while(|(at, c)| c.is_ascii_digit() || (*at == 0 && matches!(c, '-' | '+')))
                .map(|(_, c)| c)
                .collect();
            digits.parse().unwrap_or(0)
        }
        _ => default,
    }
}

/// PHP 8's `<=>` for the strings `array_multisort()` sorts: numerically when both are
/// numeric, else byte by byte.
fn php_compare(a: &str, b: &str) -> Ordering {
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(a), Ok(b)) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
        _ => a.cmp(b),
    }
}

type Records = Vec<(String, Map<String, Value>)>;

/// `statsAction()`: each line of `syslog stats` after the header a record, keyed by the
/// line's md5, with the description of the destination its `SourceId` names; then the
/// search, the page, and the page sorted by the first sort key.
fn stats(call: Call) -> Action {
    Box::pin(ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        let destinations = with_context(state, &doc, &call.catalog, |ctx| {
            let model = SYSLOG.load(state, ctx)?;
            Ok::<_, ferrowall_model::Error>(descriptions(&model))
        })?;
        let output = state
            .configd
            .configd_run("syslog stats")
            .unwrap_or_default();
        Ok(page(&records(&output, &destinations), &call.post))
    }))
}

/// Each destination's description by the name syslog-ng gives it: `d_` and the uuid
/// without its dashes.
fn descriptions(model: &ferrowall_model::Model) -> Map<String, Value> {
    model
        .get_node_by_reference("destinations.destination")
        .map(|array| {
            array
                .items()
                .map(|(uuid, item)| {
                    let description = item
                        .items()
                        .find(|(name, _)| *name == "description")
                        .map(|(_, field)| field.state.value.clone())
                        .unwrap_or_default();
                    (format!("d_{}", uuid.replace('-', "")), json!(description))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The records of `syslog stats`: the first line names the fields, each later line one
/// record under its md5.
fn records(output: &str, destinations: &Map<String, Value>) -> Records {
    let mut fieldnames: Vec<&str> = Vec::new();
    let mut records: Records = Vec::new();
    for line in output.trim().split('\n') {
        let parts: Vec<&str> = line.split(';').collect();
        if fieldnames.is_empty() {
            fieldnames = parts;
            continue;
        }
        let mut record = Map::new();
        record.insert("Description".into(), json!(""));
        for (at, name) in fieldnames.iter().enumerate() {
            record.insert(
                (*name).to_string(),
                json!(parts.get(at).copied().unwrap_or("")),
            );
        }
        let source = record.get("SourceId").and_then(Value::as_str).unwrap_or("");
        if !source.is_empty() {
            let id = source.split('#').next().unwrap_or("");
            if let Some(description) = destinations.get(id) {
                record.insert("Description".into(), description.clone());
            }
        }
        let key: String = md5::Md5::digest(line.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        // $records[md5($line)]: a repeated line keeps its first place, its last values.
        match records.iter_mut().find(|(existing, _)| *existing == key) {
            Some(entry) => entry.1 = record,
            None => records.push((key, record)),
        }
    }
    records
}

/// The search, the page and the sort over the records, as `statsAction()` applies them.
fn page(records: &Records, post: &Value) -> Value {
    let per_page = posted_int(post, "rowCount", 9999);
    let page = posted_int(post, "current", 1);
    let phrase = post
        .get("searchPhrase")
        .and_then(Value::as_str)
        .filter(|phrase| !phrase.is_empty());
    let kept: Vec<&(String, Map<String, Value>)> = records
        .iter()
        .filter(|(_, record)| {
            phrase.is_none_or(|phrase| {
                record
                    .values()
                    .any(|value| value.as_str().is_some_and(|text| text.contains(phrase)))
            })
        })
        .collect();
    let offset = usize::try_from((page - 1) * per_page).unwrap_or(0);
    let take = usize::try_from(per_page).unwrap_or(0);
    let mut rows: Vec<Map<String, Value>> = kept
        .iter()
        .skip(offset)
        .take(take)
        .map(|(key, record)| {
            let mut row = Map::new();
            row.insert("#".into(), json!(key));
            row.extend(record.clone());
            row
        })
        .collect();
    if let Some(Value::Object(sort)) = post.get("sort") {
        if let Some((column, order)) = sort.iter().next() {
            let text = |row: &Map<String, Value>| {
                row.get(column)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            };
            rows.sort_by(|a, b| php_compare(&text(a), &text(b)));
            if order != "asc" {
                rows.reverse();
            }
        }
    }
    json!({
        "total": kept.len(),
        "rowCount": per_page,
        "current": page,
        "rows": rows,
    })
}
