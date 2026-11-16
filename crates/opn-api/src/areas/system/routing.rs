//! System: Gateways and Routes. `Routing\Api\SettingsController`,
//! `Routing\Api\GroupSettingsController`, `Routes\Api\RoutesController`,
//! `Routes\Api\GatewayController` and the routing table of
//! `Diagnostics\Api\InterfaceController`.

use std::net::IpAddr;

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::model::{self, Op};
use super::{configd_json, configd_text, configdp, param_text, php_empty, reply, search_recordset, value_text};
use crate::areas::Request;
use crate::App;

const GATEWAYS: &str = "OPNsense/Routing/Gateways.xml";
const GROUPS: &str = "OPNsense/Routing/GatewayGroups.xml";
const ROUTES: &str = "OPNsense/Routes/Route.xml";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    let uuid = request.arg(0).unwrap_or("");
    let empty = json!({});
    let body = request.body.unwrap_or(&empty);
    let post = !request.is_get;
    let value = match (request.module, request.controller, request.action) {
        ("routing", "settings", "search_gateway") => {
            let ifconfig = configd_json(app, "interface list ifconfig").await.unwrap_or_else(php_empty);
            let status = configd_json(app, "interface gateways status").await.unwrap_or_else(php_empty);
            let Ok(document) = crate::load_config(app) else { return Some(reply(json!({"rows": [], "total": 0}))) };
            let rows = gateway_rows(&document, &status, &ifconfig, &router_file);
            search_recordset(request, rows, None, None)
        }
        ("routing", "settings", "get_gateway") => get_gateway(app, request.arg(0)),
        ("routing", "settings", "set_gateway") if post => {
            let uuid = if is_uuid(uuid) { uuid.to_string() } else { new_uuid() };
            model::mutate(app, GATEWAYS, "gateway_item", "gateway_item", Op::Set(&uuid, body))
        }
        ("routing", "settings", "add_gateway") if post => model::mutate(app, GATEWAYS, "gateway_item", "gateway_item", Op::Add(body)),
        ("routing", "settings", "del_gateway") => {
            if !post || uuid.is_empty() {
                json!({"result": "failed"})
            } else {
                match gateway_in_use(app, uuid) {
                    Some(Err(message)) => super::user_exception(&message, ""),
                    Some(Ok(())) => model::mutate(app, GATEWAYS, "gateway_item", "", Op::Del(uuid)),
                    None => json!({"result": "failed"}),
                }
            }
        }
        ("routing", "settings", "toggle_gateway") => {
            if !post {
                json!({"result": "failed"})
            } else {
                // The model stores `disabled`; "enabled" 1 means disabled 0.
                let inverted = request.arg(1).map(|value| match value {
                    "0" => "1",
                    "1" => "0",
                    other => other,
                });
                let mut result = model::mutate(app, GATEWAYS, "gateway_item", "", Op::Toggle(uuid, inverted, "disabled"));
                if let Some(text) = result["result"].as_str() {
                    let flipped = match text { "Enabled" => "Disabled", "Disabled" => "Enabled", other => other }.to_string();
                    result["result"] = json!(flipped);
                }
                result
            }
        }
        ("routing", "settings" | "group_settings", "reconfigure") => {
            if post {
                configd_text(app, "interface routes configure").await;
                json!({"status": "ok"})
            } else {
                json!({"status": "failed"})
            }
        }
        ("routing", "group_settings", "search") => {
            let status = configd_json(app, "interface gateways status").await.unwrap_or_else(php_empty);
            let tiers = crate::load_config(app).map(|document| group_tiers(&document)).unwrap_or_default();
            let mut result = model::search(app, request, GROUPS, "gateway_group", None, None, None);
            if let Some(rows) = result["rows"].as_array_mut() {
                for row in rows {
                    let name = row["name"].as_str().unwrap_or("").to_string();
                    row["gateways"] = group_gateways(tiers.iter().find(|(group, _)| *group == name).map(|(_, tiers)| tiers.as_slice()).unwrap_or(&[]), &status);
                }
            }
            result
        }
        ("routing", "group_settings", "get") => super::item_get(app, GROUPS, "gateway_group", "gateway_group", request.arg(0)).await,
        ("routing", "group_settings", "set") if post => model::mutate(app, GROUPS, "gateway_group", "gateway_group", Op::Set(uuid, body)),
        ("routing", "group_settings", "add") if post => model::mutate(app, GROUPS, "gateway_group", "gateway_group", Op::Add(body)),
        ("routing", "group_settings", "del") => {
            if !post {
                json!({"result": "failed"})
            } else {
                match group_in_use(app, uuid) {
                    Some(message) => super::user_exception(&message, ""),
                    None => model::mutate(app, GROUPS, "gateway_group", "", Op::Del(uuid)),
                }
            }
        }
        ("routes", "routes", "searchroute") => model::search(app, request, ROUTES, "route", Some("description"), None, None),
        ("routes", "routes", "getroute") => model::get_item(app, ROUTES, "route", "route", request.arg(0)),
        ("routes", "routes", "setroute") if post => {
            let previous = model::get_item(app, ROUTES, "route", "route", Some(uuid));
            let old = previous["route"]["network"].as_str().unwrap_or("").to_string();
            let new = body.get("route").and_then(|route| route.get("network")).map(value_text).unwrap_or_default();
            let todo = std::path::PathBuf::from(format!("/tmp/delete_route_{uuid}.todo"));
            if !old.is_empty() && new != old && !todo.exists() && is_uuid(uuid) {
                let _ = std::fs::write(&todo, &old);
            }
            model::mutate(app, ROUTES, "route", "route", Op::Set(uuid, body))
        }
        ("routes", "routes", "addroute") if post => model::mutate(app, ROUTES, "route", "route", Op::Add(body)),
        ("routes", "routes", "delroute") => {
            let previous = model::get_item(app, ROUTES, "route", "route", Some(uuid));
            let network = previous["route"]["network"].as_str().unwrap_or("").to_string();
            let response = if post { model::mutate(app, ROUTES, "route", "", Op::Del(uuid)) } else { json!({"result": "failed"}) };
            if response["result"] == "deleted" && is_uuid(uuid) {
                let _ = std::fs::write(format!("/tmp/delete_route_{uuid}.todo"), network);
            }
            response
        }
        ("routes", "routes", "toggleroute") => {
            if post {
                // toggleBase("route", $uuid, $enabled) on Route.xml's `enabled`.
                model::mutate(app, ROUTES, "route", "", Op::Toggle(uuid, request.arg(1), "enabled"))
            } else {
                json!({"result": "failed"})
            }
        }
        ("routes", "routes", "reconfigure") => {
            if post {
                let result = configd_text(app, "interface routes configure").await.trim().to_string();
                json!({"status": if result == "OK" { "ok".to_string() } else { format!("error reloading routes ({result})") }})
            } else {
                json!({"status": "failed"})
            }
        }
        ("routes", "gateway", "status") => {
            let status = configd_json(app, "interface gateways status").await;
            match status.as_ref().and_then(Value::as_object).filter(|map| !map.is_empty()) {
                Some(map) => json!({"items": map.values().cloned().collect::<Vec<_>>(), "status": "ok"}),
                None => json!({"items": [], "status": "failed"}),
            }
        }
        ("diagnostics", "interface", "get_routes") => {
            let resolve = param_text(request, "resolve").unwrap_or_default();
            let event = if resolve.is_empty() || resolve == "0" { "interface routes list -n json" } else { "interface routes list json" };
            let table = configd_json(app, event).await;
            let names = crate::load_config(app).map(|document| interface_names(&document)).unwrap_or_default();
            routes_table(table, &names)
        }
        ("diagnostics", "interface", "del_route") => {
            let destination = request.body.and_then(|body| body.get("destination")).map(value_text);
            let gateway = request.body.and_then(|body| body.get("gateway")).map(value_text);
            match (post, destination, gateway) {
                (true, Some(destination), Some(gateway)) => {
                    let message = configd_text(app, &configdp("interface route del", &[&strip_tags(&destination), &strip_tags(&gateway)])).await;
                    json!({"message": message.trim()})
                }
                _ => json!({"message": "error"}),
            }
        }
        _ => return None,
    };
    Some(reply(value))
}

