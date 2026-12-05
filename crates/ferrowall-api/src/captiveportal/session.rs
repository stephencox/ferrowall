//! `CaptivePortal/Api/SessionController.php`: the portal's sessions through configd's
//! `captiveportal list_clients` (all zones, or one zone that exists), searched by user name
//! (`selected_zones` narrowing them: PHP's TypeError, a 500, for a non-empty value that isn't
//! a list); the zones by id and description (`asort()`); a session disconnected; and a client
//! allowed into a zone through the API (an active one's session, else configd's raw answer).

use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::{param, ZONES};
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{with_context, Failure, ModelController};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("captiveportal", "session", "list", |call| {
        Box::pin(list(call))
    });
    api.route("captiveportal", "session", "search", |call| {
        Box::pin(search(call))
    });
    api.route("captiveportal", "session", "zones", |call| {
        Box::pin(zones(call))
    });
    api.route("captiveportal", "session", "disconnect", |call| {
        Box::pin(disconnect(call))
    });
    api.route("captiveportal", "session", "connect", |call| {
        Box::pin(connect(call))
    });
}

fn configd(state: &AppState, event: &str) -> String {
    state.configd.php_answer(event)
}

/// `json_decode($answer, true)`, `None` for what isn't JSON.
fn decoded(answer: &str) -> Option<Value> {
    serde_json::from_str::<Value>(answer)
        .ok()
        .map(crate::php::assoc)
}

/// The zones' ids and descriptions, from the stored model.
fn zone_list(state: &AppState, call: &Call) -> Result<Vec<(String, String)>, Failure> {
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    with_context(state, &doc, &call.catalog, |ctx| {
        let model = ZONES.load(state, ctx)?;
        let value = |item: &ferrowall_model::Field, tag: &str| {
            item.child(tag)
                .map(|field| field.value().to_string())
                .unwrap_or_default()
        };
        Ok(model
            .get_node_by_reference("zones.zone")
            .map(|zones| {
                zones
                    .items()
                    .map(|(_, zone)| (value(zone, "zoneid"), value(zone, "description")))
                    .collect()
            })
            .unwrap_or_default())
    })
}

/// `listAction($zoneid)`: the zone's clients (`getByZoneID()`: `===`, so only a zone id
/// given in the path), `[]` for no such zone.
fn clients(state: &AppState, call: &Call, zoneid: Option<&str>) -> Result<Value, Failure> {
    let known = zoneid.is_some_and(|id| {
        zone_list(state, call).is_ok_and(|zones| zones.iter().any(|(zone, _)| zone == id))
    });
    let Some(zoneid) = zoneid.filter(|_| known) else {
        return Ok(json!([]));
    };
    Ok(decoded(&configd(
        state,
        &configdp("captiveportal list_clients", &[zoneid]),
    ))
    .unwrap_or(Value::Null))
}

async fn list(call: Call) -> Reply {
    let zoneid = param(&call, 0);
    let outcome = ModelController::run(call, move |state, call| {
        clients(state, call, zoneid.as_deref())
    })
    .await;
    // json_decode() of nothing: an action answering null sends an empty body.
    match outcome {
        Reply::Json(_, Value::Null) => Reply::from_php(None),
        other => other,
    }
}

/// PHP 8's comparison of two strings, as `asort()` sorts: numerically when both are
/// numeric, byte for byte otherwise.
fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    let number = |text: &str| -> Option<f64> {
        if ferrowall_model::is_numeric(text) {
            text.trim().parse().ok()
        } else {
            None
        }
    };
    match (number(a), number(b)) {
        (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal),
        _ => a.cmp(b),
    }
}

