//! `controllers/OPNsense/Diagnostics/Api/InterfaceController.php`: the route table
//! (`getRoutes`, `delRoute`), and for Interfaces the CARP status of the virtual IPs and the
//! pfsync nodes, the ARP and NDP tables, and Netstat's statistics.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use crate::backend::configdp;
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::request::parse_str;
use crate::mvc::router::{Call, Reply};
use crate::php;

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

/// `getInterfaceNames()`: each device by its interface's description, or its key in
/// capitals, in natural order of the names (`natcasesort()`).
async fn ordered_names(call: &Call) -> Vec<(String, String)> {
    let mut names: Vec<(String, String)> = Vec::new();
    if let Ok(doc) = call.state.document().await {
        for node in doc
            .root
            .child("interfaces")
            .iter()
            .flat_map(|i| i.elements())
        {
            let text = |name: &str| {
                node.child(name)
                    .map(ferrowall_model::Element::text)
                    .unwrap_or_default()
            };
            let descr = text("descr");
            let name = if php::empty_text(&descr) {
                node.name.to_ascii_uppercase()
            } else {
                descr
            };
            let device = text("if");
            match names.iter_mut().find(|(found, _)| *found == device) {
                Some(entry) => entry.1 = name,
                None => names.push((device, name)),
            }
        }
    }
    names.sort_by(|(_, a), (_, b)| ferrowall_model::strnatcasecmp(a, b));
    names
}

async fn interface_names(call: &Call) -> HashMap<String, String> {
    ordered_names(call).await.into_iter().collect()
}

/// `getRoutesAction()`: the routes, numeric unless `resolve` is asked for, each with its
/// interface's description and an `id` of destination and gateway.
pub fn get_routes(call: Call) -> Action {
    Box::pin(async move {
        let resolve = call
            .post
            .get("resolve")
            .cloned()
            .or_else(|| parse_str(&call.query).get("resolve").cloned());
        let event = if php::empty(resolve.as_ref()) {
            "interface routes list -n json"
        } else {
            "interface routes list json"
        };
        let answer = call
            .state
            .configd
            .run_async(event)
            .await
            .unwrap_or_default();
        let mut table: Option<Value> = serde_json::from_str(&answer).ok();
        if let Some(Value::Array(_) | Value::Object(_)) = &table {
            let names = interface_names(&call).await;
            let entries: Vec<&mut Value> = match table.as_mut() {
                Some(Value::Array(list)) => list.iter_mut().collect(),
                Some(Value::Object(map)) => map.values_mut().collect(),
                _ => Vec::new(),
            };
            for entry in entries {
                let Value::Object(entry) = entry else {
                    continue;
                };
                let netif = php::string(entry.get("netif").unwrap_or(&Value::Null));
                let description = names.get(&netif).cloned().unwrap_or_default();
                entry.insert("intf_description".into(), json!(description));
                let id = format!(
                    "{},{}",
                    php::string(entry.get("destination").unwrap_or(&Value::Null)),
                    php::string(entry.get("gateway").unwrap_or(&Value::Null))
                );
                entry.insert("id".into(), json!(id));
            }
        }
        Reply::from_php(table)
    })
}

/// `delRouteAction()`: on a POST with both, `interface route del <destination> <gateway>`,
/// tags stripped, answering configd's message.
pub fn del_route(call: Call) -> Action {
    Box::pin(async move {
        let posted = |name: &str| {
            call.post
                .get(name)
                .map(|value| php::strip_tags(&php::string(value)))
        };
        let (Some(destination), Some(gateway)) = (posted("destination"), posted("gateway")) else {
            return Reply::Json(StatusCode::OK, json!({"message": "error"}));
        };
        if call.method != Method::POST {
            return Reply::Json(StatusCode::OK, json!({"message": "error"}));
        }
        let answer = call
            .state
            .configd
            .run_async(&configdp("interface route del", &[&destination, &gateway]))
            .await
            .unwrap_or_default();
        Reply::Json(StatusCode::OK, json!({"message": answer.trim()}))
    })
}

/// configd's answer as JSON, `null` when it isn't.
async fn decoded(call: &Call, action: &str) -> Value {
    call.state
        .configd
        .run_async(action)
        .await
        .ok()
        .and_then(|answer| serde_json::from_str(&answer).ok())
        .unwrap_or(Value::Null)
}

/// What PHP's `foreach` walks: a list's items, or an object's values.
fn entries(value: &Value) -> Vec<&Value> {
    match value {
        Value::Array(items) => items.iter().collect(),
        Value::Object(items) => items.values().collect(),
        _ => Vec::new(),
    }
}

/// An address as `inet_pton()` reads it, or `None` (which PHP indexes as `""`).
fn address_key(address: &str) -> Option<std::net::IpAddr> {
    address.parse().ok()
}