fn strip_tags(value: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for ch in value.chars() {
        match ch {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out
}

fn is_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5 && [8, 4, 4, 4, 12].iter().zip(&parts).all(|(size, part)| part.len() == *size && part.chars().all(|c| c.is_ascii_hexdigit()))
}

fn new_uuid() -> String {
    crate::load_feature(GATEWAYS).ok().and_then(|model| model.new_item("gateway_item").ok()).map(|(uuid, _)| uuid).unwrap_or_default()
}

/// `getInterfaceNames()`: device -> description.
pub(super) fn interface_names(document: &Document) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(interfaces) = document.root.child("interfaces") {
        for interface in interfaces.element_children() {
            let device = text(interface, "if");
            let descr = interface.child("descr").map(|node| node.text()).filter(|text| !text.is_empty()).unwrap_or_else(|| interface.name.to_uppercase());
            if !device.is_empty() {
                out.push((device, descr));
            }
        }
    }
    out
}

fn routes_table(table: Option<Value>, names: &[(String, String)]) -> Value {
    let Some(Value::Array(mut rows)) = table else {
        return table.unwrap_or(Value::Null);
    };
    for row in &mut rows {
        let netif = row.get("netif").map(value_text).unwrap_or_default();
        let descr = names.iter().find(|(device, _)| *device == netif).map(|(_, descr)| descr.clone()).unwrap_or_default();
        let id = format!("{},{}", row.get("destination").map(value_text).unwrap_or_default(), row.get("gateway").map(value_text).unwrap_or_default());
        if let Some(map) = row.as_object_mut() {
            map.insert("intf_description".into(), json!(descr));
            map.insert("id".into(), json!(id));
        }
    }
    Value::Array(rows)
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(|node| node.text()).unwrap_or_default()
}

