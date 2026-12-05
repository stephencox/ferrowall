//! `controllers/OPNsense/OpenVPN/Api/ServiceController.php`: Connection Status's sessions and
//! routes (`openvpn connections client,server`, with the configs' descriptions), a session's
//! kill (`openvpn kill`), an instance's start, stop and restart, and `reconfigure`.
//!
//! PHP decodes configd's JSON into arrays, so a key that reads as an integer (a legacy
//! vpnid) comes back as a number, and every record is given every record's keys (null where
//! it has none), in the order PHP's `array_merge()` collects them.

use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::param;
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{
    parameter, with_context, Failure, ModelController,
};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;
use ferrowall_model::{Backend, Config};

const OPENVPN: ModelController = ModelController {
    class: ferrowall_model::openvpn::CLASS,
    name: "instance",
    save_requires_admin: false,
};

const ROLES: [&str; 2] = ["client", "server"];

pub(super) fn routes(api: &mut Endpoints) {
    api.route("openvpn", "service", "search_sessions", |call| {
        Box::pin(search(call, sessions))
    });
    api.route("openvpn", "service", "search_routes", |call| {
        Box::pin(search(call, routes_of))
    });
    api.route("openvpn", "service", "kill_session", |call| {
        Box::pin(kill_session(call))
    });
    api.route("openvpn", "service", "start_service", |call| {
        Box::pin(service(call, "service start"))
    });
    api.route("openvpn", "service", "stop_service", |call| {
        Box::pin(service(call, "service stop"))
    });
    api.route("openvpn", "service", "restart_service", |call| {
        Box::pin(service(call, "service restart"))
    });
    api.route("openvpn", "service", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
}

/// A PHP array key as `json_encode()` writes it: an integer key (a canonical decimal in an
/// int's range) as a number.
fn php_key(key: &str) -> Value {
    let canonical = key == "0"
        || (key
            .strip_prefix('-')
            .unwrap_or(key)
            .starts_with(|c: char| ('1'..='9').contains(&c))
            && key
                .strip_prefix('-')
                .unwrap_or(key)
                .bytes()
                .all(|b| b.is_ascii_digit()));
    match key.parse::<i64>() {
        Ok(number) if canonical && key != "-0" => json!(number),
        _ => json!(key),
    }
}

/// One instance's or legacy section's entry in `getConfigs()`.
struct Configured {
    id: String,
    description: String,
    enabled: bool,
}

/// `getConfigs($role)`: the legacy sections of the role with a vpnid, then the model's
/// instances of the role, later keys replacing earlier ones in their place.
fn configs(state: &AppState, call: &Call, role: &str) -> Result<Vec<Configured>, Failure> {
    let doc = Config::open(&state.config_path)?.document;
    let mut found: Vec<Configured> = Vec::new();
    let mut put = |entry: Configured| match found.iter_mut().find(|e| e.id == entry.id) {
        Some(existing) => *existing = entry,
        None => found.push(entry),
    };
    let text = |item: &ferrowall_model::Element, tag: &str| {
        item.child(tag)
            .map(ferrowall_model::Element::text)
            .unwrap_or_default()
    };
    let section = format!("openvpn-{role}");
    for item in doc
        .root
        .child("openvpn")
        .into_iter()
        .flat_map(|openvpn| openvpn.children_named(&section))
    {
        let vpnid = text(item, "vpnid");
        if !crate::php::empty_text(&vpnid) {
            put(Configured {
                id: vpnid,
                description: text(item, "description"),
                enabled: crate::php::empty_text(&text(item, "disable")),
            });
        }
    }
    with_context(state, &doc, &call.catalog, |ctx| {
        let model = OPENVPN.load(state, ctx)?;
        if let Some(instances) = model.get_node_by_reference("Instances.Instance") {
            for (uuid, node) in instances.items() {
                let value = |tag: &str| {
                    node.child(tag)
                        .map(|field| field.value().to_string())
                        .unwrap_or_default()
                };
                if value("role") == role {
                    put(Configured {
                        id: uuid.to_string(),
                        description: value("description"),
                        enabled: !crate::php::empty_text(&value("enabled")),
                    });
                }
            }
        }
        Ok::<(), Failure>(())
    })?;
    Ok(found)
}

/// The roles asked for: `array_intersect($type, ['client', 'server'])` when `type` is an
/// array, which keeps the request's order and its repeats (`["server","client"]`, as the
/// stock filter sends both, lists the servers first); both roles, client first, otherwise.
fn roles(call: &Call) -> Vec<&'static str> {
    let wanted: Vec<Value> = match parameter(call, "type") {
        Some(Value::Array(wanted)) => wanted,
        Some(Value::Object(wanted)) => wanted.into_iter().map(|(_, value)| value).collect(),
        _ => return ROLES.to_vec(),
    };
    wanted
        .iter()
        .filter_map(|value| {
            let text = crate::php::string(value);
            ROLES.into_iter().find(|role| *role == text)
        })
        .collect()
}