/// The stored VIPs with a VHID, each as its fields.
fn vips_with_vhid(doc: &ferrowall_model::Document) -> Vec<HashMap<String, String>> {
    doc.root
        .child("virtualip")
        .into_iter()
        .flat_map(|vips| vips.children_named("vip"))
        .map(|vip| {
            vip.elements()
                .map(|field| (field.name.clone(), field.text()))
                .collect::<HashMap<_, _>>()
        })
        .filter(|vip| vip.get("vhid").is_some_and(|vhid| !php::empty_text(vhid)))
        .collect()
}

/// The CARP addresses ifconfig reports, each with its VHID's state and its VIP's mode.
fn live_records(
    ifconfig: &Value,
    names: &HashMap<String, String>,
    modes: &[(Option<std::net::IpAddr>, String)],
    vhids: &mut Vec<String>,
) -> Vec<Value> {
    let mut records = Vec::new();
    for (device, data) in ifconfig.as_object().into_iter().flatten() {
        let carps = entries(&data["carp"]);
        if carps.is_empty() {
            continue;
        }
        let mut by_vhid: HashMap<String, &Value> = HashMap::new();
        for carp in carps {
            let vhid = php::string(&carp["vhid"]);
            vhids.push(vhid.clone());
            by_vhid.insert(vhid, carp);
        }
        for family in ["ipv4", "ipv6"] {
            for subnet in entries(&data[family]) {
                let vhid = php::string(&subnet["vhid"]);
                if php::empty_text(&vhid) {
                    continue;
                }
                let carp = by_vhid.get(&vhid).copied().unwrap_or(&Value::Null);
                let address = php::string(&subnet["ipaddr"]);
                let key = address_key(&address);
                let mode = modes
                    .iter()
                    .rev()
                    .find(|(found, _)| *found == key)
                    .map_or("ipalias".to_string(), |(_, mode)| mode.clone());
                let interface = names.get(device).filter(|name| !name.is_empty());
                records.push(json!({
                    "interface": interface,
                    "vhid": subnet["vhid"],
                    "advbase": carp["advbase"],
                    "advskew": carp["advskew"],
                    "subnet": subnet["ipaddr"],
                    "status": carp["status"],
                    "mode": mode,
                }));
            }
        }
    }
    records
}

/// "add disabled or not yet enabled": the configured VIPs whose VHID ifconfig doesn't show.
fn disabled_records(
    doc: &ferrowall_model::Document,
    vips: &[HashMap<String, String>],
    vhids: &[String],
) -> Vec<Value> {
    let field =
        |vip: &HashMap<String, String>, name: &str| vip.get(name).cloned().unwrap_or_default();
    vips.iter()
        .filter(|vip| !vhids.contains(&field(vip, "vhid")))
        .map(|vip| {
            let interface = field(vip, "interface");
            let descr = doc
                .root
                .child("interfaces")
                .and_then(|interfaces| interfaces.child(&interface))
                .and_then(|node| node.child("descr"))
                .map(ferrowall_model::Element::text)
                .filter(|descr| !php::empty_text(descr));
            json!({
                "vhid": field(vip, "vhid"),
                "advbase": field(vip, "advbase"),
                "advskew": field(vip, "advskew"),
                "subnet": field(vip, "subnet"),
                "mode": field(vip, "mode"),
                "interface": descr.unwrap_or_else(|| interface.to_ascii_uppercase()),
                "status": "DISABLED",
            })
        })
        .collect()
}

/// `getVipStatusAction()`: each CARP address with its state (and the configured ones not up
/// as DISABLED), only the posted `mode`s when given, with `interface show carp`.
pub fn get_vip_status(call: Call) -> Action {
    Box::pin(async move {
        let Ok(doc) = call.state.document().await else {
            return Reply::Json(StatusCode::INTERNAL_SERVER_ERROR, json!([]));
        };
        let vips = vips_with_vhid(&doc);
        let modes: Vec<(Option<std::net::IpAddr>, String)> = vips
            .iter()
            .map(|vip| {
                let subnet = vip.get("subnet").cloned().unwrap_or_default();
                (
                    address_key(&subnet),
                    vip.get("mode").cloned().unwrap_or_default(),
                )
            })
            .collect();
        let ifconfig = decoded(&call, "interface list ifconfig").await;
        let names = interface_names(&call).await;
        let mut vhids = Vec::new();
        let mut records = live_records(&ifconfig, &names, &modes, &mut vhids);
        records.extend(disabled_records(&doc, &vips, &vhids));
        for record in &mut records {
            let status = php::string(&record["status"]);
            let shown = match status.as_str() {
                "MASTER" | "BACKUP" | "INIT" => status.clone(),
                _ => "DISABLED".into(),
            };
            record["status_txt"] = json!(call.catalog.gettext(&shown));
            let vhid = php::string(&record["vhid"]);
            record["vhid_txt"] = if record["mode"] == "carp" {
                json!(ferrowall_model::sprintf(
                    call.catalog.gettext("%s (freq. %s/%s)"),
                    &[
                        &vhid,
                        &php::string(&record["advbase"]),
                        &php::string(&record["advskew"])
                    ],
                ))
            } else {
                record["vhid"].clone()
            };
        }
        let wanted: Vec<String> = match &call.post["mode"] {
            Value::Array(modes) => modes.iter().map(php::string).collect(),
            Value::Null => Vec::new(),
            one => vec![php::string(one)],
        };
        let filtering = !wanted.is_empty();
        let mut keep = move |record: &mut serde_json::Map<String, Value>| {
            wanted.contains(&php::string(&record["mode"]))
        };
        let filter: Option<&mut crate::base::search_recordset_base::Filter> =
            filtering.then_some(&mut keep);
        let mut response =
            search_recordset_base(&call.post, &Value::Array(records), None, None, filter);
        let carp = decoded(&call, "interface show carp").await;
        response["carp"] = if carp.is_null() { json!([]) } else { carp };
        Reply::Json(StatusCode::OK, response)
    })
}

