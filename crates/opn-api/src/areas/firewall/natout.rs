//! Firewall: NAT: Outbound — the legacy `firewall_nat_out.php` and
//! `firewall_nat_out_edit.php` that 26.7 still ships, as a small JSON API.
//!
//! 26.7 keeps two outbound rule sets: the MVC Source NAT rules
//! (`OPNsense/Firewall/Filter/snatrules`, `/ui/firewall/source_nat`) and these
//! legacy rules in `nat/outbound/rule`. Both share `nat/outbound/mode`
//! (`Filter::serializeToConfig` writes `snat_mode` there), and `filter.inc`
//! loads the legacy rules (priority 100) when the mode is `advanced` or
//! `hybrid`. `Firewall\Menu` lists this page as "Firewall: NAT: Outbound"
//! only while legacy rules exist, next to the "Migration assistant".
//!
//! - `GET  /api/firewall/nat_out/get`: the list page (mode, rules, automatic rules, dirty flag).
//! - `POST set_mode {mode}` (Save), `del_rule/<id>` (act=del), `del_rules {rules}` (act=del_x),
//!   `toggle_rules {rules, enabled}` (act=toggle_enable/toggle_disable), `toggle_rule/<id>` (act=toggle),
//!   `move_rule/<id> {rules}` (act=move; an unknown id moves to the end), `apply`.
//! - `GET  get_rule[/<id>][?dup=<id>]`: the edit page's form and option lists.
//! - `POST add_rule {rule, after}`, `set_rule/<id> {rule}`: the edit page's POST with
//!   PHP's validation (`{result: "failed", errors: [...]}` like `$input_errors`).
//!
//! Every change but the bulk toggle marks `natconf` dirty (`/tmp/natconf.dirty`, as
//! `mark_subsystem_dirty`); the bulk toggle marks `filter`, as PHP does. `apply` runs
//! `filter reload` (`filter_configure()`) and clears both.
//!
//! Also the Migration assistant (`MigrationController`, `/ui/firewall/migration`):
//! `count_rules`, `count_outbound`, `download_rules`, `download_outbound`, `flush`, `flush_outbound`.

use std::path::PathBuf;

use axum::response::Response;
use opn_model::{ArrayItem, Document, Element, NodeValue};
use serde_json::{json, Map, Value};

use super::mvc::{self, ok};
use crate::areas::Request;
use crate::App;

const WELL_KNOWN: &str = include_str!("wellknown.json");
pub const MODES: [&str; 4] = ["automatic", "hybrid", "advanced", "disabled"];

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "firewall" {
        return None;
    }
    match request.controller {
        "nat_out" => nat_out(app, request).await,
        "migration" => migration(app, request).await,
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// config helpers

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// PHP `empty()`: missing, "" and "0".
fn empty(value: &str) -> bool {
    value.is_empty() || value == "0"
}

fn rules(doc: &Document) -> Vec<Element> {
    doc.root
        .child("nat")
        .and_then(|n| n.child("outbound"))
        .map(|o| o.children_named("rule").cloned().collect())
        .unwrap_or_default()
}

fn write_rules(doc: &mut Document, rules: Vec<Element>) {
    let outbound = doc.root.child_mut("nat").child_mut("outbound");
    outbound.retain_elements(|e| e.name != "rule");
    for rule in rules {
        *outbound.append_element("rule") = rule;
    }
}

/// `$config['nat']['outbound']['mode']`, `automatic` when unset (the page sets that default).
pub fn mode(doc: &Document) -> String {
    let stored = doc.root.child("nat").and_then(|n| n.child("outbound")).and_then(|o| o.child("mode")).map(Element::text);
    stored.unwrap_or_else(|| "automatic".into())
}

#[cfg(test)]
thread_local! {
    /// Tests keep their dirty markers apart from the other tests' `/tmp/*.dirty`.
    pub static MARKERS: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// `/tmp/<subsystem>.dirty`, the file `mark_subsystem_dirty()` writes.
fn marker(name: &str) -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = MARKERS.with(|cell| cell.borrow().clone()) {
        return dir.join(format!("{name}.dirty"));
    }
    std::env::temp_dir().join(format!("{name}.dirty"))
}

fn mark_dirty(name: &str) {
    let _ = std::fs::write(marker(name), "");
}

/// `config_read_array('interfaces')` with `legacy_config_get_interfaces()` defaults, natural-sorted by descr.
struct Iface {
    key: String,
    descr: String,
    enabled: bool,
    is_virtual: bool,
}

fn ifaces(doc: &Document) -> Vec<Iface> {
    let mut out: Vec<Iface> = mvc::interfaces(doc)
        .into_iter()
        .filter(|(_, node)| node.has_element_child() || !node.text().is_empty())
        .map(|(key, node)| Iface {
            descr: if empty(&text(&node, "descr")) { key.to_uppercase() } else { text(&node, "descr") },
            enabled: node.child("enable").is_some(),
            is_virtual: node.child("virtual").is_some(),
            key,
        })
        .collect();
    out.sort_by(|a, b| mvc::natcmp(&a.descr, &b.descr).then(std::cmp::Ordering::Equal));
    out
}

struct AliasInfo {
    name: String,
    kind: String,
    description: String,
    content: String,
}

fn aliases(doc: &Document) -> Vec<AliasInfo> {
    mvc::all_aliases(&mvc::models_dir(), doc)
        .into_iter()
        .map(|(_, f)| AliasInfo {
            name: f.get("name").cloned().unwrap_or_default(),
            kind: f.get("type").cloned().unwrap_or_default(),
            description: f.get("description").cloned().unwrap_or_default(),
            content: f.get("content").cloned().unwrap_or_default(),
        })
        .filter(|a| !a.name.is_empty())
        .collect()
}

/// `Util::isAlias($name, $valid)`.
fn is_alias(aliases: &[AliasInfo], name: &str, valid: bool) -> bool {
    aliases.iter().any(|a| a.name == name && !(valid && a.kind == "port" && a.content.is_empty()))
}

/// `Util::isPortAlias()`.
fn is_port_alias(aliases: &[AliasInfo], name: &str) -> bool {
    aliases.iter().any(|a| a.name == name && a.kind == "port" && !a.content.is_empty())
}

/// `legacy_list_aliases($type)`: internal aliases are skipped.
fn alias_names(aliases: &[AliasInfo], port: bool) -> Vec<(String, String)> {
    aliases
        .iter()
        .filter(|a| a.kind != "internal" && (a.kind == "port") == port)
        .map(|a| (a.name.clone(), a.kind.clone()))
        .collect()
}

fn ipv4(text: &str) -> Option<std::net::Ipv4Addr> {
    text.parse().ok()
}

fn is_ipv4(text: &str) -> bool {
    ipv4(text).is_some()
}

fn is_ipv6(text: &str) -> bool {
    text.split('%').next().unwrap_or("").parse::<std::net::Ipv6Addr>().is_ok() && text.contains(':')
}

fn is_ipaddr(text: &str) -> bool {
    is_ipv4(text) || is_ipv6(text)
}

/// `is_subnet()`.
fn is_subnet(text: &str) -> bool {
    let Some((address, bits)) = text.split_once('/') else { return false };
    let Ok(bits) = bits.parse::<u32>() else { return false };
    if bits.to_string().len() > 3 || bits_text_bad(text) {
        return false;
    }
    (is_ipv4(address) && bits <= 32) || (is_ipv6(address) && !address.contains('%') && bits <= 128)
}

fn bits_text_bad(text: &str) -> bool {
    !text.rsplit('/').next().unwrap_or("").chars().all(|c| c.is_ascii_digit())
}

fn is_numericint(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

fn service_names() -> &'static std::collections::HashSet<String> {
    static NAMES: std::sync::OnceLock<std::collections::HashSet<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let mut names = std::collections::HashSet::new();
        for line in std::fs::read_to_string("/etc/services").unwrap_or_default().lines() {
            if line.len() <= 1 || line.starts_with('#') {
                continue;
            }
            for (index, token) in line.split_whitespace().enumerate() {
                if token.starts_with('#') {
                    break;
                }
                if index != 1 {
                    names.insert(token.to_string());
                }
            }
        }
        names
    })
}

