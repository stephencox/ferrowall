//! `controllers/OPNsense/IPsec/Api/SessionsController.php`: the connections charon knows
//! (`ipsec list status`) with their descriptions (legacy phase 1 by ikeid, Swanctl's by
//! uuid) and their child SAs' counters summed; one connection's child SAs with their
//! descriptions; connect and disconnect (`ipsec connect|disconnect '<id>'`).

use ferrowall_model::{Backend, Config};
use hyper::Method;
use serde_json::{json, Map, Value};

use super::param;
use super::status::{configd_json, empty, key_of, legacy, swanctl_items, text};
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{ModelController, Outcome};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints};
use crate::AppState;

/// The child SAs' counters a connection's record sums.
const COUNTERS: [&str; 4] = ["bytes-in", "bytes-out", "packets-in", "packets-out"];

fn is_uuid(text: &str) -> bool {
    regex::Regex::new("^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$")
        .is_ok_and(|uuid| uuid.is_match(text))
}

/// PHP's `+` of a counter and a child SA's value: an integer while both are, else a float.
fn add(total: &Value, value: &Value) -> Value {
    let number = |value: &Value| match value {
        Value::Number(number) => number.as_f64().unwrap_or(0.0),
        other => crate::php::string(other)
            .trim()
            .parse::<f64>()
            .unwrap_or(0.0),
    };
    let sum = number(total) + number(value);
    if sum.fract() == 0.0 && sum.abs() < 9.0e15 {
        json!(sum as i64)
    } else {
        json!(sum)
    }
}

/// PHP's `max($a, $b)` of two install times: the later, null below anything.
fn later(current: &Value, next: &Value) -> Value {
    if current.is_null() {
        return next.clone();
    }
    let number = |value: &Value| crate::php::string(value).trim().parse::<f64>().ok();
    match (number(current), number(next)) {
        (Some(a), Some(b)) if b > a => next.clone(),
        (Some(_), Some(_)) => current.clone(),
        _ if crate::php::string(next) > crate::php::string(current) => next.clone(),
        _ => current.clone(),
    }
}

fn search_phase1(state: &AppState, call: &Call) -> Outcome {
    let doc = Config::open(&state.config_path)?.document;
    let data = configd_json(state, "ipsec list status");
    let mut descriptions: Map<String, Value> = Map::new();
    for phase1 in legacy(&doc, "phase1") {
        let ikeid = text(phase1, "ikeid");
        if !crate::php::empty_text(&ikeid) {
            descriptions.insert(ikeid, json!(text(phase1, "descr")));
        }
    }
    for (uuid, fields) in swanctl_items(state, call, &doc, "Connections.Connection")? {
        descriptions.insert(
            uuid,
            fields.get("description").cloned().unwrap_or(json!("")),
        );
    }
    let mut records = Vec::new();
    if let (false, Value::Object(connections)) = (empty(&data), &data) {
        for (connection, payload) in connections {
            let mut record = payload.as_object().cloned().unwrap_or_default();
            // 26.7.10: `connected` first; a name neither a uuid nor `con…` has no ikeid and
            // isn't connected.
            let sas = record.get("sas").cloned().unwrap_or(Value::Null);
            record.insert("connected".into(), json!(!empty(&sas)));
            let ikeid: Option<String> = if is_uuid(connection) {
                Some(connection.clone())
            } else if connection.starts_with("con") {
                Some(
                    connection
                        .split('-')
                        .next()
                        .unwrap_or_default()
                        .chars()
                        .skip(3)
                        .collect(),
                )
            } else {
                record.insert("connected".into(), json!(false));
                None
            };
            record.insert("ikeid".into(), json!(ikeid));
            record.insert("phase1desc".into(), Value::Null);
            record.insert("name".into(), json!(connection));
            let key = ikeid.unwrap_or_default();
            if let Some(description) = descriptions.get(&key).filter(|d| !empty(d)) {
                record.insert("phase1desc".into(), description.clone());
            }
            let mut counters: Vec<Value> = vec![json!(0); COUNTERS.len()];
            let mut installed = Value::Null;
            for sa in sas.as_array().into_iter().flatten() {
                let children = &sa["child-sas"];
                if empty(children) {
                    continue;
                }
                let children: Vec<&Value> = match children {
                    Value::Object(map) => map.values().collect(),
                    Value::Array(list) => list.iter().collect(),
                    _ => Vec::new(),
                };
                for child in children {
                    for (total, name) in counters.iter_mut().zip(COUNTERS) {
                        *total = add(total, &child[name]);
                    }
                    installed = later(&installed, &child["install-time"]);
                }
            }
            record.insert("install-time".into(), installed);
            for (name, total) in COUNTERS.iter().zip(counters) {
                record.insert((*name).into(), total);
            }
            record.shift_remove("children");
            record.shift_remove("sas");
            records.push(Value::Object(record));
        }
    }
    Ok(search_recordset_base(
        &call.post,
        &Value::Array(records),
        None,
        None,
        None,
    ))
}