/// `searchAction()`.
async fn search(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let selected = call.post.get("selected_zones").cloned().or_else(|| {
            crate::mvc::request::parse_str(&call.query)
                .get("selected_zones")
                .cloned()
        });
        let records = decoded(&configd(state, "captiveportal list_clients")).unwrap_or(Value::Null);
        let none = crate::php::empty(selected.as_ref());
        let list: Vec<Value> = match &selected {
            Some(Value::Array(items)) => items.clone(),
            Some(Value::Object(items)) => items.values().cloned().collect(),
            _ if none => Vec::new(),
            _ => {
                // in_array() of a string: PHP's TypeError, once there is a record to filter.
                let any = matches!(&records, Value::Array(rows) if !rows.is_empty())
                    || matches!(&records, Value::Object(rows) if !rows.is_empty());
                if any {
                    return Err(Failure::Other(ferrowall_model::Error::Model(
                        "in_array(): Argument #2 ($haystack) must be of type array".into(),
                    )));
                }
                Vec::new()
            }
        };
        let mut filter = |record: &mut Map<String, Value>| {
            none || {
                let zone = crate::php::string(record.get("zoneid").unwrap_or(&Value::Null));
                list.iter()
                    .any(|item| crate::php::loose_eq(&crate::php::string(item), &zone))
            }
        };
        Ok(search_recordset_base(
            &call.post,
            &records,
            None,
            Some("userName"),
            Some(&mut filter),
        ))
    })
    .await
}

/// `zonesAction()`: each zone's description by its id, sorted by description.
async fn zones(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let mut zones = zone_list(state, call)?;
        zones.sort_by(|a, b| compare(&a.1, &b.1));
        let map: Map<String, Value> = zones
            .into_iter()
            .map(|(id, description)| (id, json!(description)))
            .collect();
        Ok(crate::php::assoc(Value::Object(map)))
    })
    .await
}

/// `disconnectAction()`: on a POST with a session id, configd's answer (or "Illegal
/// response").
async fn disconnect(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let Some(session) = call
            .post
            .get("sessionId")
            .filter(|_| call.method == Method::POST)
        else {
            return Ok(json!([]));
        };
        let answer = configd(
            state,
            &configdp(
                "captiveportal disconnect",
                &[&crate::php::string(session), "Admin-Reset"],
            ),
        );
        Ok(decoded(&answer)
            .filter(|status| !status.is_null())
            .unwrap_or_else(|| json!({"status": "Illegal response"})))
    })
    .await
}

/// `connectAction($zoneid)`: on a POST, the zone's active session for the posted address,
/// or configd's raw answer to allowing the client (`API`).
async fn connect(call: Call) -> Reply {
    let zoneid = param(&call, 0);
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!([]));
    }
    let state = std::sync::Arc::clone(&call.state);
    let posted = |name: &str| {
        crate::php::strip_tags(&crate::php::string(
            call.post.get(name).unwrap_or(&Value::Null),
        ))
    };
    let (user, ip) = (posted("user"), posted("ip"));
    let outcome = ModelController::run(call, move |_, call| {
        let active = clients(&state, call, zoneid.as_deref())?;
        if zoneid.is_none()
            || !zone_list(&state, call)?
                .iter()
                .any(|(zone, _)| Some(zone.as_str()) == zoneid.as_deref())
        {
            return Ok(json!([]));
        }
        let rows: Vec<Value> = match active {
            Value::Array(rows) => rows,
            Value::Object(rows) => rows.into_iter().map(|(_, row)| row).collect(),
            _ => Vec::new(),
        };
        if let Some(found) = rows
            .into_iter()
            .find(|row| crate::php::loose_eq(&crate::php::string(&row["ipAddress"]), &ip))
        {
            return Ok(found);
        }
        let zone = zoneid.clone().unwrap_or_default();
        let answer = configd(
            &state,
            &configdp("captiveportal allow", &[&zone, &user, &ip, "API"]),
        );
        Ok(if answer.is_empty() {
            json!([])
        } else {
            json!(answer)
        })
    })
    .await;
    match outcome {
        Reply::Json(status, Value::String(text)) => Reply::Text(status, text),
        other => other,
    }
}
