//! The `interfaces.inc`, `util.inc` and `config.inc` functions the interface pages call that
//! only read or change `$config` (and, for `is_ipaddr_configured()`, ifconfig's details as
//! `interface list ifconfig` answers them). Each works on the legacy array view of the
//! config ([`crate::legacy_config::to_array`]) as the PHP does, so its answers are PHP's,
//! odd ones included.

use serde_json::{Map, Value};

use crate::legacy_config::{from_array, to_array};
use crate::{Document, Node};

/// `$config[$name]` (`config_read_array($name)`): the section as an array, empty when the
/// config has none.
pub fn config_section(doc: &Document, name: &str) -> Value {
    doc.root
        .child(name)
        .map_or_else(|| Value::Object(Map::new()), to_array)
}

/// Puts `$config[$name] = $value` back into the document, where the section was.
pub fn set_config_section(doc: &mut Document, name: &str, value: &Value) {
    let built = Node::Element(from_array(name, value));
    let at = doc
        .root
        .children
        .iter()
        .position(|node| matches!(node, Node::Element(element) if element.name == name));
    match at {
        Some(at) => doc.root.children[at] = built,
        None => doc.root.children.push(built),
    }
}

/// PHP's `empty()` of an array entry: missing, null, `""`, `"0"`, `0`, `false` or `[]`.
fn empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null | Value::Bool(false)) => true,
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(entries)) => entries.is_empty(),
        Some(Value::Bool(true)) => false,
    }
}

/// PHP's `isset()` of an array entry: there and not null.
fn isset(value: Option<&Value>) -> bool {
    !matches!(value, None | Some(Value::Null))
}

/// `(string)` of an array entry.
fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(true)) => "1".into(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// `$array[$key]` for writing: an empty string or null becomes an array first, as PHP's
/// assignment to an unset entry makes one. (A non-empty string is left to PHP's fatal
/// error; ferrowall answers an empty array instead of stopping.)
fn slot<'a>(value: &'a mut Value, key: &str) -> &'a mut Value {
    if !value.is_object() {
        *value = Value::Object(Map::new());
    }
    match value {
        Value::Object(entries) => entries.entry(key).or_insert(Value::Null),
        _ => unreachable!("made an object above"),
    }
}

/// An array's values, as `foreach` walks a list or a keyed array.
fn values(value: Option<&Value>) -> Vec<&Value> {
    match value {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(entries)) => entries.values().collect(),
        _ => Vec::new(),
    }
}

/// `get_real_interface($interface, $family)` (util.inc) for `all`, `inet` and `inet6`:
/// the device, `<interface>_stf` for a 6rd or 6to4 interface's IPv6, the name itself for an
/// interface the config lacks.
pub fn get_real_interface(doc: &Document, interface: &str, family: &str) -> String {
    let devices = get_real_interfaces(doc, interface);
    if family == "inet6" {
        devices.last().cloned().unwrap_or_default()
    } else {
        devices.first().cloned().unwrap_or_default()
    }
}

/// `get_real_interface($interface, 'both')`: the IPv4 device, then the IPv6 one when it
/// differs.
pub fn get_real_interfaces(doc: &Document, interface: &str) -> Vec<String> {
    let interfaces = config_section(doc, "interfaces");
    let Some(iface) = interfaces
        .get(interface)
        .filter(|iface| !empty(Some(iface)))
    else {
        return vec![interface.to_string()];
    };
    let mut devices = vec![text(iface.get("if"))];
    if matches!(text(iface.get("ipaddrv6")).as_str(), "6rd" | "6to4") {
        devices.push(format!("{interface}_stf"));
    }
    devices
}

/// `interfaces_virtual_patterns()` (interfaces.lib.inc): device names a physical interface
/// never has.
const VIRTUAL_PATTERNS: &[&str] = &[
    "_stf", "_vlan", "_wlan", "bridge", "carp", "enc", "gif", "gre", "ipfw", "ipsec", "l2tp",
    "lagg", "lo", "ng", "ovpnc", "ovpns", "pflog", "pfsync", "plip", "ppp", "pppoe", "pptp",
    "qinq", "tap", "tun", "vlan", "vxlan", "wg",
];