/// `json_decode(configdRun('openvpn connections client,server'), true) ?? []`.
fn connections(state: &AppState) -> Map<String, Value> {
    state
        .configd
        .configd_run("openvpn connections client,server")
        .ok()
        .and_then(|answer| serde_json::from_str::<Value>(&answer).ok())
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default()
}

type Collect = fn(&AppState, &Call, &Map<String, Value>) -> Result<Vec<Value>, Failure>;

async fn search(call: Call, collect: Collect) -> Reply {
    ModelController::run(call, move |state, call| {
        let data = connections(state);
        let records = collect(state, call, &data)?;
        Ok(search_recordset_base(
            &call.post,
            &Value::Array(records),
            None,
            None,
            None,
        ))
    })
    .await
}

/// A role's entries in configd's answer, by key.
fn entries<'a>(data: &'a Map<String, Value>, role: &str) -> Vec<(&'a String, &'a Value)> {
    match data.get(role) {
        Some(Value::Object(found)) => found.iter().collect(),
        _ => Vec::new(),
    }
}

fn empty(value: Option<&Value>) -> bool {
    crate::php::empty(value)
}

/// `searchSessionsAction()`'s records.
fn sessions(
    state: &AppState,
    call: &Call,
    data: &Map<String, Value>,
) -> Result<Vec<Value>, Failure> {
    let zone = crate::php::config_timezone(&Config::open(&state.config_path)?.document);
    let mut records: Vec<Map<String, Value>> = Vec::new();
    for role in roles(call) {
        let configured = configs(state, call, role)?;
        let mut running: Vec<String> = Vec::new();
        for (idx, stats) in entries(data, role) {
            running.push(idx.clone());
            let mut stats = match stats {
                Value::Object(stats) => stats.clone(),
                _ => Map::new(),
            };
            stats.insert("type".into(), json!(role));
            stats.insert("id".into(), php_key(idx));
            stats.insert("description".into(), json!(""));
            if !empty(stats.get("timestamp")) {
                let at = match &stats["timestamp"] {
                    Value::Number(number) => number.as_i64().unwrap_or_default(),
                    other => crate::php::string(other).trim().parse().unwrap_or_default(),
                };
                stats.insert(
                    "connected_since".into(),
                    json!(crate::php::date_format("Y-m-d H:i:s", at, &zone)),
                );
            }
            if let Some(found) = configured.iter().find(|c| crate::php::loose_eq(&c.id, idx)) {
                stats.insert("description".into(), json!(found.description));
            }
            match stats.get("client_list") {
                Some(Value::Array(clients)) if !clients.is_empty() => {
                    for client in clients.clone() {
                        let mut row = stats.clone();
                        if let Value::Object(client) = &client {
                            for (key, value) in client {
                                row.insert(key.clone(), value.clone());
                            }
                        }
                        let id = format!(
                            "{}_{}",
                            crate::php::string(&row["id"]),
                            crate::php::string(&client["real_address"])
                        );
                        row.insert("id".into(), json!(id));
                        row.insert("is_client".into(), json!(true));
                        row.shift_remove("client_list");
                        row.shift_remove("routing_table");
                        records.push(row);
                    }
                }
                _ => records.push(stats),
            }
        }
        // "add non running enabled servers"
        for entry in configured {
            if entry.enabled
                && !running
                    .iter()
                    .any(|idx| crate::php::loose_eq(idx, &entry.id))
            {
                let mut row = Map::new();
                row.insert("id".into(), php_key(&entry.id));
                row.insert("service_id".into(), json!(format!("openvpn/{}", entry.id)));
                row.insert("type".into(), json!(role));
                row.insert("description".into(), json!(entry.description));
                records.push(row);
            }
        }
    }
    // "make sure all records contain the same amount of keys to prevent sorting issues."
    let mut all_keys: Vec<String> = Vec::new();
    for record in &records {
        let mut merged: Vec<String> = record.keys().cloned().collect();
        merged.extend(all_keys);
        let mut unique: Vec<String> = Vec::new();
        for key in merged {
            if !unique.contains(&key) {
                unique.push(key);
            }
        }
        all_keys = unique;
    }
    Ok(records
        .into_iter()
        .map(|mut record| {
            for key in &all_keys {
                if !record.contains_key(key) {
                    record.insert(key.clone(), Value::Null);
                }
            }
            Value::Object(record)
        })
        .collect())
}

