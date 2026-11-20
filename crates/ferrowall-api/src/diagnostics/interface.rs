//! `controllers/OPNsense/Diagnostics/Api/InterfaceController.php`: the route table
//! (`getRoutes`, `delRoute`), and for Interfaces the CARP status of the virtual IPs and the
//! pfsync nodes.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use crate::backend::configdp;
use crate::mvc::request::parse_str;
use crate::mvc::router::{Call, Reply};
use crate::php;

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

/// `getInterfaceNames()`: each device by its interface's description, or its key in
/// capitals.
async fn interface_names(call: &Call) -> HashMap<String, String> {
    let mut names = HashMap::new();
    if let Ok(doc) = call.state.document().await {
        if let Some(interfaces) = doc.root.child("interfaces") {
            for node in interfaces.elements() {
                let device = node
                    .child("if")
                    .map(ferrowall_model::Element::text)
                    .unwrap_or_default();
                let descr = node
                    .child("descr")
                    .map(ferrowall_model::Element::text)
                    .unwrap_or_default();
                let name = if descr.is_empty() {
                    node.name.to_uppercase()
                } else {
                    descr
                };
                names.insert(device, name);
            }
        }
    }
    names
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
        let mut response = crate::base::search_recordset_base::search_recordset_base(
            &call.post,
            &Value::Array(records),
            None,
            None,
            filter,
        );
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
            crate::base::search_recordset_base::search_recordset_base(
                &call.post, &nodes, None, None, None,
            ),
        )
    })
}
