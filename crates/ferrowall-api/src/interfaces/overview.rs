//! `controllers/OPNsense/Interfaces/Api/OverviewController.php`: Interfaces: Overview.
//!
//! Each device `interface list ifconfig` reports (pfsync0 left out), with its routes, the
//! config of the interface assigned to it, what its DHCP or SLAAC client received, its
//! addresses and CARP state, and its gateways; detailed, its statistics too.

use ferrowall_model::{Backend, Document};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::param;
use crate::backend::{configdp, PerRequest};
use crate::base::api_mutable_model_controller_base::{with_context, Failure, ModelController};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::response::php_json_encode;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("interfaces", "overview", "interfaces_info", |call| {
        Box::pin(interfaces_info(call))
    });
    api.route("interfaces", "overview", "get_interface", |call| {
        Box::pin(get_interface(call))
    });
    api.route("interfaces", "overview", "reload_interface", |call| {
        Box::pin(reload_interface(call))
    });
    api.route("interfaces", "overview", "export", |call| {
        Box::pin(export(call))
    });
}

/// `translations()`: each detail's label, by key.
const TRANSLATIONS: &[(&str, &str)] = &[
    ("flags", "Flags"),
    ("options", "Options"),
    ("supported_media", "Supported Media"),
    ("is_physical", "Physical"),
    ("device", "Device"),
    ("name", "Name"),
    ("description", "Description"),
    ("status", "Status"),
    ("enabled", "Enabled"),
    ("link_type", "IPv4 Link Type"),
    ("link_typev6", "IPv6 Link Type"),
    ("ipv4", "IPv4 Addresses"),
    ("ipv6", "IPv6 Addresses"),
    ("gateways", "Gateways"),
    ("routes", "Routes"),
    ("macaddr", "MAC Address"),
    ("media", "Media"),
    ("media_raw", "Media (Raw)"),
    ("mediaopt", "Media Options"),
    ("capabilities", "Capabilities"),
    ("identifier", "Identifier"),
    ("ipaddr", "IP Address"),
    ("subnetbits", "Subnet Bits"),
    ("statistics", "Statistics"),
    ("driver", "Driver"),
    ("index", "Index"),
    ("promiscuous listeners", "Promiscuous Listeners"),
    ("send queue length", "Send Queue Length"),
    ("send queue max length", "Send Queue Max Length"),
    ("send queue drops", "Send Queue Drops"),
    ("type", "Type"),
    ("address length", "Address Length"),
    ("header length", "Header Length"),
    ("link state", "Link State"),
    ("datalen", "Data Length"),
    ("metric", "Metric"),
    ("line rate", "Line Rate"),
    ("packets received", "Packets Received"),
    ("input errors", "Input Errors"),
    ("packets transmitted", "Packets Transmitted"),
    ("output errors", "Output Errors"),
    ("collisions", "Collisions"),
    ("bytes received", "Bytes Received"),
    ("bytes transmitted", "Bytes Transmitted"),
    ("multicasts received", "Multicasts Received"),
    ("multicasts transmitted", "Multicasts Transmitted"),
    ("input queue drops", "Input Queue Drops"),
    (
        "packets for unknown protocol",
        "Packets for Unknown Protocol",
    ),
    ("HW offload capabilities", "Hardware Offload Capabilities"),
    (
        "uptime at attach or stat reset",
        "Uptime at Attach or Statistics Reset",
    ),
    ("laggoptions", "LAGG Options"),
    ("lagghash", "LAGG Hash"),
    ("laggproto", "LAGG Protocol"),
    ("laggstatistics", "LAGG Statistics"),
    ("groups", "Groups"),
    ("active ports", "Active Ports"),
    ("vlan", "VLAN details"),
    ("vlan_tag", "VLAN Tag"),
    ("ifctl.nameserver", "Dynamic nameserver received"),
    ("ifctl.prefix", "Dynamic IPv6 prefix received"),
    ("ifctl.router", "Dynamic router received"),
    ("ifctl.searchdomain", "Dynamic searchdomain received"),
];

/// configd's answer as JSON, `null` when it isn't (`json_decode()`).
fn decoded(configd: &dyn Backend, action: &str) -> Value {
    configd
        .configd_run(action)
        .ok()
        .and_then(|answer| serde_json::from_str(&answer).ok())
        .unwrap_or(Value::Null)
}

