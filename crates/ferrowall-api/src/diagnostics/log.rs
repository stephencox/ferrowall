//! `controllers/OPNsense/Diagnostics/Api/LogController.php`: its `__call()`, so that
//! `/api/diagnostics/log/<module>/<scope>[/<action>]` reads any log configd knows. A POST
//! searches (`system diag log`) or, with `clear`, clears (`system clear log`); a GET
//! exports (`system diag log_stream`, as CSV) or follows (`system diag log_live`, as server
//! sent events), both streamed from configd.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use crate::backend::configdp;
use crate::base::search_recordset_base::posted_int;
use crate::mvc::request::parse_str;
use crate::mvc::response::htmlspecialchars_quotes;
use crate::mvc::router::{Call, Reply};
use crate::mvc::stream::Streamed;

/// The poll timeout PHP gives both streams.
const STREAM_POLL: Duration = Duration::from_secs(60);

/// `$this->request->get($name)`: the body first, then the query.
fn request(call: &Call, name: &str) -> Option<Value> {
    call.post
        .get(name)
        .cloned()
        .or_else(|| parse_str(&call.query).get(name).cloned())
}

/// A parameter as configdpRun() quotes it: `escapeshellarg()` of its string.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(true) => Some("1".into()),
        Value::Null | Value::Bool(false) => Some(String::new()),
        // escapeshellarg() of an array: a TypeError.
        Value::Array(_) | Value::Object(_) => None,
    }
}

/// `get('severity', 'string', '')`, imploded with commas when a list.
fn severities(call: &Call) -> Option<String> {
    match request(call, "severity") {
        None => Some(String::new()),
        Some(Value::Array(list)) => list
            .iter()
            .map(|item| text(item).map(|item| htmlspecialchars_quotes(&item)))
            .collect::<Option<Vec<String>>>()
            .map(|list| list.join(",")),
        Some(value) => text(&value).map(|item| htmlspecialchars_quotes(&item)),
    }
}

fn unexpected() -> Reply {
    Reply::Error(
        StatusCode::INTERNAL_SERVER_ERROR,
        json!({ "errorMessage": "Unexpected error, check log for details" }),
    )
}

/// `__call($name, $arguments)` for `<module>Action`.
pub fn call(call: Call) -> Pin<Box<dyn Future<Output = Reply> + Send>> {
    Box::pin(async move {
        let name = &call.route.action;
        let module = name.strip_suffix("Action").unwrap_or(name).to_string();
        let scope = call.route.params.first().cloned().unwrap_or_default();
        let action = call.route.params.get(1).cloned().unwrap_or_default();
        let Some(phrase) = request(&call, "searchPhrase").map_or(Some(String::new()), |v| text(&v))
        else {
            return unexpected();
        };
        let Some(severities) = severities(&call) else {
            return unexpected();
        };
        let Some(valid_from) = request(&call, "validFrom").map_or(Some("0".into()), |v| text(&v))
        else {
            return unexpected();
        };
        let state = &call.state;
        if call.method == Method::POST {
            if action == "clear" {
                let _ = state
                    .configd
                    .run_async(&configdp("system clear log", &[&module, &scope]))
                    .await;
                return Reply::Json(StatusCode::OK, json!({"status": "ok"}));
            }
            return search(&call, &module, &scope, &phrase, &severities, &valid_from).await;
        }
        if call.method == Method::GET {
            if action == "export" {
                let event = configdp(
                    "system diag log_stream",
                    &["0", "0", &phrase, &module, &scope, &severities, &valid_from],
                );
                return Reply::Stream(Streamed {
                    // PHP adds its default charset to a text/* type.
                    headers: vec![
                        ("content-type", "text/csv;charset=UTF-8".into()),
                        (
                            "content-disposition",
                            format!("attachment; filename={scope}.log"),
                        ),
                        ("content-transfer-encoding", "binary".into()),
                        ("pragma", "no-cache".into()),
                        ("expires", "0".into()),
                    ],
                    chunks: state.configd.stream(&event, STREAM_POLL, false),
                });
            }
            if action == "live" {
                let offset = request(&call, "offset").map_or(0, |value| {
                    posted_int(&json!({ "offset": value }), "offset", 0)
                });
                let event = configdp(
                    "system diag log_live",
                    &[&offset.to_string(), &phrase, &module, &scope, &severities],
                );
                // An API key client gets the stream as it is; a browser, escaped.
                let escape = call.api_key.is_none();
                return Reply::Stream(Streamed {
                    headers: vec![
                        ("content-type", "text/event-stream;charset=UTF-8".into()),
                        ("cache-control", "no-cache".into()),
                        ("x-accel-buffering", "no".into()),
                    ],
                    chunks: state.configd.stream(&event, STREAM_POLL, escape),
                });
            }
        }
        Reply::Json(StatusCode::OK, json!([]))
    })
}

/// The search: `system diag log` with the page asked for, and the answer completed as the
/// grid reads it.
async fn search(
    call: &Call,
    module: &str,
    scope: &str,
    phrase: &str,
    severities: &str,
    valid_from: &str,
) -> Reply {
    // Limited, so a search can't run the backend out of memory.
    let per_page = match posted_int(&call.post, "rowCount", -1) {
        -1 => 5000,
        given => given,
    }
    .min(9999);
    let current = posted_int(&call.post, "current", 1);
    let offset = (current - 1).saturating_mul(per_page);
    let event = configdp(
        "system diag log",
        &[
            &per_page.to_string(),
            &offset.to_string(),
            phrase,
            module,
            scope,
            severities,
            valid_from,
        ],
    );
    let response = call
        .state
        .configd
        .run_async(&event)
        .await
        .unwrap_or_default();
    match serde_json::from_str::<Value>(&response) {
        // `$result != null`: an empty array is null to PHP's loose comparison.
        Ok(Value::Object(mut result)) if !result.is_empty() => {
            let rows = match result.get("rows") {
                Some(Value::Array(rows)) => rows.len(),
                Some(Value::Object(rows)) => rows.len(),
                // count() of anything else: a TypeError.
                _ => return unexpected(),
            };
            let total = result.get("total_rows").cloned().unwrap_or(Value::Null);
            result.insert("rowCount".into(), json!(rows));
            result.insert("total".into(), total);
            result.insert("current".into(), json!(current));
            Reply::Json(StatusCode::OK, Value::Object(result))
        }
        _ => Reply::Json(StatusCode::OK, json!([])),
    }
}
