//! `OPNsense\Diagnostics\Api\InterfaceController` (26.7): ARP/NDP tables,
//! routes, netstat statistics, CARP/VIP status and pfsync nodes, all read
//! live from configd.

use axum::response::Response;
use serde_json::{json, Map, Value};

use super::super::Request;
use super::php::{self, J};
use super::{mvc, options};
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "diagnostics" || request.controller != "interface" {
        return None;
    }
    let response = match request.action {
        "get_interface_names" => php::ok_j(interface_names(app)),
        "get_arp" => php::php_return(get_arp(app, request).await),
        "search_arp" => php::ok(php::search_recordset(records(get_arp(app, request).await), request, None, &|_| true)),
        "flush_arp" => {
            if request.is_get {
                php::ok(json!({"message": "error"}))
            } else {
                php::php_return(Some(Value::String(php::configd_run(app, "interface flush arp").await)))
            }
        }
        "get_ndp" => php::php_return(get_ndp(app).await),
        "search_ndp" => php::ok(php::search_recordset(records(get_ndp(app).await), request, None, &|_| true)),
        "get_routes" => php::php_return(get_routes(app, request).await),
        "del_route" => del_route(app, request).await,
        "get_protocol_statistics" => ordered(app, "interface show protocol").await,
        "get_memory_statistics" => ordered(app, "interface show memory").await,
        "get_bpf_statistics" => ordered(app, "interface show bpf").await,
        "get_netisr_statistics" => ordered(app, "interface show netisr").await,
        "get_interface_config" => ordered(app, "interface list ifconfig").await,
        "get_interface_statistics" => interface_statistics(app).await,
        "get_socket_statistics" => socket_statistics(app).await,
        "get_vip_status" => vip_status(app, request).await,
        "carp_status" => carp_status(app, request).await,
        "get_pfsync_nodes" => {
            let data = php::configd_json(app, "filter list pfsync json").await;
            let nodes = data.and_then(|data| data.get("nodes").cloned()).filter(|nodes| !php::php_empty(Some(nodes)));
            php::ok(php::search_recordset(records(nodes), request, None, &|_| true))
        }
        _ => return None,
    };
    Some(response)
}

/// `getInterfaceNames`: device → description (or upper-case key), natcasesorted.
fn names(app: &App) -> Vec<(String, String)> {
    let Ok(document) = crate::load_config(app) else {
        return Vec::new();
    };
    let mut map = php::device_names(&document);
    php::natcasesort(&mut map);
    map
}

fn interface_names(app: &App) -> J {
    php::php_array(names(app).into_iter().map(|(key, value)| (key, J::Str(value))).collect())
}

async fn ordered(app: &App, event: &str) -> Response {
    match php::configd_ordered(app, event).await {
        Some(value) => php::ok_j(value),
        None => php::php_return(None),
    }
}

/// The rows of a decoded list (PHP arrays of arrays), as search input.
fn records(value: Option<Value>) -> Vec<Map<String, Value>> {
    match value {
        Some(Value::Array(items)) => items.into_iter().filter_map(|item| item.as_object().cloned()).collect(),
        Some(Value::Object(map)) => map.into_iter().filter_map(|(_, item)| item.as_object().cloned()).collect(),
        _ => Vec::new(),
    }
}

fn with_names(value: Option<Value>, names: &[(String, String)], field: &str) -> Option<Value> {
    let mut value = value?;
    if let Value::Array(items) = &mut value {
        for item in items.iter_mut() {
            if let Some(map) = item.as_object_mut() {
                let device = map.get(field).map(php::scalar).unwrap_or_default();
                let name = php::lookup(names, &device).unwrap_or("").to_string();
                map.insert("intf_description".into(), Value::String(name));
            }
        }
    }
    Some(value)
}

async fn get_arp(app: &App, request: &Request<'_>) -> Option<Value> {
    let resolve = php::param_str(request, "resolve").as_deref() == Some("yes");
    let event = if resolve { "interface list arp -r json" } else { "interface list arp json" };
    let data = php::configd_json(app, event).await;
    with_names(data, &names(app), "intf")
}

async fn get_ndp(app: &App) -> Option<Value> {
    let data = php::configd_json(app, "interface list ndp json").await;
    with_names(data, &names(app), "intf")
}

