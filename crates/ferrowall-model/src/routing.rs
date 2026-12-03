//! `Routing/Gateways.php`'s gateways as the system has them (`getGateways()`): the loopbacks,
//! each configured gateway (the MVC items, else the legacy ones), and a dynamic gateway for
//! each enabled interface and family where Autoconf found a router (or the interface is its
//! own gateway), ordered by priority (`newKey()`, `krsort()`), the defunct ones last; and
//! `gatewaysIndexedByName()` over them.

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::fields::Context;
use crate::{Document, Element};

/// `GatewayField::getDpingerDefaults()`.
const DPINGER_DEFAULTS: [(&str, &str); 8] = [
    ("data_length", "1"),
    ("interval", "1"),
    ("latencyhigh", "500"),
    ("latencylow", "200"),
    ("loss_interval", "4"),
    ("losshigh", "20"),
    ("losslow", "10"),
    ("time_period", "60"),
];

/// dpinger's default for a monitor setting (`getDpingerDefaults()`), empty for another.
pub(crate) fn dpinger_default(property: &str) -> &'static str {
    DPINGER_DEFAULTS
        .iter()
        .find(|(name, _)| *name == property)
        .map_or("", |(_, value)| value)
}

/// `gatewaysIndexedByName($disabled, $localhost, $inactive)`'s arguments.
#[derive(Debug, Clone, Copy, Default)]
pub struct Included {
    pub disabled: bool,
    pub localhost: bool,
    pub inactive: bool,
}

pub(crate) type Record = Map<String, Value>;

fn empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null | Value::Bool(false)) => true,
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(fields)) => fields.is_empty(),
        Some(Value::Bool(true)) => false,
    }
}

fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        _ => String::new(),
    }
}

fn is_ip(text: &str) -> bool {
    text.parse::<std::net::IpAddr>().is_ok()
}

fn child_text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// The configured interfaces (`<interfaces>`), each with its settings as text.
fn interfaces(doc: &Document) -> Vec<(String, Element)> {
    doc.root
        .child("interfaces")
        .into_iter()
        .flat_map(Element::elements)
        .map(|iface| (iface.name.clone(), iface.clone()))
        .collect()
}

/// `Util::getRealInterface($interface, $family)`: the device, `<if>_stf` for a 6rd or
/// 6to4 interface's IPv6; none for an interface not configured.
fn real_interface(doc: &Document, interface: &str, family: &str) -> Option<String> {
    let iface = doc.root.child("interfaces")?.child(interface)?;
    let device = child_text(iface, "if");
    let ipv6 = matches!(child_text(iface, "ipaddrv6").as_str(), "6rd" | "6to4");
    Some(if family == "inet6" && ipv6 {
        format!("{interface}_stf")
    } else {
        device
    })
}

/// `convertType($ipproto, $ifcfg)`.
fn convert_type(family: &str, iface: &Element) -> Option<String> {
    let device = child_text(iface, "if");
    if !device.is_empty() {
        let v6 = family == "inet6";
        if device.starts_with("ovpnc") {
            return Some(if v6 { "VPNv6" } else { "VPNv4" }.into());
        }
        if device.starts_with("gif") || device.starts_with("gre") {
            return Some(if v6 { "TUNNELv6" } else { "TUNNELv4" }.into());
        }
    }
    let address = child_text(
        iface,
        if family == "inet" {
            "ipaddr"
        } else {
            "ipaddrv6"
        },
    );
    (!address.is_empty() && address != "0" && !is_ip(&address)).then_some(address)
}

/// `Autoconf::getRouter($if, $ipproto)`; an empty file offers none (`$router != null`).
fn router(tmp: &Path, device: &str, family: &str) -> Option<String> {
    crate::autoconf::get(tmp, device, "router", family).filter(|found| !found.is_empty())
}

