//! `OPNsense\Dnsmasq\Api`: SettingsController (safe delete, tag filters,
//! option overlay, host CSV), LeasesController, and the service controller.

use serde_json::{json, Map, Value};

use super::ctl::{self, params, text};
use super::mvc::{item_leaf, Filter, Session};
use super::service::run;
use super::service_action;
use crate::areas::Request;
use crate::App;

pub const MODEL: &str = "OPNsense/Dnsmasq/Dnsmasq.xml";

/// (action noun, getBase key, model path, filter on tags)
const GRIDS: &[(&str, &str, &str, bool)] = &[
    ("host", "host", "hosts", true),
    ("domain", "domainoverride", "domainoverrides", false),
    ("tag", "tag", "dhcp_tags", false),
    ("range", "range", "dhcp_ranges", true),
    ("option", "option", "dhcp_options", true),
    ("boot", "boot", "dhcp_boot", true),
];

pub async fn answer(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    match request.controller {
        "settings" => settings(app, request, action).await,
        "leases" if action == "search" => Some(leases(app, request).await),
        "service" => service_action(app, request, action).await,
        _ => None,
    }
}

fn tags(request: &Request<'_>) -> Vec<String> {
    match params(request).get("tags") {
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).map(String::from).collect(),
        Some(Value::String(text)) if !text.is_empty() => vec![text.clone()],
        Some(Value::Object(map)) => map.values().filter_map(Value::as_str).map(String::from).collect(),
        _ => Vec::new(),
    }
}

async fn settings(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    match action {
        "get" => {
            let mut data = ctl::get(app, MODEL, "dnsmasq", request.is_get).await;
            if let Ok(doc) = crate::load_config(app) {
                let domain = doc.root.child("system").and_then(|system| system.child("domain")).map(|node| node.text()).unwrap_or_default();
                if let Some(dhcp) = data.pointer_mut("/dnsmasq/dhcp").and_then(Value::as_object_mut) {
                    dhcp.insert("%domain".into(), json!(domain));
                }
                // Dnsmasq::init(): the volatile dns_port is the configured port or 53.
                let port = data.pointer("/dnsmasq/port").and_then(Value::as_str).unwrap_or("").to_string();
                if let Some(model) = data.get_mut("dnsmasq").and_then(Value::as_object_mut) {
                    model.insert("dns_port".into(), json!(if port.is_empty() { "53".to_string() } else { port }));
                }
            }
            return Some(data);
        }
        "set" => return Some(ctl::set(app, MODEL, "dnsmasq", request).await),
        "upload_hosts" => return Some(upload_hosts(app, request)),
        "get_tag_list" => return Some(tag_list(app)),
        _ => {}
    }
    let (verb, noun) = action.split_once('_')?;
    let &(_, key, path, filtered) = GRIDS.iter().find(|(name, ..)| *name == noun)?;
    let overlay = (noun == "option").then(|| option_overlay(request));
    Some(match verb {
        "search" => {
            let wanted = tags(request);
            let by_tags = |row: &Map<String, Value>| {
                ["interface", "set_tag", "tag"].iter().any(|field| {
                    row.get(*field)
                        .and_then(Value::as_str)
                        .is_some_and(|value| value.split(',').map(str::trim).any(|value| wanted.iter().any(|tag| tag == value)))
                })
            };
            let by_uuid = |row: &Map<String, Value>| row.get("uuid").and_then(Value::as_str).is_some_and(|uuid| wanted.iter().any(|tag| tag == uuid));
            let filter: Option<Filter> = if wanted.is_empty() {
                None
            } else if noun == "tag" {
                Some(&by_uuid)
            } else if filtered {
                Some(&by_tags)
            } else {
                None
            };
            ctl::search(app, MODEL, path, None, filter, request).await
        }
        "get" => ctl::get_item(app, MODEL, key, path, request.arg(0)).await,
        "add" => ctl::add(app, MODEL, key, path, request, overlay.as_ref()),
        "set" => ctl::set_item(app, MODEL, key, path, request, overlay.as_ref()),
        "del" => ctl::del_safe(app, MODEL, path, request),
        _ => return None,
    })
}

/// `getOptionOverlay()`: a "set" option has no set_tag, a "match" option no tag/interface/force.
fn option_overlay(request: &Request<'_>) -> Value {
    let kind = request.body.and_then(|body| body.pointer("/option/type")).and_then(Value::as_str).unwrap_or("");
    match kind {
        "set" => json!({"set_tag": ""}),
        "match" => json!({"tag": "", "interface": "", "force": ""}),
        _ => json!({}),
    }
}

