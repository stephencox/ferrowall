//! `OPNsense\Interfaces\Api\OverviewController` (26.7): the interface
//! overview grid, the per-device details dialog, reload and the JSON export,
//! built from configd `interface list ifconfig`, `interface routes list`,
//! `interface address` and `interface list stats`.

use axum::http::header;
use axum::response::{IntoResponse, Response};
use opn_model::Document;
use serde_json::{json, Map, Value};

use super::super::Request;
use super::php::{self, J};
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "interfaces" || request.controller != "overview" {
        return None;
    }
    let response = match request.action {
        "interfaces_info" => {
            let detailed = !php::php_empty(request.arg(0).map(|arg| Value::String(arg.to_string())).as_ref());
            let rows = parse_if_info(app, None, detailed).await;
            let records: Vec<Map<String, Value>> = rows.iter().filter_map(|row| row.value().as_object().cloned()).collect();
            php::ok(search_fields(records, request))
        }
        "get_interface" => get_interface(app, request.arg(0)).await,
        "reload_interface" => {
            if request.is_get {
                return Some(php::ok(json!({"message": "failed"})));
            }
            match request.arg(0).filter(|id| !id.is_empty()) {
                Some(identifier) => {
                    let reply = php::configd_run(app, &php::configdp("interface reconfigure", &[identifier])).await;
                    php::ok(json!({"message": reply}))
                }
                None => php::ok(json!({"message": "failed"})),
            }
        }
        "export" => {
            let rows = parse_if_info(app, None, true).await;
            let body = serde_json::to_string(&J::Arr(rows)).unwrap_or_default();
            ([(header::CONTENT_TYPE, "application/json"), (header::CONTENT_DISPOSITION, "attachment; filename=ifconfig.json")], body).into_response()
        }
        _ => return None,
    };
    Some(response)
}

/// `searchRecordsetBase($result, [fields...])`: the search only looks at these columns.
fn search_fields(records: Vec<Map<String, Value>>, request: &Request<'_>) -> Value {
    const FIELDS: [&str; 9] = ["status", "description", "device", "link_type", "ipv4", "ipv6", "gateways", "vlan_tag", "routes"];
    let phrase = php::param_str(request, "searchPhrase").unwrap_or_default().to_lowercase();
    let clauses: Vec<&str> = phrase.split_whitespace().collect();
    let filter = |record: &Map<String, Value>| {
        clauses.iter().all(|clause| {
            FIELDS.iter().any(|field| record.get(*field).map(php::flat_text).unwrap_or_default().to_lowercase().contains(clause))
        })
    };
    let filtered: Vec<Map<String, Value>> = records.into_iter().filter(|record| filter(record)).collect();
    let mut body = request.body.cloned().unwrap_or_else(|| json!({}));
    if let Some(map) = body.as_object_mut() {
        map.shift_remove("searchPhrase");
    }
    let stripped = super::super::Request { body: Some(&body), ..*request };
    php::search_recordset(filtered, &stripped, None, &|_| true)
}

/// `Autoconf::all($if)`: values the dynamic address clients left in /tmp.
fn autoconf(device: &str) -> Vec<(String, J)> {
    let dir = if cfg!(test) { std::env::temp_dir().join("opn-interfaces-autoconf") } else { std::path::PathBuf::from("/tmp") };
    let mut out = Vec::new();
    for key in ["nameserver", "prefix", "router", "searchdomain"] {
        for suffix in ["", "v6"] {
            let path = dir.join(format!("{device}_{key}{suffix}"));
            if let Ok(text) = std::fs::read_to_string(&path) {
                let lines: Vec<J> = text.lines().map(str::trim).filter(|line| !line.is_empty()).map(J::str).collect();
                if lines.is_empty() {
                    continue;
                }
                let name = format!("{key}{suffix}");
                match out.iter_mut().find(|(existing, _): &&mut (String, J)| existing == &name) {
                    Some(slot) => slot.1 = J::Arr(lines),
                    None => out.push((name, J::Arr(lines))),
                }
            }
        }
    }
    out
}

