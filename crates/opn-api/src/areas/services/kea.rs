//! `OPNsense\Kea\Api`: Dhcpv4/Dhcpv6 (safe delete, sorted grids, CSV),
//! Ddns, CtrlAgent, Leases4/Leases6, and the service controller.

use serde_json::{json, Map, Value};

use super::ctl::{self, sorted, text, GridDef};
use super::mvc::{item_leaf, Session};
use super::service::run;
use super::{configdp, service_action};
use crate::areas::Request;
use crate::App;

pub const V4: &str = "OPNsense/Kea/KeaDhcpv4.xml";
pub const V6: &str = "OPNsense/Kea/KeaDhcpv6.xml";

const GRIDS4: &[GridDef] = &[
    sorted("subnet", "subnet4", "subnets.subnet4", "subnet"),
    sorted("reservation", "reservation", "reservations.reservation", "hw_address"),
    sorted("option", "option", "options.option", "option"),
    sorted("peer", "peer", "ha_peers.peer", "name"),
];

const GRIDS6: &[GridDef] = &[
    sorted("subnet", "subnet6", "subnets.subnet6", "subnet"),
    sorted("reservation", "reservation", "reservations.reservation", "duid"),
    sorted("option", "option", "options.option", "option"),
    GridDef { noun: "pd_pool", key: "pd_pool", path: "pd_pools.pd_pool", fields: None, sort: None },
    sorted("peer", "peer", "ha_peers.peer", "name"),
];

pub async fn answer(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    match request.controller {
        "dhcpv4" => dhcp(app, request, action, V4, "dhcpv4", GRIDS4).await,
        "dhcpv6" => dhcp(app, request, action, V6, "dhcpv6", GRIDS6).await,
        "ddns" => model_general(app, request, action, "OPNsense/Kea/KeaDdns.xml", "ddns").await,
        "ctrl_agent" => model_general(app, request, action, "OPNsense/Kea/KeaCtrlAgent.xml", "ctrlagent").await,
        "leases4" => leases(app, request, action, "kea list leases4").await,
        "leases6" => leases(app, request, action, "kea list leases6").await,
        "service" => service_action(app, request, action).await,
        _ => None,
    }
}

/// `getAction()` trimmed to the `general` container, base `setAction()`.
async fn model_general(app: &App, request: &Request<'_>, action: &str, rel: &str, name: &str) -> Option<Value> {
    match action {
        "get" => {
            let data = ctl::get(app, rel, name, request.is_get).await;
            Some(match data.get(name).and_then(|node| node.get("general")) {
                Some(general) => json!({name: {"general": general}}),
                None => data,
            })
        }
        "set" => Some(ctl::set(app, rel, name, request).await),
        _ => None,
    }
}

async fn dhcp(app: &App, request: &Request<'_>, action: &str, rel: &str, name: &str, grids: &[GridDef]) -> Option<Value> {
    match action {
        "get" => {
            let data = ctl::get(app, rel, name, request.is_get).await;
            let Some(model) = data.get(name) else { return Some(data) };
            let mut ha = model.get("ha").cloned().unwrap_or(json!({}));
            if let Ok(doc) = crate::load_config(app) {
                let host = doc.root.child("system").and_then(|system| system.child("hostname")).map(|node| node.text()).unwrap_or_default();
                if let Some(map) = ha.as_object_mut() {
                    map.insert("%this_server_name".into(), json!(host));
                }
            }
            Some(json!({name: {"general": model.get("general"), "lexpire": model.get("lexpire"), "ha": ha}}))
        }
        "upload_reservations" => Some(upload_reservations(app, request, rel, name)),
        _ => ctl::standard_with(app, request, action, rel, Some(name), grids, true).await,
    }
}