fn empty(value: Option<&Value>) -> bool {
    crate::php::empty(value)
}

fn text(value: Option<&Value>) -> String {
    value.map(crate::php::string).unwrap_or_default()
}

/// `parseIfInfo($interface, $detailed)`.
fn parse_if_info(
    state: &AppState,
    call: &Call,
    interface: Option<&str>,
    detailed: bool,
) -> Result<Vec<Value>, Failure> {
    let param = interface.unwrap_or_default();
    let (ifconfig, stats) = (
        configdp("interface list ifconfig", &[param]),
        configdp("interface list stats", &[param]),
    );
    let configd = call.configd();
    let configd = PerRequest::new(&configd);
    // Independent reads, asked together.
    let mut actions = vec![
        ifconfig.as_str(),
        "interface routes list -n json",
        "interface address",
    ];
    if detailed {
        actions.push(&stats);
    }
    configd.prefetch(&actions);
    let mut ifinfo = match decoded(&configd, &ifconfig) {
        Value::Object(devices) => devices,
        _ => Map::new(),
    };
    let routes = decoded(&configd, "interface routes list -n json");
    let ifaddr = decoded(&configd, "interface address");
    if detailed {
        let stats = decoded(&configd, &stats);
        for (device, details) in &mut ifinfo {
            if interface.is_some_and(|wanted| wanted != device) {
                continue;
            }
            let found = if interface.is_some() {
                stats.clone()
            } else {
                stats.get(device).cloned().unwrap_or(Value::Null)
            };
            details["statistics"] = found;
        }
    }
    for route in routes.as_array().into_iter().flatten() {
        let netif = text(route.get("netif"));
        if let Some(details) = ifinfo.get_mut(&netif).filter(|d| !empty(Some(d))) {
            if !details["routes"].is_array() {
                details["routes"] = json!([]);
            }
            if let Some(list) = details["routes"].as_array_mut() {
                list.push(route.get("destination").cloned().unwrap_or(Value::Null));
            }
        }
    }
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    combine_config(&mut ifinfo, &doc);
    with_context(call, &doc, |ctx| -> Result<_, Failure> {
        Ok(ifinfo
            .iter()
            .filter(|(device, _)| device.as_str() != "pfsync0")
            .map(|(device, details)| format_details(state, ctx, &ifaddr, device, details))
            .collect())
    })
}

/// "combine interfaces details with config": the assigned interface's settings, and its key.
fn combine_config(ifinfo: &mut Map<String, Value>, doc: &Document) {
    let interfaces = doc.root.child("interfaces");
    for node in interfaces
        .iter()
        .flat_map(|interfaces| interfaces.elements())
    {
        let device = node.child("if").map(|e| e.text()).unwrap_or_default();
        let Some(details) = ifinfo.get_mut(&device) else {
            continue;
        };
        if crate::php::empty_text(&device) || empty(Some(details)) {
            continue;
        }
        let mut props = Map::new();
        for property in node.elements() {
            props.insert(property.name.clone(), json!(property.text()));
        }
        props.insert("identifier".into(), json!(node.name));
        details["config"] = Value::Object(props);
    }
}