/// `Gateways::getInterfaceGateway($if, $ipproto)`: the gateway configured on
/// the interface (config `gateway`/`gatewayv6` names resolved against the
/// gateway list), else the default-flagged gateway item for that interface.
fn interface_gateway(document: &Document, identifier: &str, inet6: bool) -> Option<String> {
    let interface = php::interfaces(document).into_iter().find(|(key, _)| key == identifier).map(|(_, element)| element)?;
    let mut items: Vec<opn_model::Element> = Vec::new();
    if let Some(gateways) = document.root.child("OPNsense").and_then(|node| node.child("Gateways")) {
        items.extend(gateways.children_named("gateway_item").cloned());
    }
    if let Some(gateways) = document.root.child("gateways") {
        items.extend(gateways.children_named("gateway_item").cloned());
    }
    let family = if inet6 { "inet6" } else { "inet" };
    let named = php::text(&interface, if inet6 { "gatewayv6" } else { "gateway" });
    for item in &items {
        if php::text(item, "interface") != identifier || php::text(item, "ipprotocol") != family {
            continue;
        }
        if !named.is_empty() && php::text(item, "name") != named {
            continue;
        }
        if php::text(item, "disabled") == "1" {
            continue;
        }
        let gateway = php::text(item, "gateway");
        if php::is_ip(&gateway) {
            return Some(gateway);
        }
    }
    None
}