/// `gatewayIterator()`: the MVC gateways as records (each setting, its `current_` value
/// after the monitor's ones, then the uuid); else the legacy `<gateway_item>`s.
pub fn gateway_iterator(ctx: &Context) -> Vec<Record> {
    let content = ctx
        .models
        .node_content(r"OPNsense\Routing\Gateways", ctx)
        .ok()
        .flatten()
        .unwrap_or(Value::Null);
    let items = content["gateway_item"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    if !items.is_empty() {
        return items
            .into_iter()
            .map(|(uuid, item)| {
                let mut record = Record::new();
                // `iterateItems()`: the stored values, not getNodes()' `%` descriptions.
                for (key, value) in item
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(key, _)| !key.starts_with('%'))
                {
                    let value = text(Some(value));
                    record.insert(key.clone(), json!(value));
                    if let Some((_, default)) =
                        DPINGER_DEFAULTS.iter().find(|(name, _)| name == key)
                    {
                        let current = if value.is_empty() || value == "0" {
                            (*default).to_string()
                        } else {
                            value.clone()
                        };
                        record.insert(format!("current_{key}"), json!(current));
                    }
                }
                record.insert("uuid".into(), json!(uuid));
                record
            })
            .collect();
    }
    let Some(gateways) = ctx.document.root.child("gateways") else {
        return Vec::new();
    };
    gateways
        .children_named("gateway_item")
        .filter(|gateway| gateway.elements().next().is_some())
        .map(|gateway| {
            let mut record = Record::new();
            for node in gateway.elements() {
                record.insert(node.name.clone(), json!(node.text()));
            }
            // "impute possible missing values"
            for (key, default) in [
                ("priority", json!(255)),
                ("ipprotocol", json!("inet")),
                ("monitor_disable", json!("0")),
                ("monitor_noroute", json!("0")),
            ] {
                if empty(record.get(key)) {
                    record.insert(key.into(), default);
                }
            }
            for (key, default) in DPINGER_DEFAULTS {
                if empty(record.get(key)) {
                    record.insert(key.into(), json!(""));
                    record.insert(format!("current_{key}"), json!(default));
                } else {
                    let own = record[key].clone();
                    record.insert(format!("current_{key}"), own);
                }
            }
            record.insert("uuid".into(), json!(""));
            record
        })
        .collect()
}

/// `newKey($prio, $is_default)`'s order as a number (`krsort` compares the keys as numbers):
/// default first, then priority, then the order added.
fn key(priority: &Value, is_default: bool, sequence: &mut u64) -> u64 {
    let priority = match priority {
        Value::Number(number) => number.as_i64().unwrap_or(0),
        other => text(Some(other))
            .trim()
            .parse::<f64>()
            .map_or(0, |value| value as i64),
    }
    .min(255);
    let place = u64::try_from(256 - priority).unwrap_or(0) % 10_000;
    let key = u64::from(is_default) * 100_000_000_000_000 + place * 10_000_000_000 + *sequence;
    *sequence += 1;
    key
}

/// `getGateways()`'s state as it goes: the gateways by `newKey()`, the names taken, and
/// the dynamic gateways each interface's own may yet take (`$dynamic_gw`).
#[derive(Default)]
struct Collected {
    sequence: u64,
    keyed: Vec<(u64, Record)>,
    reserved: Vec<String>,
    dynamic: Vec<(String, Vec<Record>)>,
}

impl Collected {
    /// `$this->cached_gateways[$this->newKey($prio, $is_default)] = $gw`.
    fn push(&mut self, gateway: Record) {
        let priority = gateway.get("priority").cloned().unwrap_or(Value::Null);
        let at = key(
            &priority,
            !empty(gateway.get("defaultgw")),
            &mut self.sequence,
        );
        self.keyed.push((at, gateway));
    }

    /// `$dynamic_gw[$interface][] = $gw`.
    fn defer(&mut self, interface: &str, gateway: Record) {
        match self.dynamic.iter_mut().find(|(name, _)| name == interface) {
            Some((_, list)) => list.push(gateway),
            None => self.dynamic.push((interface.to_string(), vec![gateway])),
        }
    }

    /// A deferred gateway of the interface for `family`, taken (`unset()`).
    fn take(&mut self, interface: &str, family: &str) -> Option<Record> {
        let (_, list) = self
            .dynamic
            .iter_mut()
            .find(|(name, _)| name == interface)?;
        let at = list
            .iter()
            .position(|gw| text(gw.get("ipprotocol")) == family)?;
        Some(list.remove(at))
    }
}