async fn get_routes(app: &App, request: &Request<'_>) -> Option<Value> {
    let resolve = php::param(request, "resolve");
    let event = if php::php_empty(resolve.as_ref()) { "interface routes list -n json" } else { "interface routes list json" };
    let mut data = php::configd_json(app, event).await?;
    if let Value::Array(items) = &mut data {
        let names = names(app);
        for item in items.iter_mut() {
            if let Some(map) = item.as_object_mut() {
                let netif = map.get("netif").map(php::scalar).unwrap_or_default();
                map.insert("intf_description".into(), Value::String(php::lookup(&names, &netif).unwrap_or("").to_string()));
                let id = format!(
                    "{},{}",
                    map.get("destination").map(php::scalar).unwrap_or_default(),
                    map.get("gateway").map(php::scalar).unwrap_or_default()
                );
                map.insert("id".into(), Value::String(id));
            }
        }
    }
    Some(data)
}

async fn del_route(app: &App, request: &Request<'_>) -> Response {
    let destination = request.body.and_then(|body| body.get("destination")).map(php::scalar);
    let gateway = request.body.and_then(|body| body.get("gateway")).map(php::scalar);
    match (request.is_get, destination, gateway) {
        (false, Some(destination), Some(gateway)) => {
            let event = php::configdp("interface route del", &[&strip_tags(&destination), &strip_tags(&gateway)]);
            let reply = php::configd_run(app, &event).await;
            php::ok(json!({"message": reply.trim()}))
        }
        _ => php::ok(json!({"message": "error"})),
    }
}

fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for ch in text.chars() {
        match ch {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out
}

/// `getInterfaceStatisticsAction`: keyed "[descr] (dev) / address".
async fn interface_statistics(app: &App) -> Response {
    let data = php::configd_ordered(app, "interface show interfaces").await;
    let names = names(app);
    let mut stats: Vec<(String, J)> = Vec::new();
    let list = data.as_ref().and_then(|data| data.get("statistics")).and_then(|stats| stats.get("interface"));
    if let Some(list) = list {
        for node in list.items() {
            let name = node.get("name").map(J::text).unwrap_or_default();
            let address = node.get("address").map(J::text).unwrap_or_default();
            let key = match php::lookup(&names, &name).filter(|descr| !descr.is_empty()) {
                Some(descr) => format!("[{descr}] ({name}) / {address}"),
                None => format!("[{name}] / {address}"),
            };
            match stats.iter_mut().find(|(existing, _)| existing == &key) {
                Some(slot) => slot.1 = node.clone(),
                None => stats.push((key, node.clone())),
            }
        }
    }
    php::ok_j(J::obj(vec![("statistics", php::php_array(stats))]))
}

/// `array_merge_recursive` for two decoded objects.
fn merge_recursive(left: &J, right: &J) -> J {
    match (left, right) {
        (J::Obj(a), J::Obj(b)) => {
            let mut out = a.clone();
            for (key, value) in b {
                match out.iter_mut().find(|(name, _)| name == key) {
                    Some(slot) => {
                        slot.1 = match (&slot.1, value) {
                            (J::Obj(_), J::Obj(_)) => merge_recursive(&slot.1, value),
                            (J::Arr(x), J::Arr(y)) => J::Arr(x.iter().chain(y).cloned().collect()),
                            (J::Arr(x), other) => J::Arr(x.iter().cloned().chain(std::iter::once(other.clone())).collect()),
                            (existing, J::Arr(y)) => J::Arr(std::iter::once(existing.clone()).chain(y.iter().cloned()).collect()),
                            (existing, other) => J::Arr(vec![existing.clone(), other.clone()]),
                        };
                    }
                    None => out.push((key.clone(), value.clone())),
                }
            }
            J::Obj(out)
        }
        _ => right.clone(),
    }
}

/// `getSocketStatisticsAction`: netstat sockets merged with sockstat.
async fn socket_statistics(app: &App) -> Response {
    let mut inet: Vec<(String, J)> = Vec::new();
    let mut unix: Vec<(String, J)> = Vec::new();
    let data = php::configd_ordered(app, "interface show sockets").await;
    let sockets = data.as_ref().and_then(|data| data.get("statistics")).and_then(|stats| stats.get("socket")).cloned();
    if let Some(sockets) = sockets.filter(|value| !value.is_empty_php()) {
        let sockstat = php::configd_ordered(app, "interface dump sockstat").await;
        let mut apps: Vec<(String, J)> = Vec::new();
        for record in sockstat.as_ref().map(J::items).unwrap_or(&[]) {
            let key = format!(
                "{}/{}{}",
                record.get("proto").map(J::text).unwrap_or_default(),
                record.get("local").map(J::text).unwrap_or_default(),
                record.get("remote").map(J::text).unwrap_or_default()
            );
            apps.push((key, record.clone()));
        }
        let find = |key: &str| apps.iter().rev().find(|(name, _)| name == key).map(|(_, value)| value.clone());
        for node in sockets.items() {
            let mut node = node.clone();
            let text = |node: &J, a: &str, b: &str| node.get(a).and_then(|inner| inner.get(b)).map(J::text).unwrap_or_default();
            if node.get("protocol").is_some_and(|value| !value.is_empty_php()) {
                let protocol = node.get("protocol").map(J::text).unwrap_or_default();
                let (la, lp, ra, rp) = (text(&node, "local", "address"), text(&node, "local", "port"), text(&node, "remote", "address"), text(&node, "remote", "port"));
                if let Some(extra) = find(&format!("{protocol}/{la}:{lp}{ra}:{rp}")) {
                    node = merge_recursive(&node, &extra);
                }
                let key = format!("{protocol}/[{la}:{lp}-{ra}:{rp}]");
                upsert(&mut inet, key, node);
            } else {
                let kind = node.get("type").map(J::text).unwrap_or_default();
                let path = node.get("path").map(J::text).unwrap_or_default();
                if !kind.is_empty() && !path.is_empty() {
                    if let Some(extra) = find(&format!("{kind}/{path}")) {
                        node = merge_recursive(&node, &extra);
                    }
                }
                let address = node.get("address").map(J::text).unwrap_or_default();
                let key = if path.is_empty() { address } else { format!("{address} - {path}") };
                upsert(&mut unix, key, node);
            }
        }
    }
    php::ok_j(J::obj(vec![(
        "statistics",
        J::obj(vec![("Active Internet connections", php::php_array(inet)), ("Active UNIX domain sockets", php::php_array(unix))]),
    )]))
}

fn upsert(list: &mut Vec<(String, J)>, key: String, value: J) {
    match list.iter_mut().find(|(name, _)| name == &key) {
        Some(slot) => slot.1 = value,
        None => list.push((key, value)),
    }
}

fn same_address(left: &str, right: &str) -> bool {
    match (left.parse::<std::net::IpAddr>(), right.parse::<std::net::IpAddr>()) {
        (Ok(a), Ok(b)) => a == b,
        _ => left == right,
    }
}

/// `getVipStatusAction`.
async fn vip_status(app: &App, request: &Request<'_>) -> Response {
    let document = crate::load_config(app).unwrap_or_else(|_| opn_model::Document::parse("<opnsense/>").expect("empty doc"));
    let vips: Vec<opn_model::Element> = match mvc::load("OPNsense/Interfaces/Vip.xml") {
        Ok(_) => options::section(&document, "virtualip", "vip"),
        Err(_) => Vec::new(),
    };
    let addresses: Vec<(String, String)> = vips
        .iter()
        .filter(|vip| !php::text(vip, "vhid").is_empty())
        .map(|vip| (php::text(vip, "subnet"), php::text(vip, "mode")))
        .collect();
    let mut vhids: Vec<String> = Vec::new();
    let mut records: Vec<Map<String, Value>> = Vec::new();
    let names = names(app);
    if let Some(ifconfig) = php::configd_ordered(app, "interface list ifconfig").await {
        for (device, data) in ifconfig.entries() {
            let Some(carp) = data.get("carp").filter(|carp| !carp.is_empty_php()) else {
                continue;
            };
            let mut by_vhid: Vec<(String, J)> = Vec::new();
            for entry in carp.items() {
                let vhid = entry.get("vhid").map(J::text).unwrap_or_default();
                vhids.push(vhid.clone());
                by_vhid.push((vhid, entry.clone()));
            }
            for proto in ["ipv4", "ipv6"] {
                for subnet in data.get(proto).map(J::items).unwrap_or(&[]) {
                    let vhid = subnet.get("vhid").map(J::text).unwrap_or_default();
                    if vhid.is_empty() || vhid == "0" {
                        continue;
                    }
                    let carp_entry = by_vhid.iter().rev().find(|(id, _)| id == &vhid).map(|(_, entry)| entry.clone()).unwrap_or(J::Null);
                    let ipaddr = subnet.get("ipaddr").map(J::text).unwrap_or_default();
                    let mode = addresses.iter().find(|(addr, _)| same_address(addr, &ipaddr)).map(|(_, mode)| mode.clone()).filter(|mode| !mode.is_empty()).unwrap_or_else(|| "ipalias".into());
                    let mut record = Map::new();
                    record.insert("interface".into(), php::lookup(&names, device).filter(|name| !name.is_empty()).map(|name| Value::String(name.to_string())).unwrap_or(Value::Null));
                    record.insert("vhid".into(), subnet.get("vhid").map(J::value).unwrap_or(Value::Null));
                    record.insert("advbase".into(), carp_entry.get("advbase").map(J::value).unwrap_or(Value::Null));
                    record.insert("advskew".into(), carp_entry.get("advskew").map(J::value).unwrap_or(Value::Null));
                    record.insert("subnet".into(), Value::String(ipaddr));
                    record.insert("status".into(), carp_entry.get("status").map(J::value).unwrap_or(Value::Null));
                    record.insert("mode".into(), Value::String(mode));
                    records.push(record);
                }
            }
        }
    }
    for vip in &vips {
        let vhid = php::text(vip, "vhid");
        if vhid.is_empty() || vhids.contains(&vhid) {
            continue;
        }
        let interface = php::text(vip, "interface");
        let shown = php::interfaces(&document)
            .into_iter()
            .find(|(key, _)| key == &interface)
            .map(|(_, element)| php::text(&element, "descr"))
            .filter(|descr| !descr.is_empty())
            .unwrap_or_else(|| interface.to_uppercase());
        let mut record = Map::new();
        record.insert("vhid".into(), Value::String(vhid));
        record.insert("advbase".into(), Value::String(php::text(vip, "advbase")));
        record.insert("advskew".into(), Value::String(php::text(vip, "advskew")));
        record.insert("subnet".into(), Value::String(php::text(vip, "subnet")));
        record.insert("mode".into(), Value::String(php::text(vip, "mode")));
        record.insert("interface".into(), Value::String(shown));
        record.insert("status".into(), Value::String("DISABLED".into()));
        records.push(record);
    }
    for record in records.iter_mut() {
        let status = record.get("status").map(php::scalar).unwrap_or_default();
        let text = match status.as_str() {
            "MASTER" | "BACKUP" | "INIT" => status.clone(),
            _ => "DISABLED".into(),
        };
        record.insert("status_txt".into(), Value::String(text));
        let get = |key: &str| record.get(key).map(php::scalar).unwrap_or_default();
        let vhid_txt = if get("mode") == "carp" {
            format!("{} (freq. {}/{})", get("vhid"), get("advbase"), get("advskew"))
        } else {
            get("vhid")
        };
        record.insert("vhid_txt".into(), Value::String(vhid_txt));
    }
    let modes: Vec<String> = match php::param(request, "mode") {
        Some(Value::Array(items)) => items.iter().map(php::scalar).collect(),
        _ => Vec::new(),
    };
    let filter = |record: &Map<String, Value>| modes.is_empty() || modes.contains(&record.get("mode").map(php::scalar).unwrap_or_default());
    let mut result = php::search_recordset(records, request, None, &filter);
    let carp = php::configd_json(app, "interface show carp").await.unwrap_or_else(|| json!([]));
    result["carp"] = carp;
    php::ok(result)
}

async fn carp_status(app: &App, request: &Request<'_>) -> Response {
    if !request.is_get {
        let status = request.arg(0).unwrap_or("");
        let event = php::configdp("interface carp_set_status", &[status]);
        let response = php::configd_json(app, &event).await;
        if !php::php_empty(response.as_ref()) {
            return php::php_return(response);
        }
    }
    php::ok(json!({"message": "error"}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_recursive_like_php() {
        let left = php::decode_ordered(r#"{"a": 1, "b": {"c": 2}}"#).unwrap();
        let right = php::decode_ordered(r#"{"a": 3, "b": {"d": 4}, "e": 5}"#).unwrap();
        let merged = serde_json::to_string(&merge_recursive(&left, &right)).unwrap();
        assert_eq!(merged, r#"{"a":[1,3],"b":{"c":2,"d":4},"e":5}"#);
        assert_eq!(strip_tags("<b>10.0.0.0/8</b>"), "10.0.0.0/8");
        assert!(same_address("2001:db8::1", "2001:0db8:0:0::1"));
    }
}