/// `is_port()` = `Util::isPort($port, false)`: 1..65535 or a service name, no range.
fn is_port(text: &str) -> bool {
    if text.contains(':') || text.is_empty() {
        return false;
    }
    (text.chars().all(|c| c.is_ascii_digit()) && text.parse::<u32>().is_ok_and(|p| (1..=65535).contains(&p))) || service_names().contains(text)
}

/// `is_portrange()`: `a:b` with both ports valid.
fn is_portrange(text: &str) -> bool {
    let parts: Vec<&str> = text.split(':').collect();
    parts.len() == 2 && is_port(parts[0]) && is_port(parts[1])
}

/// `is_specialnet()`: any, (self), an enabled interface net or (not virtual) its address.
fn is_specialnet(ifs: &[Iface], net: &str) -> bool {
    net == "any" || net == "(self)" || ifs.iter().filter(|i| i.enabled).any(|i| i.key == net || (!i.is_virtual && format!("{}ip", i.key) == net))
}

/// `get_specialnets($only_enabled)`.
fn specialnets(ifs: &[Iface], only_enabled: bool) -> Vec<(String, String)> {
    let mut out = vec![("any".to_string(), "any".to_string()), ("(self)".to_string(), "This Firewall".to_string())];
    for iface in ifs.iter().filter(|i| !only_enabled || i.enabled) {
        out.push((iface.key.clone(), format!("{} net", iface.descr)));
        if !iface.is_virtual {
            out.push((format!("{}ip", iface.key), format!("{} address", iface.descr)));
        }
    }
    out
}

/// `gen_subnet()` / `gen_subnetv6()`.
fn gen_subnet(address: &str, bits: &str) -> String {
    let Ok(bits) = bits.trim().parse::<f64>() else { return String::new() };
    if let Some(v4) = ipv4(address) {
        let bits = bits.max(0.0) as u32;
        let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits.min(32)) };
        return std::net::Ipv4Addr::from(u32::from(v4) & mask).to_string();
    }
    if is_ipv6(address) {
        let value = u128::from(address.split('%').next().unwrap_or("").parse::<std::net::Ipv6Addr>().unwrap_or(std::net::Ipv6Addr::UNSPECIFIED));
        let bits = (bits.max(0.0) as u32).min(128);
        let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
        return std::net::Ipv6Addr::from(value & mask).to_string();
    }
    String::new()
}

/// `get_protocols()`.
fn protocols() -> Vec<String> {
    let mut list: Vec<String> = ["any", "TCP", "UDP", "TCP/UDP", "ICMP", "ESP", "AH", "GRE", "IGMP", "PIM", "OSPF"].iter().map(|s| s.to_string()).collect();
    let skip = ["IPV6-ROUTE", "IPV6-FRAG", "IPV6-OPTS", "IPV6-NONXT", "MOBILITY-HEADER"];
    for line in std::fs::read_to_string("/etc/protocols").unwrap_or_default().lines() {
        if line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 4 && parts[1].parse::<i64>().unwrap_or(0) > 0 {
            let name = parts[0].trim().to_uppercase();
            if !skip.contains(&name.as_str()) && !list.contains(&name) {
                list.push(name);
            }
        }
    }
    list
}

/// guiconfig.inc `$wkports`: keyed by port number, `"<SERVICE> (<port>)"`; a port listed twice
/// keeps its first position and the last service name (465 is "URD (465)").
fn wkports() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (_, label) in serde_json::from_str::<Vec<(String, String)>>(WELL_KNOWN).unwrap_or_default() {
        let port = label.rsplit_once(" (").map(|(_, p)| p.trim_end_matches(')').to_string()).unwrap_or_default();
        match out.iter_mut().find(|(k, _)| *k == port) {
            Some(slot) => slot.1 = label,
            None => out.push((port, label)),
        }
    }
    out
}

/// `formTranslateAddresses()`: interface addresses, virtual IPs, host aliases.
fn translate_addresses(doc: &Document, ifs: &[Iface], aliases: &[AliasInfo]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut put = |key: String, value: String| match out.iter_mut().find(|(k, _)| *k == key) {
        Some(slot) => slot.1 = value,
        None => out.push((key, value)),
    };
    for iface in ifs.iter().filter(|i| i.enabled && !i.is_virtual) {
        put(format!("{}ip", iface.key), format!("{} address", iface.descr));
    }
    for vip in doc.root.child("virtualip").map(|v| v.children_named("vip").cloned().collect::<Vec<_>>()).unwrap_or_default() {
        if !empty(&text(&vip, "noexpand")) {
            continue;
        }
        let (subnet, bits, descr) = (text(&vip, "subnet"), text(&vip, "subnet_bits"), text(&vip, "descr"));
        if text(&vip, "mode") == "proxyarp" {
            put(format!("{subnet}/{bits}"), format!("Subnet: {subnet}/{bits} ({descr})"));
            if let Some(start) = ipv4(&subnet) {
                let bits = bits.parse::<u32>().unwrap_or(32).min(32);
                let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
                let first = u32::from(start) & mask;
                let last = first | !mask;
                // PHP expands every address of the subnet; a /16 or wider would be a page of
                // 65k options, so the expansion stops there.
                for value in first..=last.min(first.saturating_add(65535)) {
                    let ip = std::net::Ipv4Addr::from(value).to_string();
                    put(ip.clone(), format!("{ip} ({descr})"));
                }
            }
        } else {
            put(subnet.clone(), format!("{subnet} ({descr})"));
        }
    }
    for (name, kind) in alias_names(aliases, false) {
        if kind == "host" {
            put(name.clone(), name);
        }
    }
    out
}