/// `carpStatusAction($status)`: on a POST, `interface carp_set_status <status>`'s answer.
pub fn carp_status(call: Call) -> Action {
    Box::pin(async move {
        let status = call.route.params.first().cloned().unwrap_or_default();
        if call.method == Method::POST {
            let answer = decoded(&call, &configdp("interface carp_set_status", &[&status])).await;
            if !php::empty(Some(&answer)) {
                return Reply::from_php(Some(answer));
            }
        }
        Reply::Json(StatusCode::OK, json!({"message": "error"}))
    })
}

/// `getPfsyncNodesAction()`: the pfsync peers `filter list pfsync json` names.
pub fn get_pfsync_nodes(call: Call) -> Action {
    Box::pin(async move {
        let found = decoded(&call, "filter list pfsync json").await;
        let nodes = if php::empty(found.get("nodes")) {
            json!([])
        } else {
            found["nodes"].clone()
        };
        Reply::Json(
            StatusCode::OK,
            search_recordset_base(&call.post, &nodes, None, None, None),
        )
    })
}

/// `getInterfaceNamesAction()`.
pub fn get_interface_names(call: Call) -> Action {
    Box::pin(async move {
        let names: serde_json::Map<String, Value> = ordered_names(&call)
            .await
            .into_iter()
            .map(|(device, name)| (device, json!(name)))
            .collect();
        Reply::Json(StatusCode::OK, Value::Object(names))
    })
}

/// A neighbor table, each entry with its interface's description (`""` for none).
async fn neighbors(call: &Call, action: &str) -> Value {
    let mut table = decoded(call, action).await;
    if table.is_array() || table.is_object() {
        let names = interface_names(call).await;
        for entry in entries_mut(&mut table) {
            let device = php::string(&entry["intf"]);
            entry["intf_description"] = json!(names.get(&device).cloned().unwrap_or_default());
        }
    }
    table
}

fn entries_mut(value: &mut Value) -> Vec<&mut Value> {
    match value {
        Value::Array(items) => items.iter_mut().collect(),
        Value::Object(items) => items.values_mut().collect(),
        _ => Vec::new(),
    }
}

/// `getArpAction()`: names resolved when `resolve` is `yes`.
async fn arp(call: &Call) -> Value {
    let resolve = call
        .post
        .get("resolve")
        .cloned()
        .or_else(|| parse_str(&call.query).get("resolve").cloned());
    let action = if resolve.as_ref().map(php::string).as_deref() == Some("yes") {
        "interface list arp -r json"
    } else {
        "interface list arp json"
    };
    neighbors(call, action).await
}

pub fn get_arp(call: Call) -> Action {
    Box::pin(async move { Reply::from_php(Some(arp(&call).await)) })
}

pub fn search_arp(call: Call) -> Action {
    Box::pin(async move {
        let table = arp(&call).await;
        Reply::Json(
            StatusCode::OK,
            search_recordset_base(&call.post, &table, None, None, None),
        )
    })
}

/// `flushArpAction()`: on a POST, configd's own answer.
pub fn flush_arp(call: Call) -> Action {
    Box::pin(async move {
        if call.method != Method::POST {
            return Reply::Json(StatusCode::OK, json!({"message": "error"}));
        }
        let answer = call
            .state
            .configd
            .run_async("interface flush arp")
            .await
            .unwrap_or_default();
        Reply::from_php(Some(json!(answer)))
    })
}

pub fn get_ndp(call: Call) -> Action {
    Box::pin(
        async move { Reply::from_php(Some(neighbors(&call, "interface list ndp json").await)) },
    )
}