/// One device as the page lists it ("format information").
fn format_details(
    state: &AppState,
    ctx: &ferrowall_model::Context,
    ifaddr: &Value,
    device: &str,
    details: &Value,
) -> Value {
    let mut tmp = details.as_object().cloned().unwrap_or_default();
    for (key, value) in ferrowall_model::autoconf::all(state.system.tmp_dir(), device) {
        tmp.insert(format!("ifctl.{key}"), value);
    }
    let up = details["flags"]
        .as_array()
        .is_some_and(|flags| flags.iter().any(|flag| flag == "up"));
    let mut status = if up { "up" } else { "down" }.to_string();
    let reported = text(details.get("status"));
    if !crate::php::empty_text(&reported) && !["active", "running"].contains(&reported.as_str()) {
        // "reflect current ifconfig status, such as 'no carrier'"
        status = reported;
    }
    tmp.insert("status".into(), json!(status));
    let Some(config) = details.get("config").filter(|config| !empty(Some(config))) else {
        tmp.insert("identifier".into(), json!(""));
        tmp.insert(
            "description".into(),
            json!(ctx.catalog.gettext("Unassigned Interface")),
        );
        return Value::Object(tmp);
    };
    let identifier = text(config.get("identifier"));
    let descr = text(config.get("descr"));
    let description = if crate::php::empty_text(&descr) {
        identifier.to_ascii_uppercase()
    } else {
        descr
    };
    tmp.insert("identifier".into(), json!(identifier));
    tmp.insert("description".into(), json!(description));
    tmp.insert("enabled".into(), json!(!empty(config.get("enable"))));
    link_type(&mut tmp, config);
    for (family, at) in [("addr4", 0), ("addr6", 1)] {
        let addr = &ifaddr[identifier.as_str()][at];
        let shown = if empty(addr.get("address")) {
            String::new()
        } else {
            format!("{}/{}", text(addr.get("address")), text(addr.get("bits")))
        };
        tmp.insert(family.into(), json!(shown));
    }
    addresses(&mut tmp, details);
    let tag = &details["vlan"]["tag"];
    let vlan_tag = if empty(details.get("vlan")) || empty(Some(tag)) {
        Value::Null
    } else {
        tag.clone()
    };
    tmp.insert("vlan_tag".into(), vlan_tag);
    let gateways: Vec<String> = ["inet", "inet6"]
        .iter()
        .filter_map(|family| {
            ferrowall_model::routing::get_interface_gateway(ctx, &identifier, family)
        })
        .filter(|gateway| !crate::php::empty_text(gateway))
        .collect();
    tmp.insert("gateways".into(), json!(gateways));
    Value::Object(tmp)
}

/// `link_type` and `link_typev6` (26.7.10): each family's type, `static` for an address,
/// `none` for nothing.
fn link_type(tmp: &mut Map<String, Value>, config: &Value) {
    for (key, field) in [("link_type", "ipaddr"), ("link_typev6", "ipaddrv6")] {
        let stored = text(config.get(field));
        let link = if crate::php::empty_text(&stored) {
            "none".to_string()
        } else if stored.parse::<std::net::IpAddr>().is_ok() {
            "static".to_string()
        } else {
            stored
        };
        tmp.insert(key.into(), json!(link));
    }
}

/// "parse IP configuration": each address as `ip/bits`, a CARP one with its state.
fn addresses(tmp: &mut Map<String, Value>, details: &Value) {
    tmp.shift_remove("ipv4");
    tmp.shift_remove("ipv6");
    for family in ["ipv4", "ipv6"] {
        for ip in details[family].as_array().into_iter().flatten() {
            if empty(ip.get("ipaddr")) {
                continue;
            }
            let mut entry = Map::new();
            entry.insert(
                "ipaddr".into(),
                json!(format!(
                    "{}/{}",
                    text(ip.get("ipaddr")),
                    text(ip.get("subnetbits"))
                )),
            );
            if !empty(ip.get("vhid")) {
                let vhid = ip["vhid"].clone();
                entry.insert("vhid".into(), vhid.clone());
                // `foreach ($details['carp'] as $carp)`: a list, or entries keyed by vhid.
                let carps: Vec<&Value> = match &details["carp"] {
                    Value::Array(list) => list.iter().collect(),
                    Value::Object(entries) => entries.values().collect(),
                    _ => Vec::new(),
                };
                for carp in carps {
                    if text(carp.get("vhid")) == text(Some(&vhid)) {
                        for key in ["status", "advbase", "advskew", "peer", "peer6"] {
                            entry.insert(key.into(), carp.get(key).cloned().unwrap_or(Value::Null));
                        }
                    }
                }
            }
            let list = tmp.entry(family).or_insert_with(|| json!([]));
            if let Some(list) = list.as_array_mut() {
                list.push(Value::Object(entry));
            }
        }
    }
}

/// `interfacesInfoAction($details)`: the devices as a grid.
async fn interfaces_info(call: Call) -> Reply {
    let detailed = param(&call, 0).is_some_and(|details| !crate::php::empty_text(&details));
    ModelController::run(call, move |state, call| {
        let result = parse_if_info(state, call, None, detailed)?;
        let fields = [
            "status",
            "description",
            "device",
            "link_type",
            "ipv4",
            "ipv6",
            "gateways",
            "vlan_tag",
            "routes",
        ];
        Ok(search_recordset_base(
            &call.post,
            &Value::Array(result),
            Some(&fields),
            None,
            None,
        ))
    })
    .await
}