fn record(fields: Vec<(&str, Value)>) -> Record {
    fields
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

/// "add loopback, lowest priority".
fn loopbacks(collected: &mut Collected) {
    for (name, family, gateway) in [("Null4", "inet", "127.0.0.1"), ("Null6", "inet6", "::1")] {
        collected.push(record(vec![
            ("name", json!(name)),
            ("if", json!("lo0")),
            ("interface", json!("loopback")),
            ("ipprotocol", json!(family)),
            ("gateway", json!(gateway)),
            ("priority", json!(255)),
            ("is_loopback", json!(true)),
        ]));
    }
}

/// "iterate configured gateways": a static one is kept, a dynamic one deferred to its
/// interface.
fn configured_gateways(collected: &mut Collected, ctx: &Context) {
    for (attribute, mut gw) in gateway_iterator(ctx).into_iter().enumerate() {
        let name = text(gw.get("name"));
        if collected.reserved.contains(&name) {
            crate::syslog::log(
                crate::syslog::Facility::User,
                crate::syslog::Severity::Warning,
                "opnsense",
                &format!("Gateway: duplicated entry \"{name}\" in config.xml needs manual removal"),
            );
        }
        collected.reserved.push(name);
        let interface = text(gw.get("interface"));
        let family = text(gw.get("ipprotocol"));
        gw.insert(
            "if".into(),
            real_interface(ctx.document, &interface, &family)
                .map_or(Value::Null, |device| json!(device)),
        );
        gw.insert("attribute".into(), json!(attribute));
        if is_ip(&text(gw.get("gateway"))) {
            if empty(gw.get("monitor_disable")) && empty(gw.get("monitor")) {
                let address = gw["gateway"].clone();
                gw.insert("monitor".into(), address);
            }
            collected.push(gw);
        } else {
            gw.insert("dynamic".into(), json!(true));
            collected.defer(&interface, gw);
        }
    }
}

/// The dynamic gateway an interface has for `family` by default ("when not set in
/// gateway_item").
fn interface_default(ctx: &Context, ifname: &str, iface: &Element, family: &str) -> Record {
    let own = child_text(iface, "descr");
    let descr = if crate::php::empty(&own) {
        ifname.to_string()
    } else {
        own
    };
    let device = real_interface(ctx.document, ifname, family).unwrap_or_default();
    let ctype = convert_type(family, iface).unwrap_or_else(|| "GW".into());
    let name = format!("{descr}_{ctype}").to_uppercase();
    let tunnel = ["gre", "gif", "ovpn", "wg", "ipsec"]
        .iter()
        .any(|prefix| device.starts_with(prefix));
    record(vec![
        ("interface", json!(ifname)),
        ("weight", json!("1")),
        ("ipprotocol", json!(family)),
        ("name", json!(name)),
        ("descr", json!(format!("Interface {name} Gateway"))),
        ("monitor_disable", json!("1")),
        ("monitor_noroute", json!("0")),
        ("gateway_interface", json!(false)),
        ("if", json!(device)),
        ("dynamic", json!(true)),
        ("virtual", json!(true)),
        ("priority", json!(if tunnel { 255 } else { 254 })),
    ])
}

/// "add dynamic gateways": for each enabled interface and family, its configured dynamic
/// gateway (else its default) with Autoconf's router, or bound to the interface alone, or
/// an IPv6 one still waiting for a router; a configured one otherwise stays deferred.
fn dynamic_gateways(collected: &mut Collected, ctx: &Context) {
    for (ifname, iface) in interfaces(ctx.document) {
        if child_text(&iface, "virtual") == "1" || crate::php::empty(&child_text(&iface, "enable"))
        {
            continue;
        }
        for family in ["inet", "inet6"] {
            let mut conf = collected
                .take(&ifname, family)
                .unwrap_or_else(|| interface_default(ctx, &ifname, &iface, family));
            let device = real_interface(ctx.document, &ifname, family).unwrap_or_default();
            let is_virtual = !empty(conf.get("virtual"));
            let ipv6 = iface
                .child("ipaddrv6")
                .map_or_else(|| "none".into(), Element::text);
            if is_virtual && collected.reserved.contains(&text(conf.get("name"))) {
                // "if name is already taken, don't try to add a new (virtual) entry"
            } else if let Some(found) = router(ctx.system.tmp_dir(), &device, family) {
                conf.insert("gateway".into(), json!(found));
                if empty(conf.get("monitor_disable")) && empty(conf.get("monitor")) {
                    let address = conf["gateway"].clone();
                    conf.insert("monitor".into(), address);
                }
                collected.push(conf);
            } else if !crate::php::empty(&child_text(&iface, "gateway_interface"))
                || device.starts_with("ovpnc")
            {
                conf.shift_remove("gateway");
                conf.insert("gateway_interface".into(), json!(true));
                collected.push(conf);
            } else if family == "inet6"
                && matches!(ipv6.as_str(), "6rd" | "6to4" | "dhcp6" | "slaac")
            {
                conf.shift_remove("gateway");
                collected.push(conf);
            } else if !is_virtual {
                collected.defer(&ifname, conf);
            }
        }
    }
}

/// `getGateways()`.
pub fn get_gateways(ctx: &Context) -> Vec<Record> {
    let mut collected = Collected {
        sequence: 1,
        ..Collected::default()
    };
    loopbacks(&mut collected);
    configured_gateways(&mut collected, ctx);
    dynamic_gateways(&mut collected, ctx);
    // "sort by priority"
    collected
        .keyed
        .sort_by_key(|(key, _)| std::cmp::Reverse(*key));
    let mut gateways: Vec<Record> = collected.keyed.into_iter().map(|(_, gw)| gw).collect();
    // "entries left in $dynamic_gw are defunct"
    for (_, list) in collected.dynamic {
        for mut gw in list.into_iter().filter(|gw| !gw.is_empty()) {
            gw.insert("defunct".into(), json!(true));
            gw.shift_remove("gateway");
            gateways.push(gw);
        }
    }
    gateways
}

/// `getInterfaceGateway($interface, $ipproto)`: the address of the first enabled, live,
/// non-loopback gateway of that family bound to the interface.
pub fn get_interface_gateway(ctx: &Context, interface: &str, family: &str) -> Option<String> {
    let empty = |gw: &Record, key: &str| crate::php::empty(&text(gw.get(key)));
    get_gateways(ctx)
        .into_iter()
        .filter(|gw| {
            empty(gw, "disabled")
                && empty(gw, "defunct")
                && text(gw.get("ipprotocol")) == family
                && empty(gw, "is_loopback")
                && !empty(gw, "gateway")
        })
        .find(|gw| !empty(gw, "interface") && text(gw.get("interface")) == interface)
        .map(|gw| text(gw.get("gateway")))
}

/// `gatewaysIndexedByName($disabled, $localhost, $inactive)`.
pub fn gateways_indexed_by_name(ctx: &Context, included: Included) -> Map<String, Value> {
    let mut result = Map::new();
    for gateway in get_gateways(ctx) {
        if !empty(gateway.get("disabled")) && !included.disabled {
            continue;
        }
        let loopback = !empty(gateway.get("is_loopback"));
        if loopback && !included.localhost {
            continue;
        }
        if !loopback && empty(gateway.get("if")) && !included.inactive {
            continue;
        }
        result.insert(text(gateway.get("name")), Value::Object(gateway));
    }
    result
}

/// `getDefaultGW($skip, $ipproto)`: the first gateway of the family, by priority, neither
/// skipped, disabled, defunct, a loopback nor forced down.
pub fn get_default_gw(ctx: &Context, skip: &[String], family: &str) -> Option<Map<String, Value>> {
    get_gateways(ctx).into_iter().find(|gateway| {
        text(gateway.get("ipprotocol")) == family
            && !skip.contains(&text(gateway.get("name")))
            && ["disabled", "defunct", "is_loopback", "force_down"]
                .iter()
                .all(|flag| empty(gateway.get(*flag)))
    })
}