/// `downloadReservationsAction`: reservations without `subnet`, `;` separated.
pub fn download_reservations(app: &App, rel: &str) -> String {
    let Ok(session) = Session::open(app, rel) else { return String::new() };
    let mut lines = Vec::new();
    for (index, item) in session.items("reservations.reservation").iter().enumerate() {
        let fields: Vec<(String, String)> = item
            .children
            .iter()
            .filter(|(name, _)| name != "subnet")
            .filter_map(|(name, value)| match value {
                opn_model::NodeValue::Leaf(text) => Some((name.clone(), text.clone())),
                _ => None,
            })
            .collect();
        if index == 0 {
            lines.push(fields.iter().map(|(name, _)| super::dnsmasq::csv(name)).collect::<Vec<_>>().join(";"));
        }
        lines.push(fields.iter().map(|(_, value)| super::dnsmasq::csv(value)).collect::<Vec<_>>().join(";"));
    }
    lines.join("\n") + if lines.is_empty() { "" } else { "\n" }
}

fn in_cidr(address: &str, cidr: &str) -> bool {
    let Some((network, bits)) = cidr.split_once('/') else { return false };
    let Ok(bits) = bits.parse::<u32>() else { return false };
    match (address.parse::<std::net::IpAddr>(), network.parse::<std::net::IpAddr>()) {
        (Ok(std::net::IpAddr::V4(addr)), Ok(std::net::IpAddr::V4(net))) if bits <= 32 => {
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
            u32::from(addr) & mask == u32::from(net) & mask
        }
        (Ok(std::net::IpAddr::V6(addr)), Ok(std::net::IpAddr::V6(net))) if bits <= 128 => {
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
            u128::from(addr) & mask == u128::from(net) & mask
        }
        _ => false,
    }
}

/// `uploadReservationsAction`: CSV import keyed on hw_address (v4) / duid (v6) + subnet.
fn upload_reservations(app: &App, request: &Request<'_>, rel: &str, name: &str) -> Value {
    let Some(payload) = request.body.and_then(|body| body.get("payload")).and_then(Value::as_str).filter(|_| !request.is_get) else {
        return json!({"status": "failed"});
    };
    let key_field = if name == "dhcpv4" { "hw_address" } else { "duid" };
    let subnet_path = if name == "dhcpv4" { "subnets.subnet4" } else { "subnets.subnet6" };
    let separator = match (payload.find(','), payload.find(';')) {
        (Some(comma), Some(semi)) => if comma < semi { ',' } else { ';' },
        (Some(_), None) => ',',
        _ => ';',
    };
    let mut lines = payload.lines().filter(|line| !line.trim().is_empty());
    let Some(head) = lines.next() else { return json!({"status": "failed"}) };
    let heading: Vec<String> = head.split(separator).map(|cell| cell.trim_matches('"').to_string()).collect();
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut session) = Session::open(app, rel) else { return json!({"status": "failed"}) };
    let subnets: Vec<(String, String)> = session.items(subnet_path).iter().map(|item| (item_leaf(item, "subnet"), item.uuid.clone())).collect();
    let mut result = json!({"validations": [], "inserted": 0, "updated": 0, "uuids": {}, "fieldnames": heading});
    for (sequence, line) in lines.enumerate() {
        let mut record = Map::new();
        for (index, cell) in line.split(separator).enumerate() {
            if let Some(field) = heading.get(index) {
                record.insert(field.clone(), json!(cell.trim_matches('"')));
            }
        }
        let address = text(&record, "ip_address");
        if !address.is_empty() {
            for (subnet, uuid) in &subnets {
                if in_cidr(&address, subnet) {
                    record.insert("subnet".into(), json!(uuid));
                }
            }
        }
        let existing = session
            .items("reservations.reservation")
            .into_iter()
            .find(|item| item_leaf(item, key_field) == text(&record, key_field) && item_leaf(item, "subnet") == text(&record, "subnet"))
            .map(|item| item.uuid);
        let body = json!({"reservation": record});
        let saved = match &existing {
            Some(uuid) => session.set_base(app, "reservation", "reservations.reservation", uuid, Some(&body), None),
            None => session.add_base(app, "reservation", "reservations.reservation", Some(&body), None),
        };
        if saved["result"] == "saved" {
            let counter = if existing.is_some() { "updated" } else { "inserted" };
            result[counter] = json!(result[counter].as_i64().unwrap_or(0) + 1);
            let uuid = existing.or_else(|| saved["uuid"].as_str().map(String::from)).unwrap_or_default();
            result["uuids"][uuid] = json!(sequence);
        } else {
            for (field, message) in saved.get("validations").and_then(Value::as_object).cloned().unwrap_or_default() {
                if let Some(list) = result["validations"].as_array_mut() {
                    list.push(json!({"sequence": sequence, "message": message, "field": field.rsplit('.').next().unwrap_or(&field)}));
                }
            }
            if let Ok(fresh) = Session::open(app, rel) {
                session = fresh;
            }
        }
    }
    result
}