fn is_ip(value: &str) -> bool {
    value.parse::<IpAddr>().is_ok()
}

/// `Util::getRealInterface($interface, $family)`.
fn real_interface(document: &Document, interface: &str, family: &str) -> Option<String> {
    let node = document.root.child("interfaces")?.child(interface)?;
    let device = text(node, "if");
    if family == "inet6" && matches!(text(node, "ipaddrv6").as_str(), "6rd" | "6to4") {
        return Some(format!("{interface}_stf"));
    }
    Some(device)
}

/// `Autoconf::getRouter($if, $ipproto)`: `/tmp/<if>[:slaac]_router[v6]`.
pub(super) fn router_file(device: &str, family: &str) -> Option<String> {
    let suffix = if family == "inet6" { "v6" } else { "" };
    for slaac in ["", ":slaac"] {
        let path = format!("/tmp/{device}{slaac}_router{suffix}");
        if let Ok(text) = std::fs::read_to_string(&path) {
            return Some(text.trim().to_string());
        }
    }
    None
}

const DPINGER: [(&str, &str); 8] = [
    ("data_length", "1"), ("interval", "1"), ("latencyhigh", "500"), ("latencylow", "200"),
    ("loss_interval", "4"), ("losshigh", "20"), ("losslow", "10"), ("time_period", "60"),
];