/// `get_interface_list()`: the physical devices (not a virtual name split at its digits,
/// not a radio in `wlan`), each `up`, its first IPv4 address and its MAC, from ifconfig's
/// `details` (`interface list ifconfig`), whose order and flags are `ifconfig -l`'s and
/// `-lu`'s.
pub fn get_interface_list(details: &Value, wlan: &[String]) -> Map<String, Value> {
    let mut list = Map::new();
    for (device, data) in details.as_object().into_iter().flatten() {
        // `preg_split('/\d+/', $ifname)` against the patterns: an empty part never matches.
        let virtual_ = device
            .split(|c: char| c.is_ascii_digit())
            .any(|part| VIRTUAL_PATTERNS.contains(&part));
        if virtual_ || wlan.contains(device) {
            continue;
        }
        let up = values(data.get("flags"))
            .iter()
            .any(|flag| flag.as_str() == Some("up"));
        let ipaddr = data
            .get("ipv4")
            .and_then(|addresses| addresses.get(0))
            .and_then(|first| first.get("ipaddr"))
            .filter(|address| !empty(Some(address)))
            .cloned()
            .unwrap_or(Value::Null);
        let mac = data
            .get("macaddr")
            .filter(|mac| !empty(Some(mac)))
            .cloned()
            .unwrap_or(Value::Null);
        let entry = serde_json::json!({"up": up, "ipaddr": ipaddr, "mac": mac, "descr": ""});
        list.insert(device.clone(), entry);
    }
    list
}

/// `interface_get_wireless_base($wlif)`: the radio a `_wlan` clone is made on.
pub fn interface_get_wireless_base(device: &str) -> String {
    if !device.contains("_wlan") {
        return device.to_string();
    }
    let at = device
        .to_ascii_lowercase()
        .find("_wlan")
        .unwrap_or(device.len());
    device[..at].to_string()
}

/// `legacy_config_get_interfaces($filters)` with no filter or `['virtual' => false]`:
/// each interface with `descr` (its name upper-cased when empty), `ipaddr`, `ipaddrv6` and
/// `if` (null when empty), by description in natural order.
pub fn legacy_config_get_interfaces(doc: &Document, virtual_: Option<bool>) -> Map<String, Value> {
    interfaces_where(doc, |iface| {
        virtual_.is_none_or(|wanted| {
            // `$field_value != $filter_value`, with false for a missing field
            let field = iface
                .get("virtual")
                .is_some_and(|value| !empty(Some(value)));
            field == wanted
        })
    })
}

/// `legacy_config_get_interfaces(['enable' => true])`: as [`legacy_config_get_interfaces`],
/// only the interfaces with an `<enable>` (any value: the filter takes a set `enable` as
/// true).
pub fn legacy_config_get_enabled_interfaces(doc: &Document) -> Map<String, Value> {
    interfaces_where(doc, |iface| iface.get("enable").is_some())
}

fn interfaces_where(doc: &Document, keep: impl Fn(&Value) -> bool) -> Map<String, Value> {
    let section = config_section(doc, "interfaces");
    let mut found: Vec<(String, Value)> = Vec::new();
    for (name, iface) in section.as_object().into_iter().flatten() {
        // "undo stupid listtags() turning our item into a new array"
        let mut iface = match iface {
            Value::Array(items) => items.first().cloned().unwrap_or(Value::Null),
            other => other.clone(),
        };
        if !keep(&iface) {
            continue;
        }
        if empty(Some(&iface)) {
            continue;
        }
        let Some(entries) = iface.as_object_mut() else {
            continue;
        };
        let descr = if empty(entries.get("descr")) {
            Value::String(name.to_uppercase())
        } else {
            entries["descr"].clone()
        };
        entries.insert("descr".into(), descr);
        for key in ["ipaddrv6", "ipaddr", "if"] {
            if empty(entries.get(key)) {
                entries.insert(key.into(), Value::Null);
            }
        }
        found.push((name.clone(), iface));
    }
    found.sort_by(|(_, a), (_, b)| {
        crate::php::strnatcmp(&text(a.get("descr")), &text(b.get("descr")))
    });
    found.into_iter().collect()
}