pub async fn parse_if_info(app: &App, interface: Option<&str>, detailed: bool) -> Vec<J> {
    let document = crate::load_config(app).unwrap_or_else(|_| Document::parse("<opnsense/>").expect("empty"));
    let event = php::configdp("interface list ifconfig", &[interface.unwrap_or("")]);
    let mut ifinfo = php::configd_ordered(app, &event).await.unwrap_or(J::Obj(Vec::new()));
    let routes = php::configd_ordered(app, "interface routes list -n json").await.unwrap_or(J::Arr(Vec::new()));
    let ifaddr = php::configd_ordered(app, "interface address").await.unwrap_or(J::Obj(Vec::new()));
    if detailed {
        let stats = php::configd_ordered(app, &php::configdp("interface list stats", &[interface.unwrap_or("")])).await.unwrap_or(J::Null);
        let devices: Vec<String> = ifinfo.entries().iter().map(|(key, _)| key.clone()).collect();
        for device in devices {
            if interface.is_some_and(|wanted| wanted != device) {
                continue;
            }
            let value = if interface.is_some() { stats.clone() } else { stats.get(&device).cloned().unwrap_or(J::Null) };
            if let J::Obj(pairs) = &mut ifinfo {
                if let Some((_, details)) = pairs.iter_mut().find(|(key, _)| key == &device) {
                    details.set("statistics", value);
                }
            }
        }
    }
    if let J::Obj(pairs) = &mut ifinfo {
        for route in routes.items() {
            let netif = route.get("netif").map(J::text).unwrap_or_default();
            if netif.is_empty() {
                continue;
            }
            if let Some((_, details)) = pairs.iter_mut().find(|(key, value)| key == &netif && !value.is_empty_php()) {
                let mut list = details.get("routes").map(|value| value.items().to_vec()).unwrap_or_default();
                list.push(route.get("destination").cloned().unwrap_or(J::Null));
                details.set("routes", J::Arr(list));
            }
        }
        for (key, element) in php::interfaces(&document) {
            let device = php::text(&element, "if");
            if device.is_empty() {
                continue;
            }
            if let Some((_, details)) = pairs.iter_mut().find(|(name, value)| name == &device && !value.is_empty_php()) {
                let mut props: Vec<(String, J)> = element.element_children().map(|child| (child.name.clone(), J::Str(child.text()))).collect();
                props.push(("identifier".into(), J::Str(key.clone())));
                details.set("config", J::Obj(props));
            }
        }
    }
    let mut result = Vec::new();
    for (device, details) in ifinfo.entries() {
        if device == "pfsync0" {
            continue;
        }
        let mut tmp = details.clone();
        for (key, value) in autoconf(device) {
            tmp.set(&format!("ifctl.{key}"), value);
        }
        let flags: Vec<String> = details.get("flags").map(|flags| flags.items().iter().map(J::text).collect()).unwrap_or_default();
        let mut status = if flags.iter().any(|flag| flag == "up") { "up".to_string() } else { "down".to_string() };
        let raw = details.get("status").map(J::text).unwrap_or_default();
        if !raw.is_empty() && raw != "active" && raw != "running" {
            status = raw;
        }
        tmp.set("status", J::Str(status));
        let Some(config) = details.get("config").filter(|config| !config.is_empty_php()).cloned() else {
            tmp.set("identifier", J::str(""));
            tmp.set("description", J::str("Unassigned Interface"));
            result.push(tmp);
            continue;
        };
        let cfg = |key: &str| config.get(key).map(J::text).unwrap_or_default();
        let identifier = cfg("identifier");
        tmp.set("identifier", J::Str(identifier.clone()));
        tmp.set("description", J::Str(if cfg("descr").is_empty() { identifier.to_uppercase() } else { cfg("descr") }));
        tmp.set("enabled", J::Bool(!php::php_empty(Some(&Value::String(cfg("enable"))))));
        let mut link_type = if cfg("ipaddr").is_empty() { "none".to_string() } else { cfg("ipaddr") };
        // PHP sets $tmp['link_type'] here and overwrites it below, so the key keeps this place.
        tmp.set("link_type", J::Str(link_type.clone()));
        for (primary, index) in [(4, 0usize), (6, 1usize)] {
            let addr = ifaddr.get(&identifier).and_then(|list| match list {
                J::Arr(items) => items.get(index).cloned(),
                J::Obj(_) => list.get(&index.to_string()).cloned(),
                _ => None,
            });
            let address = addr.as_ref().and_then(|addr| addr.get("address")).map(J::text).unwrap_or_default();
            let bits = addr.as_ref().and_then(|addr| addr.get("bits")).map(J::text).unwrap_or_default();
            tmp.set(&format!("addr{primary}"), J::Str(if address.is_empty() { String::new() } else { format!("{address}/{bits}") }));
        }
        if php::is_ip(&link_type) {
            link_type = "static".into();
        } else if cfg("ipaddr").is_empty() && !cfg("ipaddrv6").is_empty() {
            link_type = cfg("ipaddrv6");
            if php::is_ip(&link_type) {
                link_type = "static".into();
            }
        }
        tmp.set("link_type", J::Str(link_type));
        tmp.remove("ipv4");
        tmp.remove("ipv6");
        for proto in ["ipv4", "ipv6"] {
            let mut entries = Vec::new();
            for ip in details.get(proto).map(J::items).unwrap_or(&[]) {
                let ipaddr = ip.get("ipaddr").map(J::text).unwrap_or_default();
                if ipaddr.is_empty() {
                    continue;
                }
                let mut entry = J::obj(vec![("ipaddr", J::Str(format!("{ipaddr}/{}", ip.get("subnetbits").map(J::text).unwrap_or_default())))]);
                if let Some(vhid) = ip.get("vhid").filter(|vhid| !vhid.is_empty_php()) {
                    entry.set("vhid", vhid.clone());
                    for carp in details.get("carp").map(J::items).unwrap_or(&[]) {
                        if carp.get("vhid").map(J::text) == Some(vhid.text()) {
                            for key in ["status", "advbase", "advskew", "peer", "peer6"] {
                                entry.set(key, carp.get(key).cloned().unwrap_or(J::Null));
                            }
                        }
                    }
                }
                entries.push(entry);
            }
            if !entries.is_empty() {
                tmp.set(proto, J::Arr(entries));
            }
        }
        let tag = details.get("vlan").and_then(|vlan| vlan.get("tag")).filter(|tag| !tag.is_empty_php()).cloned().unwrap_or(J::Null);
        tmp.set("vlan_tag", tag);
        let gateways: Vec<J> = [false, true].iter().filter_map(|inet6| interface_gateway(&document, &identifier, *inet6)).map(J::Str).collect();
        tmp.set("gateways", J::Arr(gateways));
        result.push(tmp);
    }
    result
}