/// `(new OPNsense\Firewall\Category())->iterateCategories()`.
fn category_names(doc: &Document) -> Vec<String> {
    doc.root
        .child("OPNsense")
        .and_then(|o| o.child("Firewall"))
        .and_then(|f| f.child("Category"))
        .and_then(|c| c.child("categories"))
        .map(|c| c.children_named("category").map(|cat| text(cat, "name")).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// list page

/// `$fw->getInterfaceMapping()` reads the live interfaces (`ifconfig`, gateways), so the
/// automatic table comes from the guest's `php` with the same calls as the page.
const AUTOMATIC_PHP: &str = r#"<?php
require_once("config.inc");
require_once("util.inc");
require_once("interfaces.inc");
require_once("filter.inc");
$fw = filter_core_get_initialized_plugin_system();
$intfv4 = [];
$intfnatv4 = [];
foreach ($fw->getInterfaceMapping() as $intf => $intfcf) {
    if (!empty($intfcf['ifconfig']['ipv4']) && empty($intfcf['gateway'])) {
        $intfv4[] = sprintf(gettext('%s networks'), $intfcf['descr']);
    } elseif (substr($intfcf['if'], 0, 4) != 'ovpn' && !empty($intfcf['gateway'])) {
        $intfnatv4[] = $intfcf['descr'];
    }
}
$intfv4 = array_merge($intfv4, filter_core_get_default_nat_outbound_networks());
echo json_encode(['interfaces' => $intfnatv4, 'networks' => $intfv4]);
"#;

fn run_php(script: &str) -> Option<Value> {
    use std::io::Write;
    let mut child = std::process::Command::new("php")
        .arg("--")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    stdin.write_all(script.as_bytes()).ok()?;
    drop(stdin);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    serde_json::from_slice(&child.wait_with_output().ok()?.stdout).ok()
}

/// Without `php` (tests, a non-OPNsense host): the same split from config.xml alone, an
/// interface with a static IPv4 and no gateway is a source network, one with a gateway
/// (or DHCP/PPPoE) is a NAT interface.
fn automatic_from_config(doc: &Document) -> Value {
    let mut networks = Vec::new();
    let mut nat = Vec::new();
    for (key, node) in mvc::interfaces(doc) {
        if node.child("enable").is_none() {
            continue;
        }
        let descr = if empty(&text(&node, "descr")) { key.to_uppercase() } else { text(&node, "descr") };
        let ipaddr = text(&node, "ipaddr");
        let gateway = text(&node, "gateway");
        let dynamic = ipaddr == "dhcp" || ipaddr == "pppoe";
        let has_gateway = dynamic || (!gateway.is_empty() && gateway != "none");
        if is_ipv4(&ipaddr) && !has_gateway {
            networks.push(format!("{descr} networks"));
        } else if has_gateway && !text(&node, "if").starts_with("ovpn") {
            nat.push(descr);
        }
    }
    networks.push("127.0.0.0/8".into());
    if let Some(client) = doc.root.child("ipsec").and_then(|i| i.child("client")) {
        let (address, bits) = (text(client, "pool_address"), text(client, "pool_netbits"));
        if !empty(&address) && !empty(&bits) {
            networks.push(format!("{address}/{bits}"));
        }
    }
    json!({"interfaces": nat, "networks": networks})
}

/// The two rows per NAT interface the page draws under "Automatic rules".
pub fn automatic_rows(mapping: &Value) -> Vec<Value> {
    let networks: Vec<String> = mapping["networks"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    let mut rows = Vec::new();
    for descr in mapping["interfaces"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        rows.push(json!({"interface": descr, "source": networks.join(", "), "sourceport": "*", "destination": "*", "dstport": "500", "nat_address": descr, "natport": "*", "staticnatport": "YES", "descr": "Auto created rule for ISAKMP"}));
        rows.push(json!({"interface": descr, "source": networks.join(", "), "sourceport": "*", "destination": "*", "dstport": "*", "nat_address": descr, "natport": "*", "staticnatport": "NO", "descr": "Auto created rule"}));
    }
    rows
}

/// `convert_friendly_interface_to_friendly_descr()`.
fn friendly_interface(doc: &Document, ifs: &[Iface], interface: &str) -> String {
    match interface {
        "l2tp" => return "L2TP".into(),
        "pptp" => return "PPTP".into(),
        "pppoe" => return "PPPoE".into(),
        "openvpn" => return "OpenVPN".into(),
        "enc0" | "ipsec" | "IPsec" => return "IPsec".into(),
        _ => {}
    }
    if let Some(node) = doc.root.child("interfaces").and_then(|i| i.child(interface)) {
        return if empty(&text(node, "descr")) { interface.to_uppercase() } else { text(node, "descr") };
    }
    if interface.contains("_vip") {
        for vip in doc.root.child("virtualip").into_iter().flat_map(|v| v.children_named("vip")) {
            if text(vip, "mode") == "carp" && interface == format!("{}_vip{}", text(vip, "interface"), text(vip, "vhid")) {
                return format!("{} ({})", text(vip, "descr"), text(vip, "subnet"));
            }
        }
        return interface.into();
    }
    match ifs.iter().find(|i| !i.is_virtual && (i.key == interface || i.descr == interface)) {
        Some(iface) => iface.descr.clone(),
        None => interface.into(),
    }
}

/// `pprint_port()`.
fn pprint_port(port: &str, wk: &[(String, String)]) -> String {
    if port.is_empty() {
        return "*".into();
    }
    let parts: Vec<&str> = port.split('-').collect();
    if parts.len() < 2 || empty(parts[1]) || parts[0] == parts[1] {
        wk.iter().find(|(k, _)| k == parts[0]).map(|(_, v)| v.clone()).unwrap_or_else(|| parts[0].to_string())
    } else {
        format!("{} - {}", parts[0], parts[1])
    }
}

/// One address cell: `{not, value, alias, description, label}`.
fn net_cell(value: &str, not: bool, aliases: &[AliasInfo], special: &[(String, String)], fallback: String) -> Value {
    if let Some(alias) = aliases.iter().find(|a| a.name == value) {
        return json!({"not": not, "value": value, "alias": true, "description": alias.description});
    }
    let label = special.iter().find(|(k, _)| k == value).map(|(_, v)| v.clone()).unwrap_or(fallback);
    json!({"not": not, "value": value, "alias": false, "label": label})
}

fn port_cell(protocol: &str, port: &str, aliases: &[AliasInfo], wk: &[(String, String)]) -> Value {
    let prefix = if protocol.is_empty() { String::new() } else { format!("{protocol}/") };
    if port.is_empty() {
        return json!({"prefix": prefix, "value": "", "label": "*", "alias": false});
    }
    if let Some(alias) = aliases.iter().find(|a| a.name == port) {
        return json!({"prefix": prefix, "value": port, "label": pprint_port(port, wk), "alias": true, "description": alias.description});
    }
    json!({"prefix": prefix, "value": port, "label": port, "alias": false})
}

fn list_page(doc: &Document, mapping: Option<Value>) -> Value {
    let mode = mode(doc);
    let ifs = ifaces(doc);
    let aliases = aliases(doc);
    let special = specialnets(&ifs, false);
    let wk = wkports();
    // $interface_names: "<descr> address" by the interface's static IPv4.
    let mut interface_names: Vec<(String, String)> = Vec::new();
    for (key, node) in mvc::interfaces(doc) {
        let ipaddr = text(&node, "ipaddr");
        if is_ipv4(&ipaddr) {
            let descr = if empty(&text(&node, "descr")) { key.clone() } else { text(&node, "descr") };
            interface_names.push((ipaddr, format!("{descr} address")));
        }
    }
    let rows: Vec<Value> = rules(doc)
        .iter()
        .enumerate()
        .map(|(id, rule)| {
            let source = rule.child("source");
            let destination = rule.child("destination");
            let src_net = source.map(|s| text(s, "network")).unwrap_or_default();
            let src_label = if src_net == "(self)" { "This Firewall".to_string() } else { src_net.clone() };
            let dst_net = destination.map(|d| text(d, "network")).unwrap_or_default();
            let dst_any = destination.is_some_and(|d| d.child("any").is_some());
            let dst_value = if destination.is_some_and(|d| d.child("network").is_some()) { dst_net } else { destination.map(|d| text(d, "address")).unwrap_or_default() };
            let dst_fallback = if dst_any { "*".to_string() } else { dst_value.clone() };
            let target = text(rule, "target");
            let nat_address = if rule.child("nonat").is_some() {
                "NO NAT".to_string()
            } else if target.is_empty() {
                "Interface address".to_string()
            } else if let Some((_, label)) = special.iter().find(|(k, _)| *k == target) {
                label.clone()
            } else if target == "other-subnet" {
                format!("{}/{}", text(rule, "targetip"), text(rule, "targetip_subnet"))
            } else {
                target.clone()
            };
            let nat_alias = aliases.iter().find(|a| a.name == target);
            let nat_label = match (nat_alias, interface_names.iter().find(|(ip, _)| *ip == nat_address)) {
                (Some(_), _) => nat_address.clone(),
                (None, Some((_, name))) => name.clone(),
                _ => nat_address.clone(),
            };
            let protocol = text(rule, "protocol");
            json!({
                "id": id.to_string(),
                "disabled": rule.child("disabled").is_some(),
                "category": text(rule, "category"),
                "interface": friendly_interface(doc, &ifs, &text(rule, "interface")),
                "source": net_cell(&src_net, source.is_some_and(|s| s.child("not").is_some()), &aliases, &special, src_label),
                "sourceport": port_cell(&protocol, &text(rule, "sourceport"), &aliases, &wk),
                "destination": if dst_any { json!({"not": destination.is_some_and(|d| d.child("not").is_some()), "value": "any", "alias": false, "label": "*"}) } else { net_cell(&dst_value, destination.is_some_and(|d| d.child("not").is_some()), &aliases, &special, dst_fallback) },
                "dstport": port_cell(&protocol, &text(rule, "dstport"), &aliases, &wk),
                "nat_address": {"value": target, "label": nat_label, "nonat": rule.child("nonat").is_some(), "alias": nat_alias.is_some(), "description": nat_alias.map(|a| a.description.clone())},
                "natport": if empty(&text(rule, "natport")) { "*".to_string() } else { text(rule, "natport") },
                "staticnatport": if rule.child("staticnatport").is_some() { "YES" } else { "NO" },
                "descr": text(rule, "descr"),
            })
        })
        .collect();
    let automatic = if mode == "automatic" || mode == "hybrid" {
        automatic_rows(&mapping.unwrap_or_else(|| automatic_from_config(doc)))
    } else {
        Vec::new()
    };
    json!({
        "mode": mode,
        "rules": rows,
        "automatic": automatic,
        "dirty": marker("natconf").exists(),
    })
}

/// One `MenuSystem::appendItem($root, $id, $properties)` call of a runtime
/// menu collector, properties as PHP passes them (the setter is picked
/// case-insensitively, every value is cast to a string).
#[derive(Debug, Clone, PartialEq)]
pub struct Appended {
    pub root: String,
    pub id: String,
    pub props: Vec<(&'static str, String)>,
}

impl Appended {
    pub fn prop(&self, name: &str) -> Option<&str> {
        self.props.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

/// Does `/usr/local/www/<page>` exist (the legacy plugin pages)? Tests assume
/// stock 26.7: `firewall_nat_out.php` ships, `firewall_rules.php` does not.
fn www_page(page: &str) -> bool {
    if cfg!(test) {
        return page == "firewall_nat_out.php";
    }
    std::path::Path::new("/usr/local/www").join(page).exists()
}

/// `OPNsense\Firewall\Menu\Menu::collect()` (26.7).
pub fn collect(doc: &Document) -> Vec<Appended> {
    let entry = |root: &str, id: &str, props: Vec<(&'static str, String)>| Appended { root: root.into(), id: id.into(), props };
    let mut iftargets: Vec<(String, String)> = Vec::new();
    if let Some(interfaces) = doc.root.child("interfaces") {
        for node in interfaces.element_children() {
            // isset($node->enable) && $node->if != 'lo0'
            if node.child("enable").is_some() && text(node, "if") != "lo0" {
                let descr = text(node, "descr");
                let shown = if empty(&descr) { node.name.to_uppercase() } else { descr };
                match iftargets.iter_mut().find(|(key, _)| *key == node.name) {
                    Some(slot) => slot.1 = shown,
                    None => iftargets.push((node.name.clone(), shown)),
                }
            }
        }
    }
    // natcasesort (stable)
    iftargets.sort_by(|a, b| crate::natural_cmp(&a.1, &b.1));
    let mut items = Vec::new();
    let legacy_fw = doc.root.child("filter").is_some_and(|f| f.children_named("rule").next().is_some());
    let legacy_nat = !rules(doc).is_empty();
    if legacy_fw || legacy_nat {
        items.push(entry("Firewall", "Migration", vec![("url", "/ui/firewall/migration".into()), ("fixedname", "Migration assistant".into()), ("cssClass", "fa fa-gears fa-fw".into()), ("order", "0".into())]));
    }
    let legacy_rules = www_page("firewall_rules.php");
    if legacy_rules {
        iftargets.insert(0, ("FloatingRules".into(), "Floating".into()));
    }
    for (index, (key, descr)) in iftargets.iter().enumerate() {
        let order = (index + 1).to_string();
        if !legacy_rules {
            items.push(entry("Firewall.Rule", key, vec![("url", format!("/ui/firewall/filter/#interface={key}")), ("visibility", "menu".into()), ("fixedname", descr.clone()), ("order", order)]));
            continue;
        }
        items.push(entry("Firewall.Rules", key, vec![("url", format!("/firewall_rules.php?if={key}")), ("fixedname", descr.clone()), ("order", order)]));
        let sub = format!("Firewall.Rules.{key}");
        items.push(entry(&sub, &format!("Select{key}"), vec![("url", format!("/firewall_rules.php?if={key}&*")), ("visibility", "hidden".into())]));
        if key == "FloatingRules" {
            items.push(entry(&sub, &format!("Top{key}"), vec![("url", "/firewall_rules.php".into()), ("visibility", "hidden".into())]));
        }
        items.push(entry(&sub, &format!("Add{key}"), vec![("url", format!("/firewall_rules_edit.php?if={key}")), ("visibility", "hidden".into())]));
        items.push(entry(&sub, &format!("Edit{key}"), vec![("url", format!("/firewall_rules_edit.php?if={key}&*")), ("visibility", "hidden".into())]));
    }
    if legacy_nat && www_page("firewall_nat_out.php") {
        items.push(entry("Firewall.NAT", "Outbound", vec![("url", "/firewall_nat_out.php".into()), ("fixedname", "Outbound".into()), ("order", "300".into())]));
    }
    items
}

/// The collector's entries for the UI menu: `{parent, key, name, url, icon,
/// order, visibility}` (the shape of `/api/interfaces/legacy_interface/menu`;
/// `visibility` only when set, `menu` entries are search-only).
pub fn menu(doc: &Document) -> Value {
    let items: Vec<Value> = collect(doc)
        .iter()
        .map(|item| {
            let mut out = Map::new();
            out.insert("parent".into(), json!(item.root));
            out.insert("key".into(), json!(item.id));
            out.insert("name".into(), json!(item.prop("fixedname").unwrap_or(&item.id)));
            if let Some(url) = item.prop("url") {
                out.insert("url".into(), json!(url));
            }
            if let Some(icon) = item.prop("cssClass").and_then(|css| css.split_whitespace().find(|class| class.starts_with("fa-") && *class != "fa-fw")) {
                out.insert("icon".into(), json!(icon));
            }
            if let Some(order) = item.prop("order") {
                out.insert("order".into(), json!(order.parse::<i64>().unwrap_or(0)));
            }
            if let Some(visibility) = item.prop("visibility") {
                out.insert("visibility".into(), json!(visibility));
            }
            Value::Object(out)
        })
        .collect();
    json!({"items": items})
}

// ---------------------------------------------------------------------------
// edit page

const LOAD_FIELDS: [&str; 19] = [
    "protocol", "sourceport", "dstport", "natport", "target", "targetip", "targetip_subnet", "poolopts", "poolopts_sourcehashkey", "interface", "descr",
    "nonat", "log", "disabled", "staticnatport", "nosync", "ipprotocol", "tag", "tagged",
];

fn edit_page(doc: &Document, id: Option<&str>, dup: Option<&str>) -> Value {
    let all = rules(doc);
    let index = |v: &str| v.parse::<usize>().ok().filter(|i| *i < all.len() && v.chars().all(|c| c.is_ascii_digit()));
    let (own, source, after) = match (dup.and_then(index), id.and_then(index)) {
        (Some(dup), _) => (None, Some(dup), Some(dup)),
        (None, Some(id)) => (Some(id), Some(id), None),
        _ => (None, None, None),
    };
    let mut p: Map<String, Value> = Map::new();
    p.insert("source".into(), json!("any"));
    p.insert("source_subnet".into(), json!("24"));
    p.insert("destination".into(), json!("any"));
    p.insert("destination_subnet".into(), json!("24"));
    p.insert("interface".into(), json!("wan"));
    let mut category = String::new();
    if let Some(rule) = source.map(|i| &all[i]) {
        for field in LOAD_FIELDS {
            if let Some(node) = rule.child(field) {
                p.insert(field.into(), json!(node.text()));
            }
        }
        category = text(rule, "category");
        let network = rule.child("source").map(|s| text(s, "network")).unwrap_or_default();
        match network.split_once('/') {
            Some((address, bits)) => {
                p.insert("source".into(), json!(address));
                p.insert("source_subnet".into(), json!(bits));
            }
            None => {
                p.insert("source".into(), json!(network));
            }
        }
        p.insert("source_not".into(), json!(rule.child("source").is_some_and(|s| s.child("not").is_some_and(|n| !empty(&n.text())))));
        if !p.get("source_subnet").and_then(Value::as_str).is_some_and(|s| s.parse::<f64>().is_ok()) {
            p.insert("source_subnet".into(), json!("32"));
        }
        // address_to_pconfig()
        let dst = rule.child("destination");
        if let Some(dst) = dst {
            if dst.child("any").is_some() {
                p.insert("destination".into(), json!("any"));
            } else if let Some(network) = dst.child("network") {
                p.insert("destination".into(), json!(network.text()));
            } else if let Some(address) = dst.child("address") {
                let address = address.text();
                match address.split_once('/') {
                    Some((a, bits)) => {
                        p.insert("destination".into(), json!(a));
                        p.insert("destination_subnet".into(), json!(bits));
                    }
                    None => {
                        p.insert("destination_subnet".into(), json!(if is_ipv6(&address) { "128" } else { "32" }));
                        p.insert("destination".into(), json!(address));
                    }
                }
            }
        }
        p.insert("destination_not".into(), json!(dst.is_some_and(|d| d.child("not").is_some())));
    }
    for field in ["protocol", "sourceport", "dstport", "natport", "target", "targetip", "targetip_subnet", "poolopts", "poolopts_sourcehashkey", "interface", "descr", "nonat", "tag", "tagged", "disabled", "staticnatport", "nosync", "source", "source_subnet", "ipprotocol"] {
        p.entry(field.to_string()).or_insert(Value::Null);
    }
    let s = |p: &Map<String, Value>, key: &str| p.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    if empty(&s(&p, "ipprotocol")) {
        let joined = format!("{}{}{}", s(&p, "source"), s(&p, "destination"), s(&p, "targetip"));
        p.insert("ipprotocol".into(), json!(if joined.contains(':') { "inet6" } else { "inet" }));
    }
    if empty(&s(&p, "targetip")) {
        let target = p.get("target").cloned().unwrap_or(Value::Null);
        p.insert("targetip".into(), target);
    }
    p.insert("category".into(), json!(if empty(&category) { Vec::<String>::new() } else { category.split(',').map(str::to_string).collect() }));
    let revision = |name: &str| {
        own.and_then(|i| all[i].child(name)).filter(|c| c.has_element_child()).map(|c| json!({"time": text(c, "time"), "username": text(c, "username")}))
    };
    let ifs = ifaces(doc);
    let aliases = aliases(doc);
    json!({
        "id": own.map(|i| i.to_string()),
        "after": after.map(|i| i.to_string()),
        "rule": p,
        "created": revision("created"),
        "updated": revision("updated"),
        "options": {
            "interfaces": ifs.iter().filter(|i| i.enabled && i.key != "lo0").map(|i| json!([i.key, i.descr])).collect::<Vec<_>>(),
            "protocols": protocols().into_iter().map(|p| json!([p.to_lowercase(), p])).collect::<Vec<_>>(),
            "network_aliases": alias_names(&aliases, false).into_iter().map(|(n, _)| n).collect::<Vec<_>>(),
            "port_aliases": alias_names(&aliases, true).into_iter().map(|(n, _)| n).collect::<Vec<_>>(),
            "networks": specialnets(&ifs, true).into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
            "wellknown": wkports().into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
            "translate": translate_addresses(doc, &ifs, &aliases).into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
            "categories": category_names(doc),
        }
    })
}

/// A posted value as `$_POST[...]`: strings as sent, booleans as "1"/"" (absent when false,
/// like an unchecked checkbox).
fn posted(form: &Map<String, Value>, key: &str) -> Option<String> {
    match form.get(key)? {
        Value::Null | Value::Bool(false) => None,
        Value::Bool(true) => Some("yes".into()),
        Value::String(text) => Some(text.clone()),
        Value::Array(_) => None,
        other => Some(other.to_string()),
    }
}

/// `isset($_POST[key])` for a checkbox: this API's clients send every field, an unchecked box
/// as "" or false, which PHP would never receive.
fn checked(form: &Map<String, Value>, key: &str) -> bool {
    posted(form, key).is_some_and(|value| !value.is_empty())
}

const FIELD_NAMES: [(&str, &str); 4] = [("interface", "Interface"), ("protocol", "Protocol"), ("source", "Source"), ("destination", "Destination")];

/// The edit page's POST validation; `Ok` is the new `<rule>` without revision entries.
pub fn validate(doc: &Document, form: &Map<String, Value>, created: Option<&Element>) -> Result<Element, Vec<String>> {
    let get = |key: &str| posted(form, key).unwrap_or_default();
    let ifs = ifaces(doc);
    let aliases = aliases(doc);
    let mut errors = Vec::new();
    // do_input_validation(): control characters, then the required fields.
    for (key, value) in form {
        if let Value::String(text) = value {
            if text.chars().any(|c| matches!(c as u32, 0x00..=0x08 | 0x0b | 0x0c | 0x0e..=0x1f)) {
                let name = FIELD_NAMES.iter().find(|(k, _)| k == key).map(|(_, v)| *v).unwrap_or(key);
                errors.push(format!("The field {name} contains invalid characters."));
            }
        }
    }
    for (key, name) in FIELD_NAMES {
        if empty(&get(key)) {
            errors.push(format!("The field {name} is required."));
        }
    }
    let protocol = get("protocol");
    let port_protocol = ["any", "tcp", "udp", "tcp/udp"].contains(&protocol.as_str());
    let port_or_alias = |port: &str| is_port_alias(&aliases, port) || is_port(port);
    if port_protocol {
        let sourceport = get("sourceport");
        if !empty(&sourceport) && !is_portrange(&sourceport) && !port_or_alias(&sourceport) {
            errors.push("You must supply either a valid port or port alias for the source port entry.".into());
        }
        let dstport = get("dstport");
        if !empty(&dstport) && !is_portrange(&dstport) && !port_or_alias(&dstport) {
            errors.push("You must supply either a valid port or port alias for the destination port entry.".into());
        }
        let natport = get("natport");
        if !empty(&natport) && !(is_port(&natport) || is_portrange(&natport)) && empty(&get("nonat")) {
            errors.push("You must supply a valid port for the NAT port entry.".into());
        }
    }
    let ipaddr_or_alias = |value: &str| is_alias(&aliases, value, true) || is_ipaddr(value);
    let source = get("source");
    if !is_specialnet(&ifs, &source) && !ipaddr_or_alias(&source) {
        errors.push(format!("{source} is not a valid source IP address or alias."));
    }
    if !empty(&get("source_subnet")) && !is_numericint(&get("source_subnet")) {
        errors.push("A valid source bit count must be specified.".into());
    }
    if source == "any" && !empty(&get("source_not")) {
        errors.push("Negating source address of \"any\" is invalid.".into());
    }
    let destination = get("destination");
    if !is_specialnet(&ifs, &destination) && !ipaddr_or_alias(&destination) {
        errors.push("A valid destination must be specified.".into());
    }
    if !empty(&get("destination_subnet")) && !is_numericint(&get("destination_subnet")) {
        errors.push("A valid destination bit count must be specified.".into());
    }
    if destination == "any" && !empty(&get("destination_not")) {
        errors.push("Negating destination address of \"any\" is invalid.".into());
    }
    let targetip = get("targetip");
    if !empty(&targetip)
        && !is_ipaddr(&targetip)
        && !is_subnet(&targetip)
        && !is_specialnet(&ifs, &targetip)
        && !is_alias(&aliases, &targetip, false)
        && empty(&get("nonat"))
    {
        errors.push("A valid target IP address must be specified.".into());
    }
    let poolopts = get("poolopts");
    if !empty(&targetip) && is_alias(&aliases, &targetip, false) && !empty(&poolopts) && !poolopts.starts_with("round-robin") {
        errors.push("Only Round Robin pool options may be chosen when selecting an alias.".into());
    }
    let hashkey = get("poolopts_sourcehashkey");
    if !empty(&hashkey) {
        if empty(&poolopts) || poolopts != "source-hash" {
            errors.push("Source Hash Key is only valid for Source Hash type".into());
        }
        let digits: String = hashkey.chars().skip(2).take(32).collect();
        if !hashkey.starts_with("0x") || digits.is_empty() || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            errors.push("Source Hash Key must be 0x followed by 32 hexadecimal digits".into());
        }
    }
    let ipprotocol = get("ipprotocol");
    for value in [&source, &destination, &targetip] {
        if is_ipv6(value) && ipprotocol != "inet6" {
            errors.push(format!("{value} is not a valid IPv4 address."));
        }
        if is_ipv4(value) && ipprotocol != "inet" {
            errors.push(format!("{value} is not a valid IPv6 address."));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    // Build $natent in PHP's key order; null/"" values become empty elements, false is skipped.
    let mut rule = Element::new("rule");
    let mut entries: Vec<(String, Option<Element>, Option<String>)> = vec![("source".into(), None, None), ("destination".into(), None, None)];
    let push = |entries: &mut Vec<(String, Option<Element>, Option<String>)>, key: &str, value: String| {
        match entries.iter_mut().find(|(k, _, _)| k == key) {
            Some(slot) => slot.2 = Some(value),
            None => entries.push((key.to_string(), None, Some(value))),
        }
    };
    let categories: Vec<String> = match form.get("category") {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).filter(|c| !c.is_empty()).map(str::to_string).collect(),
        Some(Value::String(text)) if !text.is_empty() => text.split(',').map(str::to_string).collect(),
        _ => Vec::new(),
    };
    push(&mut entries, "descr", get("descr"));
    push(&mut entries, "category", categories.join(","));
    push(&mut entries, "interface", get("interface"));
    push(&mut entries, "tag", get("tag"));
    push(&mut entries, "tagged", get("tagged"));
    push(&mut entries, "poolopts", poolopts.clone());
    push(&mut entries, "poolopts_sourcehashkey", hashkey.clone());
    push(&mut entries, "ipprotocol", ipprotocol.clone());
    // `$natent['created']` is copied from the edited rule right here.
    entries.push(("created".into(), created.cloned(), None));
    let known = translate_addresses(doc, &ifs, &aliases);
    if empty(&targetip) {
        push(&mut entries, "target", targetip.clone());
        push(&mut entries, "targetip_subnet", "0".into());
    } else if !known.iter().any(|(k, _)| *k == targetip) {
        push(&mut entries, "target", "other-subnet".into());
        push(&mut entries, "targetip", targetip.trim().to_string());
        push(&mut entries, "targetip_subnet", get("targetip_subnet"));
    } else {
        push(&mut entries, "target", targetip.clone());
    }
    if port_protocol {
        if checked(form, "staticnatport") && empty(&get("nonat")) {
            push(&mut entries, "staticnatport", "1".into());
        }
        push(&mut entries, "sourceport", get("sourceport").trim().to_string());
        if !empty(&get("natport")) && empty(&get("nonat")) {
            push(&mut entries, "natport", get("natport").trim().to_string());
        }
        if !empty(&get("dstport")) {
            push(&mut entries, "dstport", get("dstport").trim().to_string());
        }
    } else {
        push(&mut entries, "sourceport", String::new());
    }
    if !empty(&protocol) && protocol != "any" {
        push(&mut entries, "protocol", protocol.clone());
    }
    let mut src = Element::new("source");
    let source_subnet = get("source_subnet");
    if source == "any" || source == "(self)" {
        src.append_element("network").set_text(&source);
    } else if is_alias(&aliases, &source, false) || is_specialnet(&ifs, &source) {
        src.append_element("network").set_text(source.trim());
    } else {
        src.append_element("network").set_text(&format!("{}/{}", gen_subnet(source.trim(), &source_subnet), source_subnet));
    }
    let mut dst = Element::new("destination");
    let destination_subnet = get("destination_subnet");
    if destination == "any" {
        dst.append_element("any").set_text("1");
    } else if is_alias(&aliases, &destination, false) || is_specialnet(&ifs, &destination) {
        dst.append_element("network").set_text(destination.trim());
    } else {
        dst.append_element("address").set_text(&format!("{}/{}", gen_subnet(destination.trim(), &destination_subnet), destination_subnet));
    }
    if !empty(&get("disabled")) {
        push(&mut entries, "disabled", "1".into());
    }
    if !empty(&get("nonat")) {
        push(&mut entries, "nonat", "1".into());
    }
    if !empty(&get("log")) {
        push(&mut entries, "log", "1".into());
    }
    if get("nosync") == "yes" {
        push(&mut entries, "nosync", "1".into());
    }
    if checked(form, "destination_not") && destination != "any" {
        dst.append_element("not").set_text("1");
    }
    if checked(form, "source_not") && source != "any" {
        src.append_element("not").set_text("1");
    }
    for (key, element, value) in entries {
        match (key.as_str(), element, value) {
            ("source", _, _) => *rule.append_element("source") = src.clone(),
            ("destination", _, _) => *rule.append_element("destination") = dst.clone(),
            ("created", Some(element), _) => *rule.append_element("created") = element,
            (_, _, Some(value)) => rule.append_element(&key).set_text(&value),
            _ => {}
        }
    }
    Ok(rule)
}

fn revision(name: &str, now: f64) -> Element {
    let mut element = Element::new(name);
    element.append_element("username").set_text(&crate::revision_username());
    element.append_element("time").set_text(&format!("{now:.2}"));
    element.append_element("description").set_text("/firewall_nat_out_edit.php made changes");
    element
}

fn now_seconds() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// `Category::sync()`: auto categories follow the names the legacy rules use.
fn sync_categories(doc: &mut Document) {
    let mut used: Vec<String> = Vec::new();
    {
        let mut legacy: Vec<&Element> = Vec::new();
        if let Some(filter) = doc.root.child("filter") {
            legacy.extend(filter.children_named("rule"));
        }
        if let Some(nat) = doc.root.child("nat") {
            legacy.extend(nat.children_named("rule"));
            if let Some(outbound) = nat.child("outbound") {
                legacy.extend(outbound.children_named("rule"));
            }
        }
        for rule in legacy {
            if rule.child("category").is_some_and(|c| !empty(&c.text())) {
                for cat in text(rule, "category").split(',') {
                    if !used.iter().any(|u| u == cat) {
                        used.push(cat.to_string());
                    }
                }
            }
        }
    }
    let Ok(model) = mvc::load_model(&mvc::models_dir(), "OPNsense/Firewall/Category.xml") else { return };
    let mut bound = model.bind(doc);
    let Ok(items) = model.array(&bound, "categories.category").cloned() else { return };
    let leaf = |item: &ArrayItem, name: &str| {
        item.children.iter().find(|(k, _)| k == name).and_then(|(_, v)| match v {
            NodeValue::Leaf(text) => Some(text.clone()),
            _ => None,
        })
    };
    let mut changed = false;
    let mut kept = Vec::new();
    for item in items {
        let name = leaf(&item, "name").unwrap_or_default();
        if !empty(&leaf(&item, "auto").unwrap_or_default()) && !used.contains(&name) {
            changed = true;
            continue;
        }
        used.retain(|u| *u != name);
        kept.push(item);
    }
    for name in used {
        let Ok((uuid, mut children)) = model.new_item("categories.category") else { continue };
        for (key, value) in children.iter_mut() {
            match key.as_str() {
                "name" => *value = NodeValue::Leaf(name.clone()),
                "auto" => *value = NodeValue::Leaf("1".into()),
                _ => {}
            }
        }
        kept.push(ArrayItem { uuid, children });
        changed = true;
    }
    if changed && model.replace_items(&mut bound, "categories.category", kept).is_ok() {
        model.write(doc, &bound);
    }
}

/// Load, change and store config.xml; `change` returns the answer and the subsystem to mark dirty.
fn edit(app: &App, change: impl FnOnce(&mut Document) -> Result<(Value, Option<&'static str>), Value>) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut doc) = mvc::load_doc(app) else {
        return json!({"result": "failed"});
    };
    match change(&mut doc) {
        Ok((answer, dirty)) => match mvc::store_doc(app, &doc) {
            Ok(()) => {
                if let Some(name) = dirty {
                    mark_dirty(name);
                }
                answer
            }
            Err(message) => json!({"result": "failed", "errors": [message]}),
        },
        Err(answer) => answer,
    }
}

fn ids(value: Option<&Value>) -> Vec<usize> {
    match value {
        Some(Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string()))).filter_map(|v| v.parse().ok()).collect(),
        Some(Value::String(text)) => text.split(',').filter_map(|v| v.parse().ok()).collect(),
        _ => Vec::new(),
    }
}

async fn nat_out(app: &App, request: &Request<'_>) -> Option<Response> {
    let post = !request.is_get;
    let query = mvc::query_and_body(request.uri, None);
    let body = request.body.cloned().unwrap_or_else(|| json!({}));
    let index = |doc: &Document, value: Option<&str>| value.and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < rules(doc).len());
    let result = match request.action {
        "get" => {
            let doc = mvc::load_doc(app).ok()?;
            let live = if matches!(mode(&doc).as_str(), "automatic" | "hybrid") {
                tokio::task::spawn_blocking(|| run_php(AUTOMATIC_PHP)).await.ok().flatten().filter(|v| v.get("interfaces").is_some())
            } else {
                None
            };
            list_page(&doc, live)
        }
        "menu" => menu(&mvc::load_doc(app).ok()?),
        "get_rule" => {
            let doc = mvc::load_doc(app).ok()?;
            edit_page(&doc, request.arg(0).or(query.get("id").and_then(Value::as_str)), query.get("dup").and_then(Value::as_str))
        }
        "set_mode" if post => {
            let wanted = body.get("mode").and_then(Value::as_str).unwrap_or("").to_string();
            // PHP stores whatever the radio posted; only the four modes it renders are accepted here.
            if !MODES.contains(&wanted.as_str()) {
                json!({"result": "failed", "errors": ["Invalid mode."]})
            } else {
                edit(app, |doc| {
                    doc.root.child_mut("nat").child_mut("outbound").child_mut("mode").set_text(&wanted);
                    Ok((json!({"result": "saved"}), Some("natconf")))
                })
            }
        }
        "del_rule" if post => edit(app, |doc| {
            let mut all = rules(doc);
            let Some(id) = index(doc, request.arg(0)) else { return Err(json!({"result": "failed"})) };
            all.remove(id);
            write_rules(doc, all);
            Ok((json!({"result": "deleted"}), Some("natconf")))
        }),
        "del_rules" if post => {
            let selected = ids(body.get("rules"));
            edit(app, |doc| {
                if selected.is_empty() {
                    return Err(json!({"result": "failed"}));
                }
                let kept = rules(doc).into_iter().enumerate().filter(|(i, _)| !selected.contains(i)).map(|(_, r)| r).collect();
                write_rules(doc, kept);
                Ok((json!({"result": "deleted"}), Some("natconf")))
            })
        }
        "toggle_rules" if post => {
            let selected = ids(body.get("rules"));
            let disable = body.get("enabled").and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_bool().map(|b| if b { "1".into() } else { "0".into() }))) == Some("0".into());
            edit(app, |doc| {
                if selected.is_empty() {
                    return Err(json!({"result": "failed"}));
                }
                let mut all = rules(doc);
                for id in &selected {
                    // `$a_out[$rulei]['disabled'] = <bool>`: false is not written.
                    if let Some(rule) = all.get_mut(*id) {
                        rule.retain_elements(|e| e.name != "disabled");
                        if disable {
                            rule.append_element("disabled").set_text("1");
                        }
                    }
                }
                write_rules(doc, all);
                Ok((json!({"result": "saved"}), Some("filter")))
            })
        }
        "toggle_rule" if post => edit(app, |doc| {
            let mut all = rules(doc);
            let Some(id) = index(doc, request.arg(0)) else { return Err(json!({"result": "failed"})) };
            let rule = &mut all[id];
            let was_disabled = rule.child("disabled").is_some();
            if was_disabled {
                rule.retain_elements(|e| e.name != "disabled");
            } else {
                rule.append_element("disabled").set_text("1");
            }
            write_rules(doc, all);
            Ok((json!({"result": if was_disabled { "Enabled" } else { "Disabled" }}), Some("natconf")))
        }),
        "move_rule" if post => {
            let selected = ids(body.get("rules"));
            edit(app, |doc| {
                if selected.is_empty() {
                    return Err(json!({"result": "failed"}));
                }
                let all = rules(doc);
                let target = index(doc, request.arg(0)).unwrap_or(all.len());
                write_rules(doc, super::settings::move_items(&all, target, &selected));
                Ok((json!({"result": "saved"}), Some("natconf")))
            })
        }
        "add_rule" | "set_rule" if post => {
            let form = body.get("rule").and_then(Value::as_object).cloned().unwrap_or_default();
            let id = if request.action == "set_rule" { request.arg(0) } else { None };
            let after = body.get("after").and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())));
            edit(app, |doc| {
                let mut all = rules(doc);
                let id = id.and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < all.len());
                let created = id.and_then(|i| all[i].child("created")).filter(|c| c.has_element_child()).cloned();
                let mut rule = validate(doc, &form, created.as_ref()).map_err(|errors| json!({"result": "failed", "errors": errors}))?;
                let now = now_seconds();
                *rule.append_element("updated") = revision("updated", now);
                match id {
                    Some(index) => all[index] = rule,
                    None => {
                        *rule.append_element("created") = revision("created", now);
                        match after.and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < all.len()) {
                            Some(after) => all.insert(after + 1, rule),
                            None => all.push(rule),
                        }
                    }
                }
                write_rules(doc, all);
                sync_categories(doc);
                Ok((json!({"result": "saved"}), Some("natconf")))
            })
        }
        "apply" if post => {
            mvc::configd(app, "filter reload").await;
            let _ = std::fs::remove_file(marker("natconf"));
            let _ = std::fs::remove_file(marker("filter"));
            json!({"status": "ok"})
        }
        "set_mode" | "del_rule" | "del_rules" | "toggle_rules" | "toggle_rule" | "move_rule" | "add_rule" | "set_rule" | "apply" => json!({"result": "failed"}),
        _ => return None,
    };
    ok(result)
}