/// `interface_ppps_capable($ifcfg, $ppps)`: whether a PPP link uses the interface's device.
pub fn interface_ppps_capable(ifcfg: &Value, ppps: &Value) -> bool {
    if empty(Some(ifcfg)) || empty(Some(ppps)) {
        return false;
    }
    let device = text(ifcfg.get("if"));
    values(Some(ppps))
        .into_iter()
        .any(|ppp| text(ppp.get("if")) == device)
}

/// `interface_dhcpv6_id($interface)`: the interface's position in `<interfaces>`, `""` when
/// it isn't there.
pub fn interface_dhcpv6_id(doc: &Document, interface: &str) -> String {
    config_section(doc, "interfaces")
        .as_object()
        .and_then(|entries| entries.keys().position(|key| key == interface))
        .map(|at| at.to_string())
        .unwrap_or_default()
}

/// `link_interface_to_track6($wanif)`: the enabled interfaces that track or take an
/// identity association from an enabled, IPv6-configured `$wanif`.
pub fn link_interface_to_track6(doc: &Document, wanif: &str) -> Map<String, Value> {
    let mut list = Map::new();
    if wanif.is_empty() || wanif == "0" {
        return list;
    }
    let interfaces = config_section(doc, "interfaces");
    let wancfg = interfaces.get(wanif);
    if !isset(wancfg.and_then(|cfg| cfg.get("enable")))
        || empty(wancfg.and_then(|cfg| cfg.get("ipaddrv6")))
    {
        return list;
    }
    for (lanif, lancfg) in legacy_config_get_interfaces(doc, Some(false)) {
        if !isset(lancfg.get("enable")) || empty(lancfg.get("ipaddrv6")) {
            continue;
        }
        let mode = text(lancfg.get("ipaddrv6"));
        if matches!(mode.as_str(), "idassoc6" | "track6")
            && text(lancfg.get("track6-interface")) == wanif
        {
            list.insert(lanif, lancfg);
        }
    }
    list
}

/// `is_ipaddr_configured($ipaddr, $ignore_if)`: whether a device other than `$ignore_if`'s
/// has the address (`get_configured_ip_addresses()` over ifconfig's `details`, a link-local
/// address with its `%device` scope).
pub fn is_ipaddr_configured(
    doc: &Document,
    details: &Value,
    address: &str,
    ignore_if: &str,
) -> bool {
    let ignored = get_real_interface(doc, ignore_if, "all");
    let mut owners: Map<String, Value> = Map::new();
    for (device, info) in details.as_object().into_iter().flatten() {
        for family in ["ipv4", "ipv6"] {
            for entry in values(info.get(family)) {
                if empty(entry.get("ipaddr")) {
                    continue;
                }
                let scope = if empty(entry.get("link-local")) {
                    String::new()
                } else {
                    format!("%{device}")
                };
                owners.insert(
                    format!("{}{scope}", text(entry.get("ipaddr"))),
                    Value::String(device.clone()),
                );
            }
        }
    }
    let owner = owners.get(address);
    !(empty(owner) || text(owner) == ignored)
}