/// `Gateways::getGateways()` then `gatewaysIndexedByName(true, false, true)`.
pub(super) fn gateways(document: &Document, router: &dyn Fn(&str, &str) -> Option<String>) -> Vec<Map<String, Value>> {
    let mut keyed: Vec<(String, Map<String, Value>)> = Vec::new();
    let mut seq = 1u64;
    let mut key = |prio: i64, default: bool| {
        let prio = prio.min(255);
        let value = format!("{:01}{:04}{:010}", u8::from(default), 256 - prio, seq);
        seq += 1;
        value
    };
    let loopback = |name: &str, family: &str, address: &str| {
        let mut map = Map::new();
        for (field, value) in [("name", json!(name)), ("if", json!("lo0")), ("interface", json!("loopback")), ("ipprotocol", json!(family)), ("gateway", json!(address)), ("priority", json!(255)), ("is_loopback", json!(true))] {
            map.insert(field.into(), value);
        }
        map
    };
    keyed.push((key(255, false), loopback("Null4", "inet", "127.0.0.1")));
    keyed.push((key(255, false), loopback("Null6", "inet6", "::1")));
    let mut reserved: Vec<String> = Vec::new();
    let mut dynamic: Vec<(String, Vec<Map<String, Value>>)> = Vec::new();
    let configured = configured_gateways(document);
    for (index, mut gateway) in configured.into_iter().enumerate() {
        let name = gateway.get("name").map(value_text).unwrap_or_default();
        reserved.push(name);
        let interface = gateway.get("interface").map(value_text).unwrap_or_default();
        let family = gateway.get("ipprotocol").map(value_text).unwrap_or_default();
        gateway.insert("if".into(), real_interface(document, &interface, &family).map(Value::String).unwrap_or(Value::Null));
        gateway.insert("attribute".into(), json!(index));
        let address = gateway.get("gateway").map(value_text).unwrap_or_default();
        if is_ip(&address) {
            if truthy(&gateway, "monitor_disable") || truthy(&gateway, "monitor") {
            } else {
                gateway.insert("monitor".into(), json!(address));
            }
            let prio = gateway.get("priority").map(value_text).and_then(|text| text.parse().ok()).unwrap_or(255);
            let default = truthy(&gateway, "defaultgw");
            keyed.push((key(prio, default), gateway));
        } else {
            gateway.insert("dynamic".into(), json!(true));
            match dynamic.iter_mut().find(|(name, _)| *name == interface) {
                Some(found) => found.1.push(gateway),
                None => dynamic.push((interface, vec![gateway])),
            }
        }
    }
    if let Some(interfaces) = document.root.child("interfaces") {
        for interface in interfaces.element_children() {
            if text(interface, "virtual") == "1" || text(interface, "enable").is_empty() || text(interface, "enable") == "0" {
                continue;
            }
            let ifname = interface.name.clone();
            for family in ["inet", "inet6"] {
                let descr = interface.child("descr").map(|node| node.text()).filter(|text| !text.is_empty()).unwrap_or_else(|| ifname.clone());
                let device = real_interface(document, &ifname, family).unwrap_or_default();
                let ctype = convert_type(family, interface).unwrap_or_else(|| "GW".into());
                let gwname = format!("{descr}_{ctype}").to_uppercase();
                let mut conf = Map::new();
                for (field, value) in [
                    ("interface", json!(ifname)), ("weight", json!("1")), ("ipprotocol", json!(family)), ("name", json!(gwname)),
                    ("descr", json!(format!("Interface {gwname} Gateway"))), ("monitor_disable", json!("1")), ("monitor_noroute", json!("0")),
                    ("gateway_interface", json!(false)), ("if", json!(device)), ("dynamic", json!(true)), ("virtual", json!(true)),
                ] {
                    conf.insert(field.into(), value);
                }
                let tunnel = device.contains("gre") || device.contains("gif") || device.contains("ovpn");
                conf.insert("priority".into(), json!(if tunnel { 255 } else { 254 }));
                if let Some((_, list)) = dynamic.iter_mut().find(|(name, _)| *name == ifname) {
                    if let Some(index) = list.iter().position(|gw| gw.get("ipprotocol").map(value_text).as_deref() == Some(family)) {
                        conf = list.remove(index);
                    }
                }
                let prio = conf.get("priority").map(value_text).and_then(|text| text.parse().ok()).unwrap_or(255);
                let default = truthy(&conf, "defaultgw");
                let name = conf.get("name").map(value_text).unwrap_or_default();
                if truthy(&conf, "virtual") && reserved.contains(&name) {
                } else if let Some(address) = router(&device, family) {
                    conf.insert("gateway".into(), json!(address));
                    if !truthy(&conf, "monitor_disable") && !truthy(&conf, "monitor") {
                        conf.insert("monitor".into(), json!(address));
                    }
                    keyed.push((key(prio, default), conf));
                } else if !text(interface, "gateway_interface").is_empty() && text(interface, "gateway_interface") != "0" || device.starts_with("ovpnc") {
                    conf.shift_remove("gateway");
                    conf.insert("gateway_interface".into(), json!(true));
                    keyed.push((key(prio, default), conf));
                } else if family == "inet6" && matches!(text(interface, "ipaddrv6").as_str(), "6rd" | "6to4" | "dhcp6" | "slaac") {
                    conf.shift_remove("gateway");
                    keyed.push((key(prio, default), conf));
                } else if !truthy(&conf, "virtual") {
                    match dynamic.iter_mut().find(|(name, _)| *name == ifname) {
                        Some(found) => found.1.push(conf),
                        None => dynamic.push((ifname.clone(), vec![conf])),
                    }
                }
            }
        }
    }
    keyed.sort_by(|a, b| b.0.cmp(&a.0));
    let mut list: Vec<Map<String, Value>> = keyed.into_iter().map(|(_, gateway)| gateway).collect();
    for (_, gateways) in dynamic {
        for mut gateway in gateways {
            gateway.insert("defunct".into(), json!(true));
            gateway.shift_remove("gateway");
            list.push(gateway);
        }
    }
    // gatewaysIndexedByName(true, false, true): skip loopback, keep disabled and inactive; last one wins per name.
    let mut indexed: Vec<Map<String, Value>> = Vec::new();
    for gateway in list {
        if truthy(&gateway, "is_loopback") {
            continue;
        }
        let name = gateway.get("name").map(value_text).unwrap_or_default();
        match indexed.iter_mut().find(|existing| existing.get("name").map(value_text).as_deref() == Some(name.as_str())) {
            Some(slot) => *slot = gateway,
            None => indexed.push(gateway),
        }
    }
    indexed
}

fn truthy(map: &Map<String, Value>, key: &str) -> bool {
    match map.get(key) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(other) => {
            let text = value_text(other);
            !text.is_empty() && text != "0"
        }
    }
}