// ---------------------------------------------------------------------------
// Migration assistant

/// Rows of a configd JSON list with their keys in PHP's order (`serde_json::Map` sorts them).
fn ordered_rows(text: &str) -> Vec<Vec<(String, String)>> {
    struct Rows(Vec<Vec<(String, String)>>);
    struct Row(Vec<(String, String)>);
    impl<'de> serde::Deserialize<'de> for Row {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct Visit;
            impl<'de> serde::de::Visitor<'de> for Visit {
                type Value = Row;
                fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                    formatter.write_str("an object")
                }
                fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Row, A::Error> {
                    let mut out = Vec::new();
                    while let Some((key, value)) = map.next_entry::<String, Value>()? {
                        let text = match value {
                            Value::String(text) => text,
                            Value::Null => String::new(),
                            other => other.to_string(),
                        };
                        out.push((key, text));
                    }
                    Ok(Row(out))
                }
            }
            deserializer.deserialize_map(Visit)
        }
    }
    impl<'de> serde::Deserialize<'de> for Rows {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let rows: Vec<Row> = serde::Deserialize::deserialize(deserializer)?;
            Ok(Rows(rows.into_iter().map(|r| r.0).collect()))
        }
    }
    serde_json::from_str::<Rows>(text.trim()).map(|rows| rows.0).unwrap_or_default()
}