fn translation(key: &str) -> String {
    let known = [
        ("flags", "Flags"), ("options", "Options"), ("supported_media", "Supported Media"), ("is_physical", "Physical"),
        ("device", "Device"), ("name", "Name"), ("description", "Description"), ("status", "Status"), ("enabled", "Enabled"),
        ("link_type", "Link Type"), ("ipv4", "IPv4 Addresses"), ("ipv6", "IPv6 Addresses"), ("gateways", "Gateways"),
        ("routes", "Routes"), ("macaddr", "MAC Address"), ("media", "Media"), ("media_raw", "Media (Raw)"),
        ("mediaopt", "Media Options"), ("capabilities", "Capabilities"), ("identifier", "Identifier"), ("ipaddr", "IP Address"),
        ("subnetbits", "Subnet Bits"), ("statistics", "Statistics"), ("driver", "Driver"), ("index", "Index"),
        ("promiscuous listeners", "Promiscuous Listeners"), ("send queue length", "Send Queue Length"),
        ("send queue max length", "Send Queue Max Length"), ("send queue drops", "Send Queue Drops"), ("type", "Type"),
        ("address length", "Address Length"), ("header length", "Header Length"), ("link state", "Link State"),
        ("datalen", "Data Length"), ("metric", "Metric"), ("line rate", "Line Rate"), ("packets received", "Packets Received"),
        ("input errors", "Input Errors"), ("packets transmitted", "Packets Transmitted"), ("output errors", "Output Errors"),
        ("collisions", "Collisions"), ("bytes received", "Bytes Received"), ("bytes transmitted", "Bytes Transmitted"),
        ("multicasts received", "Multicasts Received"), ("multicasts transmitted", "Multicasts Transmitted"),
        ("input queue drops", "Input Queue Drops"), ("packets for unknown protocol", "Packets for Unknown Protocol"),
        ("HW offload capabilities", "Hardware Offload Capabilities"),
        ("uptime at attach or stat reset", "Uptime at Attach or Statistics Reset"), ("laggoptions", "LAGG Options"),
        ("lagghash", "LAGG Hash"), ("laggproto", "LAGG Protocol"), ("laggstatistics", "LAGG Statistics"), ("groups", "Groups"),
        ("active ports", "Active Ports"), ("vlan", "VLAN details"), ("vlan_tag", "VLAN Tag"),
        ("ifctl.nameserver", "Dynamic nameserver received"), ("ifctl.prefix", "Dynamic IPv6 prefix received"),
        ("ifctl.router", "Dynamic router received"), ("ifctl.searchdomain", "Dynamic searchdomain received"),
    ];
    known.iter().find(|(name, _)| *name == key).map(|(_, text)| text.to_string()).unwrap_or_else(|| key.to_string())
}

async fn get_interface(app: &App, device: Option<&str>) -> Response {
    let Some(device) = device.filter(|device| !device.is_empty()) else {
        return php::ok(json!({"message": "failed"}));
    };
    let Some(mut info) = parse_if_info(app, Some(device), true).await.into_iter().next().filter(|info| !info.is_empty_php()) else {
        return php::ok(json!({"message": "failed"}));
    };
    let mac = info.get("macaddr").map(J::text).unwrap_or_default();
    if !mac.is_empty() {
        if let Some(macs) = php::configd_ordered(app, "interface list macdb").await {
            let hi: String = mac.replace(':', "").chars().take(6).collect::<String>().to_uppercase();
            if let Some(vendor) = macs.get(&hi) {
                info.set("macaddr", J::Str(format!("{mac} - {}", vendor.text())));
            }
        }
    }
    if let Some(stats) = info.get("statistics").cloned() {
        info.remove("statistics");
        let mut stats = stats;
        stats.remove("flags");
        for (key, value) in stats.entries() {
            info.set(key, value.clone());
        }
    }
    info.remove("config");
    info.remove("carp");
    let translated: Vec<(String, J)> = info
        .entries()
        .iter()
        .map(|(key, value)| (key.clone(), J::obj(vec![("value", value.clone()), ("translation", J::Str(translation(key)))])))
        .collect();
    php::ok_j(J::obj(vec![("message", J::Obj(translated))]))
}