/// `convertType()`: VPN/TUNNEL for those devices, else a non-address ipaddr (dhcp, pppoe, ...).
fn convert_type(family: &str, interface: &Element) -> Option<String> {
    let device = text(interface, "if");
    if !device.is_empty() {
        let tunnel = device.starts_with("gif") || device.starts_with("gre");
        if device.starts_with("ovpnc") {
            return Some(if family == "inet" { "VPNv4" } else { "VPNv6" }.into());
        }
        if tunnel {
            return Some(if family == "inet" { "TUNNELv4" } else { "TUNNELv6" }.into());
        }
    }
    let field = if family == "inet" { "ipaddr" } else { "ipaddrv6" };
    let value = text(interface, field);
    (!value.is_empty() && !is_ip(&value)).then_some(value)
}

/// `gatewayIterator()`: model items (with `current_*`), else the legacy list.
fn configured_gateways(document: &Document) -> Vec<Map<String, Value>> {
    let Some(container) = document.root.child("OPNsense").and_then(|node| node.child("Gateways")).or_else(|| document.root.child("gateways")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in container.children_named("gateway_item") {
        let mut record = Map::new();
        for child in item.element_children() {
            record.insert(child.name.clone(), json!(child.text()));
        }
        for (field, default) in DPINGER {
            let value = record.get(field).map(value_text).unwrap_or_default();
            if !record.contains_key(field) {
                record.insert(field.into(), json!(""));
            }
            record.insert(format!("current_{field}"), json!(if value.is_empty() { default.to_string() } else { value }));
        }
        let uuid = item.attr("uuid").unwrap_or("").to_string();
        if uuid.is_empty() {
            for (field, default) in [("priority", "255"), ("ipprotocol", "inet"), ("monitor_disable", "0"), ("monitor_noroute", "0")] {
                if record.get(field).map(value_text).unwrap_or_default().is_empty() {
                    record.insert(field.into(), json!(default));
                }
            }
        }
        record.insert("uuid".into(), json!(uuid));
        out.push(record);
    }
    out
}

/// `searchGatewayAction` rows from config, `interface gateways status` and `interface list ifconfig`.
pub(super) fn gateway_rows(document: &Document, status: &Value, ifconfig: &Value, router: &dyn Fn(&str, &str) -> Option<String>) -> Vec<Value> {
    let gateways = gateways(document, router);
    let switch_default = document.root.child("system").map(|system| text(system, "gw_switch_default")).unwrap_or_default();
    let down: Vec<String> = if switch_default.is_empty() || switch_default == "0" {
        Vec::new()
    } else {
        status.as_object().map(|map| map.values().filter(|gw| gw.get("status").map(value_text).unwrap_or_default().contains("down")).map(|gw| gw.get("name").map(value_text).unwrap_or_default()).collect()).unwrap_or_default()
    };
    let all = self::gateways(document, router);
    let default_for = |family: &str| -> Option<String> {
        all.iter()
            .filter(|gw| gw.get("ipprotocol").map(value_text).as_deref() == Some(family))
            .find(|gw| {
                let name = gw.get("name").map(value_text).unwrap_or_default();
                !down.contains(&name) && !truthy(gw, "disabled") && !truthy(gw, "defunct") && !truthy(gw, "is_loopback") && !truthy(gw, "force_down")
            })
            .and_then(|gw| gw.get("name").map(value_text))
    };
    let defaults = [default_for("inet"), default_for("inet6")];
    let mut rows = Vec::new();
    for mut gateway in gateways {
        let name = gateway.get("name").map(value_text).unwrap_or_default();
        if gateway.get("uuid").map(value_text).unwrap_or_default().is_empty() {
            gateway.insert("uuid".into(), json!(name));
        }
        gateway.insert("defaultgw".into(), json!(defaults.iter().any(|default| default.as_deref() == Some(name.as_str()))));
        let interface = gateway.get("interface").map(value_text).unwrap_or_default();
        let descr = document.root.child("interfaces").and_then(|ifs| ifs.child(&interface)).map(|node| text(node, "descr")).filter(|text| !text.is_empty()).unwrap_or_else(|| interface.to_uppercase());
        gateway.insert("interface_descr".into(), json!(descr));
        let mine = status.get(&name).cloned().unwrap_or(Value::Null);
        gateway.insert("status".into(), mine.get("status_translated").cloned().unwrap_or_else(|| json!("Pending")));
        for key in ["delay", "stddev", "loss"] {
            gateway.insert(key.into(), mine.get(key).cloned().unwrap_or_else(|| json!("~")));
        }
        let state = mine.get("status").map(value_text).unwrap_or_default();
        let label = if mine.is_object() {
            if state.contains("down") {
                "fa fa-plug text-danger"
            } else if state.contains("loss") || state.contains("delay") {
                "fa fa-plug text-warning"
            } else if state.contains("none") {
                "fa fa-plug text-success"
            } else {
                "fa fa-plug text-default"
            }
        } else if !truthy(&gateway, "disabled") && truthy(&gateway, "monitor_disable") {
            "fa fa-plug text-success"
        } else {
            "fa fa-plug text-default"
        };
        gateway.insert("label_class".into(), json!(label));
        misconfigured(document, ifconfig, &mut gateway);
        if !truthy(&gateway, "is_loopback") && gateway.get("if").map(value_text).unwrap_or_default().is_empty() {
            gateway.insert("status".into(), json!("No interface attached"));
            gateway.insert("label_class".into(), json!("fa fa-plug text-warning"));
        }
        rows.push(Value::Object(gateway));
    }
    rows
}

/// "Misconfigured Gateway IP": a static gateway outside every subnet on its device.
fn misconfigured(document: &Document, ifconfig: &Value, gateway: &mut Map<String, Value>) {
    if truthy(gateway, "fargw") {
        return;
    }
    let Some(address) = gateway.get("gateway").map(value_text).filter(|address| is_ip(address)) else {
        return;
    };
    let family = gateway.get("ipprotocol").map(value_text).unwrap_or_default();
    let interface = gateway.get("interface").map(value_text).unwrap_or_default();
    let field = if family == "inet" { "ipaddr" } else { "ipaddrv6" };
    let configured = document.root.child("interfaces").and_then(|ifs| ifs.child(&interface)).map(|node| text(node, field)).unwrap_or_default();
    let device = gateway.get("if").map(value_text).unwrap_or_default();
    let Some(info) = ifconfig.get(&device) else { return };
    if configured.is_empty() || !is_ip(&configured) {
        return;
    }
    let proto = if family == "inet" { "ipv4" } else { "ipv6" };
    let subnets: Vec<(String, u32)> = info
        .get(proto)
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|ip| {
                    let addr = ip.get("ipaddr").map(value_text).unwrap_or_default();
                    let bits = ip.get("subnetbits").map(value_text).and_then(|text| text.parse().ok()).unwrap_or(0);
                    (!addr.is_empty() && bits > 0).then_some((addr, bits))
                })
                .collect()
        })
        .unwrap_or_default();
    let inside = subnets.iter().any(|(net, bits)| in_cidr(&address, net, *bits));
    if subnets.is_empty() || !inside {
        gateway.insert("status".into(), json!("Misconfigured Gateway IP"));
        gateway.insert("label_class".into(), json!("fa fa-plug text-warning"));
    }
}