/// `searchRoutesAction()`'s records.
fn routes_of(
    state: &AppState,
    call: &Call,
    data: &Map<String, Value>,
) -> Result<Vec<Value>, Failure> {
    let mut records = Vec::new();
    for role in roles(call) {
        let present = entries(data, role);
        if present.is_empty() {
            continue;
        }
        let configured = configs(state, call, role)?;
        for (idx, payload) in present {
            let Some(Value::Array(table)) = payload.get("routing_table") else {
                continue;
            };
            for route in table {
                let mut entry = match route {
                    Value::Object(route) => route.clone(),
                    _ => Map::new(),
                };
                entry.insert("type".into(), json!(role));
                entry.insert("id".into(), php_key(idx));
                entry.insert("description".into(), json!(""));
                if let Some(found) = configured.iter().find(|c| crate::php::loose_eq(&c.id, idx)) {
                    entry.insert("description".into(), json!(found.description));
                }
                records.push(Value::Object(entry));
            }
        }
    }
    Ok(records)
}

/// `killSessionAction()`: configd's answer when it decodes to something, else `failed`.
async fn kill_session(call: Call) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({"result": "failed"}));
    }
    let given = |name: &str| parameter(&call, name).filter(|value| !value.is_null());
    // 26.7.10: a control character in either is refused first (`/[\x00-\x1F\x7F]/u`).
    for name in ["server_id", "session_id"] {
        let control = given(name).is_some_and(|value| {
            crate::php::string(&value)
                .chars()
                .any(|c| c < ' ' || c == '\x7f')
        });
        if control {
            return Reply::Json(StatusCode::OK, json!({"result": format!("invalid {name}")}));
        }
    }
    let (server, session) = match (given("server_id"), given("session_id")) {
        (Some(server), Some(session))
            if !crate::php::string(&server).is_empty()
                && !crate::php::string(&session).is_empty() =>
        {
            (crate::php::string(&server), crate::php::string(&session))
        }
        _ => return Reply::Json(StatusCode::OK, json!({"status": "invalid"})),
    };
    let answer = call
        .state
        .configd
        .run_async(&configdp("openvpn kill", &[&server, &session]))
        .await
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    Reply::Json(
        StatusCode::OK,
        match answer {
            Some(data) if !crate::php::empty(Some(&data)) => data,
            _ => json!({"result": "failed"}),
        },
    )
}

/// `startServiceAction($id)` and the others: `service <verb> 'openvpn' '<id>'`, its answer
/// unread.
async fn service(call: Call, verb: &'static str) -> Reply {
    let id = param(&call, 0).filter(|id| !id.is_empty());
    let Some(id) = id.filter(|_| call.method == Method::POST) else {
        return Reply::Json(StatusCode::OK, json!({"result": "failed"}));
    };
    let _ = call
        .state
        .configd
        .run_async(&configdp(verb, &["openvpn", &id]))
        .await;
    Reply::Json(StatusCode::OK, json!({"result": "ok"}))
}

/// `reconfigureAction()`: `openvpn configure`, then the interface registration (26.7.10:
/// `runInterfaceRegistration()`, which refreshes the assignable devices too).
async fn reconfigure(call: Call) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({"result": "failed"}));
    }
    for action in [
        "openvpn configure",
        "interface invoke registration",
        "!interface list assign-opts",
    ] {
        let _ = call.state.configd.run_async(action).await;
    }
    Reply::Json(StatusCode::OK, json!({"result": "ok"}))
}