fn tag_list(app: &App) -> Value {
    let mut interfaces = Vec::new();
    let mut tags = Vec::new();
    if let Ok(session) = Session::open(app, MODEL) {
        if let Some(list) = session.doc.root.child("interfaces") {
            for node in list.element_children() {
                if node.child("type").map(|kind| kind.text()).as_deref() == Some("group") {
                    continue;
                }
                let descr = node.child("descr").map(|descr| descr.text()).unwrap_or_default();
                interfaces.push(json!({"value": node.name, "label": if descr.is_empty() { node.name.to_uppercase() } else { descr }}));
            }
        }
        for item in session.items("dhcp_tags") {
            tags.push(json!({"value": item.uuid, "label": item_leaf(&item, "tag")}));
        }
    }
    let by_label = |a: &Value, b: &Value| {
        let left = a["label"].as_str().unwrap_or("").to_lowercase();
        let right = b["label"].as_str().unwrap_or("").to_lowercase();
        left.cmp(&right)
    };
    tags.sort_by(by_label);
    interfaces.sort_by(by_label);
    json!({
        "tags": {"label": "Tags", "icon": "fa fa-tag text-primary", "items": tags},
        "interfaces": {"label": "Interfaces", "icon": "fa fa-ethernet text-info", "items": interfaces},
    })
}

const HOST_MAP: &[(&str, &str)] = &[("ip", "ip_address"), ("hwaddr", "hw_address"), ("host", "hostname"), ("descr", "description")];

/// `downloadHostsAction`: `asRecordSet(false, ['comments'])` as `;` separated CSV.
pub fn download_hosts(app: &App) -> String {
    let Ok(session) = Session::open(app, MODEL) else { return String::new() };
    let items = session.items("hosts");
    let mut lines = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let fields: Vec<(String, String)> = item
            .children
            .iter()
            .filter(|(name, _)| name != "comments")
            .filter_map(|(name, value)| match value {
                opn_model::NodeValue::Leaf(text) => Some((HOST_MAP.iter().find(|(from, _)| from == name).map(|(_, to)| to.to_string()).unwrap_or_else(|| name.clone()), text.clone())),
                _ => None,
            })
            .collect();
        if index == 0 {
            lines.push(fields.iter().map(|(name, _)| csv(name)).collect::<Vec<_>>().join(";"));
        }
        lines.push(fields.iter().map(|(_, value)| csv(value)).collect::<Vec<_>>().join(";"));
    }
    lines.join("\n") + if lines.is_empty() { "" } else { "\n" }
}

pub fn csv(value: &str) -> String {
    if value.contains([';', '"', '\n', ' ', '\\']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// `uploadHostsAction`: `importCsv('hosts', payload, ['host','domain','ip'])`.
fn upload_hosts(app: &App, request: &Request<'_>) -> Value {
    let Some(payload) = request.body.and_then(|body| body.get("payload")).and_then(Value::as_str).filter(|_| !request.is_get) else {
        return json!({"status": "failed"});
    };
    let separator = match (payload.find(','), payload.find(';')) {
        (Some(comma), Some(semi)) => if comma < semi { ',' } else { ';' },
        (Some(_), None) => ',',
        _ => ';',
    };
    let mut lines = payload.lines().filter(|line| !line.trim().is_empty());
    let Some(head) = lines.next() else { return json!({"status": "failed"}) };
    let heading: Vec<String> = split_csv(head, separator);
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut session) = Session::open(app, MODEL) else { return json!({"status": "failed"}) };
    let mut result = json!({"validations": [], "inserted": 0, "updated": 0, "uuids": {}, "fieldnames": heading});
    for (sequence, line) in lines.enumerate() {
        let mut record = Map::new();
        for (index, cell) in split_csv(line, separator).into_iter().enumerate() {
            if let Some(name) = heading.get(index) {
                record.insert(name.clone(), json!(cell));
            }
        }
        for (to, from) in HOST_MAP {
            if let Some(value) = record.get(*from).cloned() {
                record.insert(to.to_string(), value);
            }
        }
        let key = |item: &opn_model::ArrayItem| ["host", "domain", "ip"].iter().all(|field| item_leaf(item, field) == text(&record, field));
        let existing = session.items("hosts").into_iter().find(|item| key(item)).map(|item| item.uuid);
        let body = json!({"host": record});
        let saved = match &existing {
            Some(uuid) => session.set_base(app, "host", "hosts", uuid, Some(&body), None),
            None => session.add_base(app, "host", "hosts", Some(&body), None),
        };
        if saved["result"] == "saved" {
            let counter = if existing.is_some() { "updated" } else { "inserted" };
            result[counter] = json!(result[counter].as_i64().unwrap_or(0) + 1);
            let uuid = existing.or_else(|| saved["uuid"].as_str().map(String::from)).unwrap_or_default();
            result["uuids"][uuid] = json!(sequence);
        } else if let Some(validations) = saved.get("validations").and_then(Value::as_object) {
            for (field, message) in validations {
                if let Some(list) = result["validations"].as_array_mut() {
                    list.push(json!({"sequence": sequence, "message": message, "field": field.rsplit('.').next().unwrap_or(field)}));
                }
            }
            // the session keeps the failed row in memory; reopen it so the next row starts clean
            if let Ok(fresh) = Session::open(app, MODEL) {
                session = fresh;
            }
        }
    }
    result
}

fn split_csv(line: &str, separator: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ch if ch == separator && !quoted => out.push(std::mem::take(&mut cell)),
            ch => cell.push(ch),
        }
    }
    out.push(cell);
    out
}