/// `getInterfaceAction($if)`: one device in detail, each value with its label.
async fn get_interface(call: Call) -> Reply {
    let device = param(&call, 0).filter(|device| !device.is_empty());
    ModelController::run(call, move |state, call| {
        let Some(device) = device else {
            return Ok(json!({ "message": "failed" }));
        };
        let mut info = match parse_if_info(state, call, Some(&device), true)?
            .into_iter()
            .next()
        {
            Some(Value::Object(info)) if !info.is_empty() => info,
            _ => return Ok(json!({ "message": "failed" })),
        };
        vendor(call, &mut info);
        // "move statistics one level up"
        if let Some(Value::Object(mut stats)) = info.shift_remove("statistics") {
            stats.shift_remove("flags");
            info.extend(stats);
        }
        info.shift_remove("config");
        info.shift_remove("carp");
        let labelled: Map<String, Value> = info
            .into_iter()
            .map(|(key, value)| {
                let label = TRANSLATIONS
                    .iter()
                    .find(|(name, _)| *name == key)
                    .map_or(key.clone(), |(_, label)| {
                        call.catalog.gettext(label).to_string()
                    });
                (key, json!({ "value": value, "translation": label }))
            })
            .collect();
        Ok(json!({ "message": labelled }))
    })
    .await
}

/// The MAC address with its vendor from `interface list macdb`, by its first three octets.
fn vendor(call: &Call, info: &mut Map<String, Value>) {
    let mac = text(info.get("macaddr"));
    if crate::php::empty_text(&mac) {
        return;
    }
    let macs = decoded(&call.configd(), "interface list macdb");
    let prefix: String = mac
        .replace(':', "")
        .chars()
        .take(6)
        .collect::<String>()
        .to_ascii_uppercase();
    if let Some(name) = macs.get(&prefix) {
        info.insert(
            "macaddr".into(),
            json!(format!("{mac} - {}", text(Some(name)))),
        );
    }
}

/// `reloadInterfaceAction($identifier)`: configd's own answer to the reconfigure.
async fn reload_interface(call: Call) -> Reply {
    let identifier = param(&call, 0).filter(|identifier| !identifier.is_empty());
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({ "message": "failed" }));
    }
    ModelController::run(call, move |state, _| {
        let Some(identifier) = identifier else {
            return Ok(json!({ "message": "failed" }));
        };
        let answer = state
            .configd
            .configd_run(&configdp("interface reconfigure", &[&identifier]))
            .unwrap_or_default();
        Ok(json!({ "message": answer }))
    })
    .await
}

/// `exportAction()`: every device in detail, `json_encode()`d. PHP echoes it before the
/// response's own headers go out, so its attachment headers are lost and the page gets it
/// as `text/html`; ferrowall answers the same.
async fn export(call: Call) -> Reply {
    let state = std::sync::Arc::clone(&call.state);
    let encoded = tokio::task::spawn_blocking(move || {
        parse_if_info(&state, &call, None, true)
            .map(|info| php_json_encode(&Value::Array(info), false))
    })
    .await;
    match encoded {
        Ok(Ok(text)) => Reply::Text(StatusCode::OK, text),
        _ => Reply::Text(StatusCode::INTERNAL_SERVER_ERROR, String::new()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Map};

    /// 26.7.11's ifconfig answer keys a device's CARP entries by vhid (an object, which
    /// PHP's `foreach ($details['carp'] as $carp)` walks the same as a list); a CARP address
    /// takes its entry's state either way.
    #[test]
    fn a_carp_address_takes_its_state_from_entries_keyed_by_vhid() {
        let carp = json!({"status": "MASTER", "vhid": "1", "advbase": "1", "advskew": "0",
            "peer": "224.0.0.18", "peer6": "ff02::12"});
        let expected = json!([{"ipaddr": "10.0.2.241/24", "vhid": "1", "status": "MASTER",
            "advbase": "1", "advskew": "0", "peer": "224.0.0.18", "peer6": "ff02::12"}]);
        for carps in [json!({"1": carp}), json!([carp])] {
            let details = json!({
                "ipv4": [{"ipaddr": "10.0.2.241", "subnetbits": 24, "tunnel": false, "vhid": "1"}],
                "carp": carps,
            });
            let mut tmp = Map::new();
            super::addresses(&mut tmp, &details);
            assert_eq!(tmp["ipv4"], expected, "{carps}");
        }
    }
}