fn in_cidr(address: &str, network: &str, bits: u32) -> bool {
    match (address.parse::<IpAddr>(), network.parse::<IpAddr>()) {
        (Ok(IpAddr::V4(a)), Ok(IpAddr::V4(n))) => {
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits.min(32)) };
            (u32::from(a) & mask) == (u32::from(n) & mask)
        }
        (Ok(IpAddr::V6(a)), Ok(IpAddr::V6(n))) => {
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits.min(128)) };
            (u128::from(a) & mask) == (u128::from(n) & mask)
        }
        _ => false,
    }
}

/// `getGatewayAction`: a uuid, or a legacy/dynamic gateway by name as a new node.
fn get_gateway(app: &App, uuid: Option<&str>) -> Value {
    match uuid {
        Some(name) if !is_uuid(name) => {
            let Ok(document) = crate::load_config(app) else { return json!([]) };
            let found = gateways(&document, &router_file).into_iter().find(|gw| gw.get("name").map(value_text).as_deref() == Some(name));
            let fresh = model::get_item(app, GATEWAYS, "gateway_item", "gateway_item", None);
            let Some(mut gateway) = found else { return fresh };
            if truthy(&gateway, "dynamic") {
                gateway.insert("gateway".into(), Value::Null);
            }
            let mut node = fresh;
            if let Some(map) = node["gateway_item"].as_object_mut() {
                for (key, slot) in map.iter_mut() {
                    let Some(value) = gateway.get(key) else { continue };
                    let text = value_text(value);
                    match slot {
                        Value::Object(options) => {
                            for (option, item) in options.iter_mut() {
                                item["selected"] = json!(if text.split(',').any(|part| part == option) { 1 } else { 0 });
                            }
                        }
                        _ => *slot = json!(text),
                    }
                }
            }
            node
        }
        other => model::get_item(app, GATEWAYS, "gateway_item", "gateway_item", other),
    }
}