async fn migration(app: &App, request: &Request<'_>) -> Option<Response> {
    let event = match request.action {
        "download_rules" | "count_rules" | "flush" => "filter list legacy_rules",
        "download_outbound" | "count_outbound" | "flush_outbound" => "filter list legacy_outbound_nat",
        _ => return None,
    };
    match request.action {
        "download_rules" | "download_outbound" => {
            if !request.is_get {
                return ok(Value::Null);
            }
            Some(mvc::export_csv(&ordered_rows(&mvc::configd(app, event).await)))
        }
        "count_rules" | "count_outbound" => ok(json!({"status": "ok", "count": ordered_rows(&mvc::configd(app, event).await).len()})),
        _ => {
            if request.is_get {
                return ok(json!({"status": "failed"}));
            }
            let path: &[&str] = if request.action == "flush" { &["filter"] } else { &["nat", "outbound"] };
            let _guard = app.inner.gate.lock().expect("lock");
            let Ok(mut doc) = mvc::load_doc(app) else { return ok(json!({"status": "failed"})) };
            // ConfigMaintenance::delItem(): drop every <rule> of the section.
            let mut node = Some(&mut doc.root);
            for step in path {
                node = node.and_then(|n| n.child_where_mut(step, |_| true));
            }
            if let Some(section) = node {
                section.retain_elements(|e| e.name != "rule");
            }
            match mvc::store_doc(app, &doc) {
                Ok(()) => ok(json!({"status": "ok"})),
                Err(_) => ok(json!({"status": "failed"})),
            }
        }
    }
}

#[cfg(test)]
mod tests;