pub fn search_ndp(call: Call) -> Action {
    Box::pin(async move {
        let table = neighbors(&call, "interface list ndp json").await;
        Reply::Json(
            StatusCode::OK,
            search_recordset_base(&call.post, &table, None, None, None),
        )
    })
}

/// The actions that answer configd's JSON as it is.
pub fn decoded_action(action: &'static str) -> impl Fn(Call) -> Action {
    move |call| Box::pin(async move { Reply::from_php(Some(decoded(&call, action).await)) })
}

pub fn get_protocol_statistics(call: Call) -> Action {
    decoded_action("interface show protocol")(call)
}

pub fn get_memory_statistics(call: Call) -> Action {
    decoded_action("interface show memory")(call)
}

pub fn get_bpf_statistics(call: Call) -> Action {
    decoded_action("interface show bpf")(call)
}

pub fn get_netisr_statistics(call: Call) -> Action {
    decoded_action("interface show netisr")(call)
}

pub fn get_interface_config(call: Call) -> Action {
    decoded_action("interface list ifconfig")(call)
}

/// `getInterfaceStatisticsAction()`: each interface's counters, keyed by its name, device
/// and address.
pub fn get_interface_statistics(call: Call) -> Action {
    Box::pin(async move {
        let found = decoded(&call, "interface show interfaces").await;
        let mut stats = serde_json::Map::new();
        let nodes = &found["statistics"]["interface"];
        if !php::empty(Some(nodes)) {
            let names = interface_names(&call).await;
            for node in entries(nodes) {
                let device = php::string(&node["name"]);
                let address = php::string(&node["address"]);
                let key = match names.get(&device).filter(|name| !php::empty_text(name)) {
                    Some(name) => format!("[{name}] ({device}) / {address}"),
                    None => format!("[{device}] / {address}"),
                };
                stats.insert(key, node.clone());
            }
        }
        Reply::Json(StatusCode::OK, json!({ "statistics": stats }))
    })
}

/// `getSocketStatisticsAction()`: netstat's sockets, each joined with what sockstat says of
/// it (`array_merge_recursive()`), the internet ones apart from the UNIX ones.
pub fn get_socket_statistics(call: Call) -> Action {
    Box::pin(async move {
        let found = decoded(&call, "interface show sockets").await;
        let mut internet = serde_json::Map::new();
        let mut unix = serde_json::Map::new();
        let sockets = &found["statistics"]["socket"];
        if !php::empty(Some(sockets)) {
            let sockstat = decoded(&call, "interface dump sockstat").await;
            let mut by_socket: HashMap<String, Value> = HashMap::new();
            for record in entries(&sockstat) {
                let key = format!(
                    "{}/{}{}",
                    php::string(&record["proto"]),
                    php::string(&record["local"]),
                    php::string(&record["remote"])
                );
                by_socket.insert(key, record.clone());
            }
            for node in entries(sockets) {
                socket(node, &by_socket, &mut internet, &mut unix);
            }
        }
        Reply::Json(
            StatusCode::OK,
            json!({ "statistics": {
                "Active Internet connections": internet,
                "Active UNIX domain sockets": unix,
            }}),
        )
    })
}

fn socket(
    node: &Value,
    by_socket: &HashMap<String, Value>,
    internet: &mut serde_json::Map<String, Value>,
    unix: &mut serde_json::Map<String, Value>,
) {
    let part = |node: &Value, end: &str, field: &str| php::string(&node[end][field]);
    if !php::empty(node.get("protocol")) {
        let protocol = php::string(&node["protocol"]);
        let key = format!(
            "{protocol}/{}:{}{}:{}",
            part(node, "local", "address"),
            part(node, "local", "port"),
            part(node, "remote", "address"),
            part(node, "remote", "port")
        );
        let node = by_socket.get(&key).map_or_else(
            || node.clone(),
            |record| php::array_merge_recursive(node, record),
        );
        let shown = format!(
            "{protocol}/[{}:{}-{}:{}]",
            part(&node, "local", "address"),
            part(&node, "local", "port"),
            part(&node, "remote", "address"),
            part(&node, "remote", "port")
        );
        internet.insert(shown, node);
        return;
    }
    let mut node = node.clone();
    let path = php::string(&node["path"]);
    if !php::empty(node.get("type")) && !php::empty_text(&path) {
        let key = format!("{}/{path}", php::string(&node["type"]));
        if let Some(record) = by_socket.get(&key) {
            node = php::array_merge_recursive(&node, record);
        }
    }
    let path = php::string(&node["path"]);
    let key = if php::empty_text(&path) {
        php::string(&node["address"])
    } else {
        format!("{} - {path}", php::string(&node["address"]))
    };
    unix.insert(key, node);
}