fn search_phase2(state: &AppState, call: &Call) -> Outcome {
    let doc = Config::open(&state.config_path)?.document;
    let selected = call
        .post
        .get("id")
        .map(crate::php::string)
        .unwrap_or_default();
    let data = configd_json(state, "ipsec list status");
    let mut reqids: Map<String, Value> = Map::new();
    for phase2 in legacy(&doc, "phase2") {
        let reqid = text(phase2, "reqid");
        if !crate::php::empty_text(&reqid) {
            reqids.insert(
                reqid,
                json!({"ikeid": text(phase2, "ikeid"), "phase2desc": text(phase2, "descr")}),
            );
        }
    }
    let mut children: Map<String, Value> = Map::new();
    for (uuid, fields) in swanctl_items(state, call, &doc, "children.child")? {
        children.insert(
            uuid,
            json!({
                "ikeid": fields.get("connection").cloned().unwrap_or(json!("")),
                "phase2desc": fields.get("description").cloned().unwrap_or(json!("")),
            }),
        );
    }
    let mut records = Vec::new();
    let sas = &data[selected.as_str()]["sas"];
    if !empty(&data[selected.as_str()]) && !empty(sas) {
        for sa in sas.as_array().into_iter().flatten() {
            let child_sas: Vec<&Value> = match &sa["child-sas"] {
                Value::Object(map) => map.values().collect(),
                Value::Array(list) => list.iter().collect(),
                _ => Vec::new(),
            };
            for child in child_sas {
                let mut record = child.as_object().cloned().unwrap_or_default();
                record.insert("remote-host".into(), sa["remote-host"].clone());
                let link = reqids
                    .get(&key_of(&child["reqid"]))
                    .filter(|link| !empty(link))
                    .or_else(|| {
                        children
                            .get(&key_of(&child["name"]))
                            .filter(|link| !empty(link))
                    });
                if let Some(Value::Object(link)) = link {
                    for (key, value) in link {
                        record.insert(key.clone(), value.clone());
                    }
                }
                for value in record.values_mut() {
                    if let Value::Array(list) = value {
                        let joined: Vec<String> = list.iter().map(crate::php::string).collect();
                        *value = json!(joined.join(" , "));
                    }
                }
                records.push(Value::Object(record));
            }
        }
    }
    Ok(search_recordset_base(
        &call.post,
        &Value::Array(records),
        None,
        None,
        None,
    ))
}

/// `connectAction($id)` and `disconnectAction($id)`: on a POST, the action with the id
/// quoted; its answer isn't read.
fn session(state: &AppState, call: &Call, action: &str) -> Value {
    if call.method != Method::POST {
        return json!({ "result": "failed" });
    }
    let id = param(call, 0).unwrap_or_default();
    let _ = state.configd.configd_run(&configdp(action, &[&id]));
    json!({ "result": "ok" })
}

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ipsec", "sessions", "search_phase1", |call| {
        Box::pin(ModelController::run(call, search_phase1))
    });
    api.route("ipsec", "sessions", "search_phase2", |call| {
        Box::pin(ModelController::run(call, search_phase2))
    });
    api.route("ipsec", "sessions", "connect", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            Ok(session(state, call, "ipsec connect"))
        }))
    });
    api.route("ipsec", "sessions", "disconnect", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            Ok(session(state, call, "ipsec disconnect"))
        }))
    });
}