/// `delGatewayAction` reference checks; `None` when the uuid is unknown.
fn gateway_in_use(app: &App, uuid: &str) -> Option<Result<(), String>> {
    let document = crate::load_config(app).ok()?;
    let item = document.root.child("OPNsense").and_then(|node| node.child("Gateways"))?.children_named("gateway_item").find(|item| item.attr("uuid") == Some(uuid))?;
    let name = text(item, "name");
    if let Some(interfaces) = document.root.child("interfaces") {
        for interface in interfaces.element_children() {
            if text(interface, "gateway") == name {
                let descr = interface.child("descr").map(|node| node.text()).unwrap_or_else(|| interface.name.clone());
                return Some(Err(format!("Gateway {name} cannot be deleted because it is in use on Interface '{descr}'")));
            }
        }
    }
    let groups: Vec<String> = group_tiers(&document).into_iter().filter(|(_, tiers)| tiers.iter().any(|(_, gws)| gws.contains(&name))).map(|(group, _)| group).collect();
    if !groups.is_empty() {
        return Some(Err(format!("Gateway {name} cannot be deleted because it is in use on Gateway Group(s) '{}'", groups.join(", "))));
    }
    let routes: Vec<String> = document
        .root
        .child("OPNsense")
        .and_then(|node| node.child("routes"))
        .or_else(|| document.root.child("staticroutes"))
        .map(|routes| routes.element_children().filter(|route| text(route, "gateway") == name).map(|route| text(route, "network")).collect())
        .unwrap_or_default();
    if !routes.is_empty() {
        return Some(Err(format!("Gateway {name} cannot be deleted because it is in use on Static Route(s) '{}'", routes.join(", "))));
    }
    Some(Ok(()))
}

/// `GatewayGroups::getGroupsConfig()` tiers: group -> [(tier, [gateway names])].
/// group name -> [(tier, gateway names)].
type GroupTiers = Vec<(String, Vec<(String, Vec<String>)>)>;

fn group_tiers(document: &Document) -> GroupTiers {
    // GatewayGroups.xml is mounted at /gateways/gateway_group+.
    let Some(container) = document.root.child("gateways") else {
        return Vec::new();
    };
    container
        .children_named("gateway_group")
        .map(|group| {
            let name = text(group, "name");
            let mut tiers: Vec<(String, Vec<String>)> = Vec::new();
            for item in text(group, "item").split(',').filter(|item| !item.is_empty()) {
                let (gateway, tier) = item.rsplit_once('|').unwrap_or((item, "1"));
                match tiers.iter_mut().find(|(existing, _)| existing == tier) {
                    Some(found) => found.1.push(gateway.to_string()),
                    None => tiers.push((tier.to_string(), vec![gateway.to_string()])),
                }
            }
            tiers.sort_by(|a, b| crate::natural_cmp(&a.0, &b.0));
            (name, tiers)
        })
        .collect()
}

fn group_gateways(tiers: &[(String, Vec<String>)], status: &Value) -> Value {
    let mut out = Map::new();
    for (tier, names) in tiers {
        let list: Vec<Value> = names
            .iter()
            .filter(|name| !name.is_empty())
            .map(|name| match status.get(name) {
                Some(found) if found.is_object() => {
                    let state = found.get("status").map(value_text).unwrap_or_default();
                    let label = if state.contains("down") {
                        "danger"
                    } else if state.contains("loss") || state.contains("delay") {
                        "warning"
                    } else if state.contains("none") {
                        "success"
                    } else {
                        "default"
                    };
                    let mut entry = found.clone();
                    entry["label"] = json!(label);
                    entry
                }
                _ => json!({"name": name, "label": "danger", "status_translated": "Disabled or inactive"}),
            })
            .collect();
        out.insert(tier.clone(), Value::Array(list));
    }
    Value::Object(out)
}

/// `delAction` of gateway groups: a group named in any `<gateway>` is in use.
fn group_in_use(app: &App, uuid: &str) -> Option<String> {
    let document = crate::load_config(app).ok()?;
    let mut names = Vec::new();
    for id in uuid.split(',') {
        if let Some(group) = document.root.child("gateways").and_then(|container| container.children_named("gateway_group").find(|group| group.attr("uuid") == Some(id))) {
            names.push(text(group, "name"));
        }
    }
    for name in names {
        if let Some((owner, element)) = find_gateway_reference(&document.root, &name) {
            let descr = ["description", "descr", "name"].iter().map(|key| text(owner, key)).find(|text| !text.is_empty()).unwrap_or_default();
            let _ = element;
            return Some(format!("Gateway group {name} in use by {} {descr} ({})", owner.name, owner.attr("uuid").unwrap_or("")));
        }
    }
    None
}

