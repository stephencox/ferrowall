//! Firewall states, pfTop, and alias-table reads.
//! Payloads come from fixtures. Kill and flush send configd events and do not
//! change a live packet filter.

use serde_json::{json, Value};

use super::{configd, fixture_file, ip_ok, load_config, App, Json};

pub fn query_states(app: &App, body: Option<&Value>) -> Json<Value> {
    let Some(raw) = fixture_file("firewall-states") else {
        return Json(json!({"rows": [], "rowCount": 0, "total": 0, "current": 1}));
    };
    let phrase = body
        .and_then(|value| value.get("searchPhrase"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let names = interface_names(app);
    let mut rows = Vec::new();
    for row in raw.get("details").and_then(Value::as_array).into_iter().flatten() {
        let text = row.to_string().to_lowercase();
        if !phrase.is_empty() && !text.contains(&phrase) {
            continue;
        }
        let mut copy = row.clone();
        if let Some(object) = copy.as_object_mut() {
            let iface = object.get("iface").and_then(Value::as_str).unwrap_or("");
            if let Some(name) = names.iter().find(|(device, _)| device == iface).map(|(_, name)| name.clone()) {
                object.insert("interface".into(), json!(name));
            }
        }
        rows.push(copy);
    }
    let total = raw.get("total_entries").cloned().unwrap_or_else(|| json!(rows.len()));
    let count = rows.len();
    Json(json!({"rows": rows, "rowCount": count, "total": total, "current": 1}))
}

pub fn query_pf_top(body: Option<&Value>) -> Json<Value> {
    let Some(raw) = fixture_file("firewall-pftop") else {
        return Json(json!({"rows": [], "rowCount": 0, "total": 0, "current": 1}));
    };
    let phrase = body
        .and_then(|value| value.get("searchPhrase"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let ruleid = body.and_then(|value| value.get("ruleid")).and_then(Value::as_str).unwrap_or("");
    let labels = raw.get("metadata").and_then(|value| value.get("labels"));
    let mut rows = Vec::new();
    for row in raw.get("details").and_then(Value::as_array).into_iter().flatten() {
        let mut copy = row.clone();
        if let Some(object) = copy.as_object_mut() {
            let rule = object.get("rule").and_then(Value::as_str).unwrap_or("");
            if let Some(label) = labels.and_then(|labels| labels.get(rule)) {
                if let Some(rid) = label.get("rid") {
                    object.insert("label".into(), rid.clone());
                }
                if let Some(descr) = label.get("descr") {
                    object.insert("descr".into(), descr.clone());
                }
            }
        }
        let label = copy.get("label").and_then(Value::as_str).unwrap_or("");
        if !ruleid.is_empty() && label != ruleid {
            continue;
        }
        if !phrase.is_empty() && !copy.to_string().contains(phrase) {
            continue;
        }
        rows.push(copy);
    }
    let count = rows.len();
    Json(json!({"rows": rows, "rowCount": count, "total": count, "current": 1}))
}

pub fn query_pf_top_summary(body: Option<&Value>) -> Json<Value> {
    let addresses = body
        .and_then(|value| value.get("addresses"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut items = serde_json::Map::new();
    for address in addresses.split(',') {
        let address = address.trim();
        if ip_ok(address) {
            items.insert(address.into(), json!({"bytes": 0, "states": 0}));
        }
    }
    if let Some(raw) = fixture_file("firewall-pftop") {
        for row in raw.get("details").and_then(Value::as_array).into_iter().flatten() {
            let bytes = row.get("bytes").and_then(Value::as_i64).unwrap_or(0);
            for field in ["src_addr", "dst_addr", "gw_addr"] {
                let Some(address) = row.get(field).and_then(Value::as_str) else {
                    continue;
                };
                let Some(item) = items.get_mut(address) else {
                    continue;
                };
                if let Some(object) = item.as_object_mut() {
                    let current = object.get("bytes").and_then(Value::as_i64).unwrap_or(0);
                    let states = object.get("states").and_then(Value::as_i64).unwrap_or(0);
                    object.insert("bytes".into(), json!(current + bytes));
                    object.insert("states".into(), json!(states + 1));
                }
            }
        }
    }
    Json(json!({"items": items}))
}

pub fn pf_states() -> Json<Value> {
    Json(fixture_file("firewall-state-size").unwrap_or_else(|| json!({"result": "failed"})))
}

pub fn pf_statistics(section: &str) -> Json<Value> {
    if section == "info" {
        return Json(fixture_file("firewall-pf-info").unwrap_or_else(|| json!({})));
    }
    Json(json!({}))
}

pub fn alias_tables() -> Json<Value> {
    let mut names = fixture_file("filter-tables")
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default();
    names.sort_by(|left, right| {
        json_str(left)
            .to_lowercase()
            .cmp(&json_str(right).to_lowercase())
            .then_with(|| json_str(left).cmp(&json_str(right)))
    });
    Json(Value::Array(names))
}

pub fn alias_table(app: &App, name: &str) -> Json<Value> {
    if !alias_exists(app, name) {
        return Json(json!({"rows": [], "rowCount": 0, "total": 0, "current": 1}));
    }
    let rows = fixture_file("filter-table")
        .and_then(|value| value.get("items").cloned())
        .unwrap_or_else(|| json!([]));
    let count = rows.as_array().map(Vec::len).unwrap_or(0);
    Json(json!({"rows": rows, "rowCount": count, "total": count, "current": 1}))
}

pub fn find_references(body: Option<&Value>) -> Json<Value> {
    let Some(ip) = body.and_then(|value| value.get("ip")).and_then(Value::as_str) else {
        return Json(json!({"status": "IP parameter not specified!"}));
    };
    if ip.is_empty()
        || ip
            .chars()
            .any(|ch| !matches!(ch, '0'..='9' | 'a'..='f' | 'A'..='F' | ':' | '.' | '/' | '_'))
    {
        return Json(json!({"status": "Not an IP address!"}));
    }
    Json(fixture_file("filter-references").unwrap_or_else(|| json!({"status": "failed"})))
}

pub async fn run_event(app: &App, event: &str, ok: Value) -> Json<Value> {
    match configd::run(&app.inner.configd_socket, event).await {
        Ok(_) => Json(ok),
        Err(message) => Json(json!({"status": "failed", "result": "failed", "status_msg": message, "event": event})),
    }
}

pub fn kill_states_event(body: Option<&Value>) -> Result<String, ()> {
    let filter = body.and_then(|value| value.get("filter")).and_then(Value::as_str).unwrap_or("");
    let ruleid = body.and_then(|value| value.get("ruleid")).and_then(Value::as_str).unwrap_or("");
    if filter.is_empty() && ruleid.is_empty() {
        return Err(());
    }
    if filter.contains(['\n', '\r']) || !ruleid.is_empty() && !hex_ok(ruleid) {
        return Err(());
    }
    Ok(format!("filter kill states {filter} {ruleid}"))
}

pub fn del_state_event(stateid: &str, creatorid: &str) -> Result<String, ()> {
    if !hex_ok(stateid) || !hex_ok(creatorid) {
        return Err(());
    }
    Ok(format!("filter kill state {stateid} {creatorid}"))
}

fn hex_ok(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn json_str(value: &Value) -> String {
    value.as_str().unwrap_or("").to_string()
}

fn interface_names(app: &App) -> Vec<(String, String)> {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(document) = load_config(app) else {
        return Vec::new();
    };
    let Some(interfaces) = document.root.child("interfaces") else {
        return Vec::new();
    };
    interfaces
        .element_children()
        .filter_map(|element| {
            let device = element.child("if").map(|node| node.text()).unwrap_or_default();
            if device.is_empty() {
                return None;
            }
            let descr = element.child("descr").map(|node| node.text()).unwrap_or_default();
            let name = if descr.is_empty() { element.name.clone() } else { descr };
            Some((device, name))
        })
        .collect()
}

fn alias_exists(app: &App, name: &str) -> bool {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(document) = load_config(app) else {
        return false;
    };
    let Some(aliases) = document
        .root
        .child("OPNsense")
        .and_then(|node| node.child("Firewall"))
        .and_then(|node| node.child("Alias"))
        .and_then(|node| node.child("aliases"))
    else {
        return false;
    };
    let mut found = false;
    for alias in aliases.children_named("alias") {
        if alias.child("name").map(|node| node.text()).unwrap_or_default() == name {
            found = true;
            break;
        }
    }
    found
}