/// `interface_parent_devices($device)`: a VLAN's parent, a bridge's members' devices, or a
/// LAGG's members.
pub fn interface_parent_devices(doc: &Document, device: &str) -> Vec<String> {
    let first = |section: &str, list: &str, key: &str| -> Option<Value> {
        let items = config_section(doc, section);
        values(items.get(list))
            .into_iter()
            .find(|item| text(item.get(key)) == device)
            .cloned()
    };
    if device.contains("vlan") || device.contains("qinq") {
        first("vlans", "vlan", "vlanif")
            .map(|vlan| vec![text(vlan.get("if"))])
            .unwrap_or_default()
    } else if device.contains("bridge") {
        first("bridges", "bridged", "bridgeif")
            .map(|bridge| {
                text(bridge.get("members"))
                    .split(',')
                    .map(|member| get_real_interface(doc, member, "all"))
                    .collect()
            })
            .unwrap_or_default()
    } else if device.contains("lagg") {
        first("laggs", "lagg", "laggif")
            .map(|lagg| {
                text(lagg.get("members"))
                    .split(',')
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    }
}

/// `get_configured_interface_with_descr()`: the enabled interfaces' descriptions.
pub fn get_configured_interface_with_descr(doc: &Document) -> Map<String, Value> {
    legacy_config_get_interfaces(doc, Some(false))
        .into_iter()
        .filter(|(_, iface)| isset(iface.get("enable")))
        .map(|(name, iface)| (name, iface["descr"].clone()))
        .collect()
}

/// `convert_friendly_interface_to_friendly_descr($interface)`. A name matched by its
/// description answers `$ifcfg['ifdescr']`, which no interface has: null, as on 26.7.
pub fn convert_friendly_interface_to_friendly_descr(
    doc: &Document,
    interface: &str,
) -> Option<String> {
    let fixed = match interface {
        "l2tp" => "L2TP",
        "pptp" => "PPTP",
        "pppoe" => "PPPoE",
        "openvpn" => "OpenVPN",
        "enc0" | "ipsec" | "IPsec" => "IPsec",
        _ => "",
    };
    if !fixed.is_empty() {
        return Some(fixed.to_string());
    }
    let interfaces = config_section(doc, "interfaces");
    if let Some(iface) = interfaces.get(interface).filter(|iface| isset(Some(iface))) {
        return Some(if empty(iface.get("descr")) {
            interface.to_uppercase()
        } else {
            text(iface.get("descr"))
        });
    }
    if interface.contains("_vip") {
        let vips = config_section(doc, "virtualip");
        for vip in values(vips.get("vip")) {
            let name = format!(
                "{}_vip{}",
                text(vip.get("interface")),
                text(vip.get("vhid"))
            );
            if text(vip.get("mode")) == "carp" && name == interface {
                return Some(format!(
                    "{} ({})",
                    text(vip.get("descr")),
                    text(vip.get("subnet"))
                ));
            }
        }
    } else {
        for (name, iface) in legacy_config_get_interfaces(doc, Some(false)) {
            if name == interface || text(iface.get("descr")) == interface {
                return None;
            }
        }
    }
    Some(interface.to_string())
}

/// The wireless settings a radio's clones share.
const SHARED_SETTINGS: &[&str] = &[
    "channel",
    "diversity",
    "protmode",
    "regcountry",
    "regdomain",
    "reglocation",
    "rxantenna",
    "standard",
    "turbo",
    "txantenna",
    "txpower",
];

/// `interface_sync_wireless_clones(&$ifcfg, $sync_changes)`: reading, the settings the
/// interface's radio shares (from a sibling clone that has a `standard`, then the radio's
/// `<wireless><interfaces>` entry) and its clone's mode into `ifcfg`; syncing, `ifcfg`'s
/// into the siblings, that entry and the clone, written back to the document.
pub fn interface_sync_wireless_clones(doc: &mut Document, ifcfg: &mut Value, sync_changes: bool) {
    let mut interfaces = config_section(doc, "interfaces");
    let mut wireless = config_section(doc, "wireless");
    let device = text(ifcfg.get("if"));
    let base = interface_get_wireless_base(&device);
    for name in legacy_config_get_interfaces(doc, Some(false)).keys() {
        let other = text(interfaces.get(name).and_then(|cfg| cfg.get("if")));
        if base != interface_get_wireless_base(&other) || device == other {
            continue;
        }
        let has_standard = isset(
            interfaces
                .get(name)
                .and_then(|cfg| cfg.get("wireless"))
                .and_then(|settings| settings.get("standard")),
        );
        if !has_standard && !sync_changes {
            continue;
        }
        let sibling = slot(&mut interfaces, name);
        if sync_changes {
            share(ifcfg, sibling);
        } else {
            take(ifcfg, sibling);
            break;
        }
    }
    let entry_set = !empty(
        wireless
            .get("interfaces")
            .and_then(|radios| radios.get(base.as_str())),
    );
    if entry_set {
        let radio = slot(slot(&mut wireless, "interfaces"), &base);
        if sync_changes {
            for setting in SHARED_SETTINGS {
                copy_setting(ifcfg.get("wireless"), radio, setting);
            }
        } else {
            for setting in SHARED_SETTINGS {
                if isset(radio.get(*setting)) {
                    *slot(slot(ifcfg, "wireless"), setting) = radio[*setting].clone();
                }
            }
        }
    }
    if device.contains("_wlan") && !empty(wireless.get("clone")) {
        if let Some(clone) = clone_named(&mut wireless, &device) {
            if sync_changes {
                *slot(clone, "mode") = ifcfg
                    .get("wireless")
                    .and_then(|settings| settings.get("mode"))
                    .cloned()
                    .unwrap_or(Value::Null);
            } else {
                *slot(slot(ifcfg, "wireless"), "mode") =
                    clone.get("mode").cloned().unwrap_or(Value::Null);
            }
        }
    }
    if sync_changes {
        set_config_section(doc, "interfaces", &interfaces);
        set_config_section(doc, "wireless", &wireless);
    }
}

/// Syncing: the sibling's shared settings become `ifcfg`'s, removed where `ifcfg` has none.
fn share(ifcfg: &Value, sibling: &mut Value) {
    for setting in SHARED_SETTINGS {
        let mine = ifcfg
            .get("wireless")
            .and_then(|settings| settings.get(*setting));
        if isset(mine) {
            *slot(slot(sibling, "wireless"), setting) = mine.cloned().unwrap_or(Value::Null);
        } else if let Some(settings) = sibling.get_mut("wireless").and_then(Value::as_object_mut) {
            settings.shift_remove(*setting);
        }
    }
}

/// Reading: `ifcfg`'s shared settings become the sibling's, removed where it has none.
fn take(ifcfg: &mut Value, sibling: &Value) {
    for setting in SHARED_SETTINGS {
        let theirs = sibling
            .get("wireless")
            .and_then(|settings| settings.get(*setting));
        if isset(theirs) {
            *slot(slot(ifcfg, "wireless"), setting) = theirs.cloned().unwrap_or(Value::Null);
        } else if let Some(settings) = ifcfg.get_mut("wireless").and_then(Value::as_object_mut) {
            settings.shift_remove(*setting);
        }
    }
}

/// Syncing into the radio's shared entry: set where `ifcfg` has the setting, removed where
/// it hasn't.
fn copy_setting(from: Option<&Value>, radio: &mut Value, setting: &str) {
    let mine = from.and_then(|settings| settings.get(setting));
    if isset(mine) {
        *slot(radio, setting) = mine.cloned().unwrap_or(Value::Null);
    } else if let Some(entries) = radio.as_object_mut() {
        entries.shift_remove(setting);
    }
}

fn clone_named<'a>(wireless: &'a mut Value, device: &str) -> Option<&'a mut Value> {
    match wireless.get_mut("clone")? {
        Value::Array(items) => items
            .iter_mut()
            .find(|clone| text(clone.get("cloneif")) == device),
        Value::Object(entries) => entries
            .values_mut()
            .find(|clone| text(clone.get("cloneif")) == device),
        _ => None,
    }
}