fn find_gateway_reference<'a>(element: &'a Element, name: &str) -> Option<(&'a Element, &'a Element)> {
    for child in element.element_children() {
        if child.name == "gateway" && child.text() == name {
            return Some((element, child));
        }
        if let Some(found) = find_gateway_reference(child, name) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::areas::system::testing::app_with;
    use crate::tests::{fake_configd, send};

    const CONFIG: &str = r#"<opnsense><system><hostname>fw</hostname></system><interfaces><wan><enable>1</enable><if>vtnet1</if><descr>WAN</descr><ipaddr>dhcp</ipaddr></wan><lan><enable>1</enable><if>vtnet0</if><ipaddr>10.0.2.15</ipaddr><subnet>24</subnet><gateway>LAN_GW</gateway></lan></interfaces><OPNsense><Gateways version="1.0.0"><gateway_item uuid="11111111-2222-4333-8444-555555555555"><disabled>0</disabled><name>LAN_GW</name><interface>lan</interface><ipprotocol>inet</ipprotocol><gateway>10.0.2.2</gateway><priority>255</priority><weight>1</weight><monitor_disable>1</monitor_disable><descr>lab</descr></gateway_item><gateway_item uuid="11111111-2222-4333-8444-666666666666"><disabled>0</disabled><name>FAR_GW</name><interface>lan</interface><ipprotocol>inet</ipprotocol><gateway>192.0.2.1</gateway><priority>255</priority><weight>1</weight><monitor_disable>1</monitor_disable></gateway_item></Gateways></OPNsense></opnsense>"#;

    fn reply(event: &str) -> &'static str {
        match event {
            "interface gateways status" => r#"{"LAN_GW":{"name":"LAN_GW","status":"none","status_translated":"Online","delay":"0.3 ms","stddev":"0.1 ms","loss":"0.0 %"}}"#,
            "interface list ifconfig" => r#"{"vtnet0":{"ipv4":[{"ipaddr":"10.0.2.15","subnetbits":24}],"ipv6":[]}}"#,
            "interface routes list -n json" => r#"[{"proto":"ipv4","destination":"default","gateway":"10.0.2.2","flags":"UGS","use":"10","mtu":"1500","netif":"vtnet0","expire":""}]"#,
            "interface routes configure" => "OK\n",
            _ => "",
        }
    }

    #[test]
    fn dynamic_wan_gateway_comes_from_the_router_file() {
        let document = Document::parse(CONFIG).unwrap();
        let list = gateways(&document, &|device, family| (device == "vtnet1" && family == "inet").then(|| "198.51.100.1".to_string()));
        let names: Vec<String> = list.iter().map(|gw| value_text(&gw["name"])).collect();
        assert_eq!(names, ["WAN_DHCP", "FAR_GW", "LAN_GW"], "254 sorts before 255; equal priorities keep krsort order (last added first)");
        assert_eq!(list[0]["gateway"], "198.51.100.1");
        assert_eq!(list[0]["virtual"], true);
    }

    #[tokio::test]
    async fn search_attaches_status_and_flags_far_gateways() {
        let (socket, seen, thread) = fake_configd(reply, 5);
        let (app, dir) = app_with(CONFIG, socket);
        let found = send(&app, "POST", "/api/routing/settings/search_gateway", r#"{"current":1,"rowCount":-1}"#).await;
        let rows = found["rows"].as_array().unwrap();
        let lan = rows.iter().find(|row| row["name"] == "LAN_GW").unwrap();
        assert_eq!(lan["status"], "Online");
        assert_eq!(lan["label_class"], "fa fa-plug text-success");
        assert_eq!(lan["interface_descr"], "LAN");
        let far = rows.iter().find(|row| row["name"] == "FAR_GW").unwrap();
        assert_eq!(far["status"], "Misconfigured Gateway IP");
        assert_eq!(far["delay"], "~");
        let routes = send(&app, "GET", "/api/diagnostics/interface/get_routes", "").await;
        assert_eq!(routes[0]["intf_description"], "LAN");
        assert_eq!(routes[0]["id"], "default,10.0.2.2");
        let applied = send(&app, "POST", "/api/routes/routes/reconfigure", "{}").await;
        assert_eq!(applied, json!({"status": "ok"}));
        let in_use = send(&app, "POST", "/api/routing/settings/del_gateway/11111111-2222-4333-8444-555555555555", "{}").await;
        assert!(in_use["errorMessage"].is_string());
        assert!(in_use["errorMessage"].as_str().unwrap().contains("in use on Interface 'lan'") || in_use["errorMessage"].as_str().unwrap().contains("Interface"), "{in_use}");
        thread.join().unwrap();
        assert!(seen.lock().unwrap().contains(&"interface routes configure".to_string()));
        let _ = std::fs::remove_dir_all(dir);
    }
}