/// `LeasesController::searchAction` and `delLeaseAction`.
async fn leases(app: &App, request: &Request<'_>, action: &str, event: &str) -> Option<Value> {
    match action {
        "search" => {}
        "del_lease" => {
            if request.is_get {
                return Some(json!({"status": "error", "message": "Invalid request method"}));
            }
            let ips = request.arg(0).unwrap_or("");
            if ips.is_empty() {
                return Some(json!({"status": "error", "message": "Missing lease IP parameter"}));
            }
            let results: Value = serde_json::from_str(run(app, &configdp("kea delete lease", &[ips])).await.trim()).unwrap_or(Value::Null);
            let empty = results.as_object().is_none_or(Map::is_empty);
            if empty {
                return Some(json!({"errorMessage": "Invalid backend response", "errorTitle": "An error occurred"}));
            }
            if let Some(failed) = results.get("failed").and_then(Value::as_array).filter(|list| !list.is_empty()) {
                let list: Vec<String> = failed.iter().map(|item| item.as_str().map(String::from).unwrap_or_else(|| item.to_string())).collect();
                return Some(json!({"errorMessage": format!("Failed to delete lease(s): {}", list.join(", ")), "errorTitle": "An error occurred"}));
            }
            return Some(json!({"status": "ok"}));
        }
        _ => return None,
    }
    let query = ctl::params(request);
    let selected: Vec<String> = match query.get("selected_interfaces") {
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).map(String::from).collect(),
        Some(Value::String(text)) if !text.is_empty() => vec![text.clone()],
        _ => Vec::new(),
    };
    let leases: Value = serde_json::from_str(run(app, event).await.trim()).unwrap_or(Value::Null);
    let macdb: Value = serde_json::from_str(run(app, "interface list macdb").await.trim()).unwrap_or(Value::Null);
    let mut ifmap: Vec<(String, String, String)> = Vec::new();
    if let Some(list) = crate::load_config(app).ok().and_then(|doc| doc.root.child("interfaces").cloned()) {
        for node in list.element_children() {
            let device = node.child("if").map(|device| device.text()).unwrap_or_default();
            let descr = node.child("descr").map(|descr| descr.text()).filter(|descr| !descr.is_empty()).unwrap_or_else(|| node.name.to_uppercase());
            ifmap.push((device, descr, node.name.clone()));
        }
    }
    let mut records: Vec<Value> = leases.get("records").and_then(Value::as_array).cloned().unwrap_or_default();
    let (mut active, mut inactive) = (0, 0);
    let mut interfaces = Map::new();
    for record in records.iter_mut() {
        let Some(map) = record.as_object_mut() else { continue };
        if map.get("state").and_then(Value::as_i64) == Some(0) {
            active += 1;
        } else {
            inactive += 1;
        }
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
    }
    let total = records.len();
    let records: Vec<Value> = records
        .into_iter()
        .filter(|record| selected.is_empty() || selected.iter().any(|item| Some(item.as_str()) == record.get("if_name").and_then(Value::as_str)))
        .collect();
    let mut response = super::mvc::search_recordset(records, &query, Some("address"));
    response["stats"] = json!({"active": active, "inactive": inactive, "total": total});
    response["interfaces"] = Value::Object(interfaces);
    Some(response)
}