/// `LeasesController::searchAction`.
async fn leases(app: &App, request: &Request<'_>) -> Value {
    let query = params(request);
    let selected: Vec<String> = match query.get("selected_interfaces") {
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).map(String::from).collect(),
        Some(Value::String(text)) if !text.is_empty() => vec![text.clone()],
        _ => Vec::new(),
    };
    let protocol = request.body.and_then(|body| body.get("selected_protocol")).and_then(Value::as_str).unwrap_or("").to_string();
    let leases: Value = serde_json::from_str(run(app, "dnsmasq list leases").await.trim()).unwrap_or(Value::Null);
    let macdb: Value = serde_json::from_str(run(app, "interface list macdb").await.trim()).unwrap_or(Value::Null);
    let doc = crate::load_config(app).ok();
    let mut ifmap: Vec<(String, String, String)> = Vec::new();
    if let Some(list) = doc.as_ref().and_then(|doc| doc.root.child("interfaces")) {
        for node in list.element_children() {
            let device = node.child("if").map(|device| device.text()).unwrap_or_default();
            let descr = node.child("descr").map(|descr| descr.text()).filter(|descr| !descr.is_empty()).unwrap_or_else(|| node.name.to_uppercase());
            ifmap.push((device, descr, node.name.clone()));
        }
    }
    let mut interfaces = Map::new();
    let mut records: Vec<Value> = leases.get("records").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut reserved_ids = Vec::new();
    let mut reserved_macs = Vec::new();
    if let Ok(session) = Session::open(app, MODEL) {
        for host in session.items("hosts") {
            let client = item_leaf(&host, "client_id");
            if client.contains(':') {
                reserved_ids.push(client.to_lowercase());
            }
            for mac in item_leaf(&host, "hwaddr").split(',').filter(|mac| !mac.is_empty()) {
                reserved_macs.push(mac.to_lowercase());
            }
        }
    }
    for record in records.iter_mut() {
        let Some(map) = record.as_object_mut() else { continue };
        map.insert("if_descr".into(), json!(""));
        map.insert("if_name".into(), json!(""));
        let device = text(map, "if");
        if let Some((_, descr, key)) = ifmap.iter().find(|(dev, ..)| !device.is_empty() && *dev == device) {
            map.insert("if_descr".into(), json!(descr));
            map.insert("if_name".into(), json!(key));
            interfaces.insert(key.clone(), json!(descr));
        }
        let mac: String = text(map, "hwaddr").replace(':', "").to_uppercase().chars().take(6).collect();
        map.insert("mac_info".into(), macdb.get(&mac).cloned().unwrap_or(json!("")));
        let mut reserved = Vec::new();
        if reserved_ids.contains(&text(map, "client_id").to_lowercase()) && !text(map, "client_id").is_empty() {
            reserved.push("client_id");
        }
        if reserved_macs.contains(&text(map, "hwaddr").to_lowercase()) && !text(map, "hwaddr").is_empty() {
            reserved.push("hwaddr");
        }
        map.insert("is_reserved".into(), json!(reserved));
    }
    let records: Vec<Value> = records
        .into_iter()
        .filter(|record| {
            let name = record.get("if_name").and_then(Value::as_str).unwrap_or("");
            let address = record.get("address").and_then(Value::as_str).unwrap_or("");
            let interface_match = selected.is_empty() || selected.iter().any(|item| item == name);
            let protocol_match = match protocol.as_str() {
                "" => true,
                "ipv4" => address.parse::<std::net::Ipv4Addr>().is_ok(),
                _ => address.parse::<std::net::Ipv6Addr>().is_ok(),
            };
            interface_match && protocol_match
        })
        .collect();
    let mut response = super::mvc::search_recordset(records, &query, Some("address"));
    response["interfaces"] = Value::Object(interfaces);
    response
}
