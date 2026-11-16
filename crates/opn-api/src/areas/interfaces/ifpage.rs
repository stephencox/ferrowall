//! `interfaces.php?if=<name>` (Interfaces: [LAN], [WAN], [OPTn] ...).
//!
//! - `GET  /api/interfaces/legacy_interface/get/{if}`: the page's `$pconfig`
//!   as the GET branch builds it, plus what the page renders around it
//!   (type lists, gateways, track6 parents, media options, dirty flag).
//! - `POST /api/interfaces/legacy_interface/set/{if}` `{"interface": {...}}`:
//!   the POST branch: the "disabled" shortcut, or the input validation and
//!   the `$new_config` it stores, then the `/tmp/.interfaces.apply` entry
//!   (PHP `serialize()` format, shared with the PHP page) and
//!   `mark_subsystem_dirty('interfaces')`.
//! - `POST /api/interfaces/legacy_interface/validate/{if}`: the validation only.
//! - `POST /api/interfaces/legacy_interface/apply/{if}`: the `apply` branch.
//!   `interface_reset()` / `interface_configure()` / `system_routing_configure()`
//!   / `filter_configure()` are in-process PHP functions without a configd
//!   action, so the same calls run through `/usr/local/bin/php` (the page's
//!   own code path), followed by configd `webgui restart 3` like PHP.
//! - `GET  /api/interfaces/legacy_interface/menu`: the assigned interfaces
//!   the menu system adds under Interfaces (`[LAN]`, ...), see `menu()`.
//!
//! A wireless interface also carries the page's two wireless tables (GET
//! lists, validation and the `<wireless>` block written on save), see
//! `ifwireless.rs`.

use std::io::Write;

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::super::Request;
use super::php;
use super::ifwireless::{self, WirelessLive};
use super::phpser::{self, Key, Php};
use crate::App;

const COPY_FIELDS: [&str; 80] = [
    "adv_dhcp6_authentication_statement_algorithm", "adv_dhcp6_authentication_statement_authname",
    "adv_dhcp6_authentication_statement_protocol", "adv_dhcp6_authentication_statement_rdm", "adv_dhcp6_config_advanced",
    "adv_dhcp6_config_file_override", "adv_dhcp6_config_file_override_path", "adv_dhcp6_id_assoc_statement_address",
    "adv_dhcp6_id_assoc_statement_address_enable", "adv_dhcp6_id_assoc_statement_address_id",
    "adv_dhcp6_id_assoc_statement_address_pltime", "adv_dhcp6_id_assoc_statement_address_vltime",
    "adv_dhcp6_id_assoc_statement_prefix", "adv_dhcp6_id_assoc_statement_prefix_enable",
    "adv_dhcp6_id_assoc_statement_prefix_id", "adv_dhcp6_id_assoc_statement_prefix_pltime",
    "adv_dhcp6_id_assoc_statement_prefix_vltime", "adv_dhcp6_interface_statement_information_only_enable",
    "adv_dhcp6_interface_statement_request_options", "adv_dhcp6_interface_statement_script",
    "adv_dhcp6_interface_statement_send_options", "adv_dhcp6_key_info_statement_expire",
    "adv_dhcp6_key_info_statement_keyid", "adv_dhcp6_key_info_statement_keyname", "adv_dhcp6_key_info_statement_realm",
    "adv_dhcp6_key_info_statement_secret", "adv_dhcp6_prefix_interface_statement_sla_len", "adv_dhcp_config_advanced",
    "adv_dhcp_config_file_override", "adv_dhcp_config_file_override_path", "adv_dhcp_option_modifiers",
    "adv_dhcp_pt_backoff_cutoff", "adv_dhcp_pt_initial_interval", "adv_dhcp_pt_reboot", "adv_dhcp_pt_retry",
    "adv_dhcp_pt_select_timeout", "adv_dhcp_pt_timeout", "adv_dhcp_pt_values", "adv_dhcp_request_options",
    "adv_dhcp_required_options", "adv_dhcp_send_options", "alias-address", "alias-subnet", "descr", "dhcp6-ia-pd-len",
    "dhcp6-prefix-id", "dhcp6_ifid", "dhcp6_norequest_dns", "dhcp6_rapid_commit", "dhcp6_assoc_pd", "dhcp6vlanprio",
    "dhcphostname", "dhcprejectfrom", "dhcpvlanprio", "disablechecksumoffloading", "disablelargereceiveoffloading",
    "disablesegmentationoffloading", "disablevlanhwfilter", "gateway", "gateway-6rd", "gatewayv6", "hw_settings_overwrite",
    "if", "ipaddr", "ipaddrv6", "media", "mediaopt", "mss", "mtu", "prefix-6rd", "prefix-6rd-v4addr", "prefix-6rd-v4plen",
    "spoofmac", "subnet", "subnetv6", "track6-interface", "track6-prefix-id", "track6_assoc_pd", "track6_ifid",
    "track6_prefix_range",
];

/// The `adv_dhcp_*` fields the DHCP branch copies, in `$new_config` order.
const DHCP_COPY: [&str; 14] = [
    "adv_dhcp_pt_timeout", "adv_dhcp_pt_retry", "adv_dhcp_pt_select_timeout", "adv_dhcp_pt_reboot", "adv_dhcp_pt_backoff_cutoff",
    "adv_dhcp_pt_initial_interval", "adv_dhcp_pt_values", "adv_dhcp_send_options", "adv_dhcp_request_options",
    "adv_dhcp_required_options", "adv_dhcp_option_modifiers", "adv_dhcp_config_advanced", "adv_dhcp_config_file_override",
    "adv_dhcp_config_file_override_path",
];

/// The `adv_dhcp6_*` fields the DHCPv6 branch copies, in `$new_config` order.
const DHCP6_COPY: [&str; 27] = [
    "adv_dhcp6_interface_statement_send_options", "adv_dhcp6_interface_statement_request_options",
    "adv_dhcp6_interface_statement_information_only_enable", "adv_dhcp6_interface_statement_script",
    "adv_dhcp6_id_assoc_statement_address_enable", "adv_dhcp6_id_assoc_statement_address", "adv_dhcp6_id_assoc_statement_address_id",
    "adv_dhcp6_id_assoc_statement_address_pltime", "adv_dhcp6_id_assoc_statement_address_vltime",
    "adv_dhcp6_id_assoc_statement_prefix_enable", "adv_dhcp6_id_assoc_statement_prefix", "adv_dhcp6_id_assoc_statement_prefix_id",
    "adv_dhcp6_id_assoc_statement_prefix_pltime", "adv_dhcp6_id_assoc_statement_prefix_vltime",
    "adv_dhcp6_prefix_interface_statement_sla_len", "adv_dhcp6_authentication_statement_authname",
    "adv_dhcp6_authentication_statement_protocol", "adv_dhcp6_authentication_statement_algorithm",
    "adv_dhcp6_authentication_statement_rdm", "adv_dhcp6_key_info_statement_keyname", "adv_dhcp6_key_info_statement_realm",
    "adv_dhcp6_key_info_statement_keyid", "adv_dhcp6_key_info_statement_secret", "adv_dhcp6_key_info_statement_expire",
    "adv_dhcp6_config_advanced", "adv_dhcp6_config_file_override", "adv_dhcp6_config_file_override_path",
];

const APPLY_FILE: &str = "/tmp/.interfaces.apply";
const DIRTY_FILE: &str = "/tmp/interfaces.dirty";

/// `/tmp/.interfaces.apply` (a scratch copy under test, see `stash_path`).
fn apply_file() -> std::path::PathBuf {
    super::devices::stash_path(APPLY_FILE)
}

/// `is_subsystem_dirty('interfaces')`'s marker.
fn dirty_file() -> std::path::PathBuf {
    super::devices::stash_path(DIRTY_FILE)
}

/// The PHP CLI the apply branch runs (a stand-in script under test).
fn php_binary() -> std::path::PathBuf {
    if cfg!(test) {
        return super::devices::stash_path("/usr/local/bin/php");
    }
    let installed = std::path::Path::new("/usr/local/bin/php");
    if installed.exists() {
        installed.to_path_buf()
    } else {
        std::path::PathBuf::from("php")
    }
}

/// `plugins_devices()` of 26.7 (core, ipsec, loopback, openvpn, vxlan,
/// wireguard): (pattern alternatives, configurable).
const DEVICES: [(&[&str], bool); 14] = [
    (&["^bridge"], true),
    (&["^gif"], false),
    (&["^gre"], false),
    (&["^lagg"], true),
    (&["^cua", "^l2tp", "^ppp", "^pptp"], true),
    (&["_vlan", "^vlan", "^qinq"], true),
    (&["_wlan"], true),
    (&["_stf", "^tap", "^tun", "^ue"], true),
    (&["^ipsec"], false),
    (&["^enc"], true),
    (&["^lo"], true),
    (&["^ovpn"], false),
    (&["^vxlan"], true),
    (&["^wg"], false),
];

/// `interfaces_vlan_priorities()`.
const VLAN_PRIORITIES: [(&str, &str); 8] = [
    ("1", "Background (1, lowest)"),
    ("0", "Best Effort (0, default)"),
    ("2", "Excellent Effort (2)"),
    ("3", "Critical Applications (3)"),
    ("4", "Video (4)"),
    ("5", "Voice (5)"),
    ("6", "Internetwork Control (6)"),
    ("7", "Network Control (7, highest)"),
];

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "interfaces" || request.controller != "legacy_interface" {
        return None;
    }
    if request.action == "menu" {
        return Some(php::ok(menu(&crate::load_config(app).ok()?)));
    }
    let name = request.arg(0).unwrap_or("").to_string();
    let document = crate::load_config(app).ok()?;
    let Some((_, element)) = php::interfaces(&document).into_iter().find(|(key, _)| *key == name) else {
        return Some(php::ok(json!({"result": "failed", "input_errors": ["Unknown interface."]})));
    };
    let posted = || request.body.and_then(|body| body.get("interface")).and_then(Value::as_object).cloned().unwrap_or_default();
    let wireless_device = has(&element, "wireless").then(|| text(&element, "if"));
    let response = match request.action {
        "get" => {
            let live = Live::fetch(app, wireless_device.as_deref()).await;
            if wireless_device.is_some() {
                // The GET branch (re)creates the clone in its configured mode: `_interfaces_wlan_clone()`.
                let mut synced = element.clone();
                ifwireless::sync_read(&document, &mut synced);
                let mode = synced.child("wireless").map(|node| text(node, "mode")).filter(|mode| !mode.is_empty()).unwrap_or_else(|| "bss".into());
                let (device, parent) = (text(&synced, "if"), text(&synced, "if"));
                if cfg!(target_os = "freebsd") {
                    let _ = tokio::task::spawn_blocking(move || super::legacy::wlan_clone(&device, &parent, &mode)).await;
                }
            }
            php::ok(get(&document, &name, &element, &live))
        }
        "validate" if !request.is_get => {
            let live = Live::fetch(app, wireless_device.as_deref()).await;
            let mut pconfig = posted();
            pconfig.insert("if".into(), json!(php::text(&element, "if")));
            let errors = if php::php_empty(pconfig.get("enable")) { Vec::new() } else { validate(&document, &live, &name, &pconfig) };
            php::ok(json!({"result": if errors.is_empty() { "ok" } else { "failed" }, "input_errors": errors}))
        }
        "set" if !request.is_get => {
            let live = Live::fetch(app, wireless_device.as_deref()).await;
            php::ok(save(app, &live, &name, posted()))
        }
        "apply" if !request.is_get => php::ok(apply(app).await),
        _ => return None,
    };
    Some(response)
}

/// Live state the page reads: `legacy_interfaces_details()`, the user, and
/// for a wireless interface the reads of its wireless tables.
pub struct Live {
    pub ifconfig: Value,
    pub user: Option<String>,
    pub wireless: Option<WirelessLive>,
}

impl Live {
    async fn fetch(app: &App, wireless_device: Option<&str>) -> Live {
        let wireless = match wireless_device {
            Some(device) => {
                let device = device.to_string();
                Some(tokio::task::spawn_blocking(move || WirelessLive::fetch(&device)).await.unwrap_or_default())
            }
            None => None,
        };
        Live { ifconfig: php::configd_json(app, "interface list ifconfig").await.unwrap_or(Value::Null), user: crate::session_user(), wireless }
    }

    fn device(&self, device: &str) -> Option<&Map<String, Value>> {
        self.ifconfig.get(device).and_then(Value::as_object)
    }
}

// ------------------------------------------------------------ PHP helpers

fn has(element: &Element, name: &str) -> bool {
    element.child(name).is_some()
}

fn text(element: &Element, name: &str) -> String {
    php::text(element, name)
}

fn empty_text(text: &str) -> bool {
    text.is_empty() || text == "0"
}

pub fn is_ipv4(text: &str) -> bool {
    !text.is_empty() && text.parse::<std::net::Ipv4Addr>().is_ok()
}

pub fn is_ipv6(text: &str) -> bool {
    let address = match text.split_once('%') {
        Some((address, _)) if address.to_lowercase().starts_with("fe80") => address,
        _ => text,
    };
    address.contains(':') && !address.contains('/') && address.parse::<std::net::Ipv6Addr>().is_ok()
}

/// `is_numeric()`.
pub fn is_numeric(text: &str) -> bool {
    let trimmed = text.trim_start().trim_end();
    !trimmed.is_empty()
        && trimmed.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'+' | b'e' | b'E'))
        && trimmed.parse::<f64>().is_ok_and(f64::is_finite)
}

fn number(text: &str) -> f64 {
    text.trim().parse::<f64>().unwrap_or(0.0)
}

/// PHP 8 `$a < $b` between a posted string and a number.
fn less_than(text: &str, limit: f64) -> bool {
    if is_numeric(text) {
        number(text) < limit
    } else {
        text < limit.to_string().as_str()
    }
}

fn greater_than(text: &str, limit: f64) -> bool {
    if is_numeric(text) {
        number(text) > limit
    } else {
        text > limit.to_string().as_str()
    }
}

fn ctype_xdigit(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn ctype_digit(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn hexval(text: &str) -> u64 {
    u64::from_str_radix(text, 16).unwrap_or(u64::MAX)
}

/// `is_subnet()`: 4, 6 or 0.
pub fn subnet_family(text: &str) -> u8 {
    let Some((address, bits)) = text.split_once('/') else {
        return 0;
    };
    if bits.is_empty() || bits.len() > 3 || !bits.bytes().all(|byte| byte.is_ascii_digit()) {
        return 0;
    }
    let bits: u32 = bits.parse().unwrap_or(999);
    if (7..=15).contains(&address.len()) && address.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.') && is_ipv4(address) && bits <= 32 {
        return 4;
    }
    if (2..=39).contains(&address.len()) && address.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b':') && is_ipv6(address) && bits <= 128 {
        return 6;
    }
    0
}

/// `is_hostname()`.
pub fn is_hostname(text: &str) -> bool {
    !text.is_empty()
        && text.split('.').all(|label| {
            let bytes = label.as_bytes();
            !bytes.is_empty()
                && bytes.iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'-')
                && bytes[0] != b'-'
                && bytes[bytes.len() - 1] != b'-'
        })
}

/// `is_macaddr()`: six colon separated hex pairs.
pub fn is_macaddr(text: &str) -> bool {
    let parts: Vec<&str> = text.split(':').collect();
    parts.len() == 6 && parts.iter().all(|part| part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn mask(bits: u32) -> u32 {
    if bits == 0 {
        0
    } else {
        u32::MAX << (32 - bits.min(32))
    }
}

/// `gen_subnet()` / `gen_subnet_max()`.
fn gen_subnet(address: &str, bits: &str, max: bool) -> String {
    if !is_ipv4(address) || !is_numeric(bits) {
        return String::new();
    }
    let value = u32::from(address.parse::<std::net::Ipv4Addr>().unwrap_or(std::net::Ipv4Addr::UNSPECIFIED));
    let mask = mask(number(bits).max(0.0) as u32);
    let out = if max { value | !mask } else { value & mask };
    std::net::Ipv4Addr::from(out).to_string()
}

/// `gen_subnetv6()`.
fn gen_subnet_v6(address: &str, bits: &str) -> String {
    if !is_ipv6(address) || !is_numeric(bits) {
        return String::new();
    }
    let value = u128::from(address.split('%').next().unwrap_or("").parse::<std::net::Ipv6Addr>().unwrap_or(std::net::Ipv6Addr::UNSPECIFIED));
    let bits = (number(bits).max(0.0) as u32).min(128);
    let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
    std::net::Ipv6Addr::from(value & mask).to_string()
}

/// `legacy_config_get_interfaces(['virtual' => false])`: descr defaults to the
/// upper-cased key, sorted by description (`strnatcmp`).
pub fn ifdescrs(document: &Document) -> Vec<(String, Element, String)> {
    let mut out: Vec<(String, Element, String)> = php::interfaces(document)
        .into_iter()
        .filter(|(_, element)| empty_text(&text(element, "virtual")))
        .filter(|(_, element)| element.has_element_child() || !element.text().is_empty())
        .map(|(key, element)| {
            let descr = php::describe(&key, &element);
            (key, element, descr)
        })
        .collect();
    out.sort_by(|a, b| strnatcmp(&a.2, &b.2));
    out
}

/// `strnatcmp` (case-sensitive natural order).
fn strnatcmp(left: &str, right: &str) -> std::cmp::Ordering {
    let lower = php::strnatcasecmp(left, right);
    if lower == std::cmp::Ordering::Equal || left.eq_ignore_ascii_case(right) {
        left.cmp(right)
    } else {
        lower
    }
}

fn interface_element<'a>(document: &'a Document, name: &str) -> Option<&'a Element> {
    document.root.child("interfaces").and_then(|interfaces| interfaces.child(name))
}

/// `get_real_interface($if, 'both')`: [IPv4 device, IPv6 device if different].
pub fn real_interface_both(document: &Document, name: &str) -> Vec<String> {
    let Some(element) = interface_element(document, name).filter(|element| element.has_element_child()) else {
        return vec![name.to_string()];
    };
    let mut devices = vec![text(element, "if")];
    if matches!(text(element, "ipaddrv6").as_str(), "6rd" | "6to4") {
        devices.push(format!("{name}_stf"));
    }
    devices
}

/// `is_ipaddr_configured($ip, $if)`: the address is live on another device.
fn ipaddr_configured(document: &Document, live: &Live, address: &str, ignore: &str) -> bool {
    let own = real_interface_both(document, ignore).remove(0);
    let Some(map) = live.ifconfig.as_object() else {
        return false;
    };
    let mut found: Option<String> = None;
    for (device, details) in map {
        for family in ["ipv4", "ipv6"] {
            for entry in details.get(family).and_then(Value::as_array).into_iter().flatten() {
                let ip = entry.get("ipaddr").map(php::scalar).unwrap_or_default();
                if ip.is_empty() {
                    continue;
                }
                let link_local = !php::php_empty(entry.get("link-local"));
                let key = if link_local { format!("{ip}%{device}") } else { ip };
                if key == address {
                    found = Some(device.clone());
                }
            }
        }
    }
    found.is_some_and(|device| device != own)
}

/// `get_staticroutes(true)`.
fn static_route_subnets(document: &Document) -> Vec<String> {
    document
        .root
        .child("staticroutes")
        .map(|routes| routes.children_named("route").map(|route| text(route, "network")).filter(|network| subnet_family(network) != 0).collect())
        .unwrap_or_default()
}

/// `calculate_ipv6_delegation_length($if)`.
fn delegation_length(document: &Document, name: &str) -> f64 {
    let Some(element) = interface_element(document, name).filter(|element| element.child("ipaddrv6").is_some()) else {
        return -1.0;
    };
    match text(element, "ipaddrv6").as_str() {
        "6to4" => 16.0,
        "6rd" => {
            let plen = text(element, "prefix-6rd").split('/').nth(1).map(number).unwrap_or(0.0);
            let length = 64.0 - (plen + (32.0 - number(&text(element, "prefix-6rd-v4plen"))));
            if length == 0.0 {
                -1.0
            } else {
                length
            }
        }
        "dhcp6" => {
            if !empty_text(&text(element, "adv_dhcp6_config_file_override")) {
                -1.0
            } else if !empty_text(&text(element, "adv_dhcp6_config_advanced")) && is_numeric(&text(element, "adv_dhcp6_prefix_interface_statement_sla_len")) {
                number(&text(element, "adv_dhcp6_prefix_interface_statement_sla_len"))
            } else if is_numeric(&text(element, "dhcp6-ia-pd-len")) {
                number(&text(element, "dhcp6-ia-pd-len"))
            } else {
                -1.0
            }
        }
        _ => -1.0,
    }
}

/// `interface_dhcpv6_id($if)`: the position among the configured interfaces.
pub fn dhcpv6_id(document: &Document, name: &str) -> String {
    php::interfaces(document).iter().position(|(key, _)| key == name).map(|index| index.to_string()).unwrap_or_default()
}

/// `link_interface_to_track6($wanif)`.
fn link_track6(document: &Document, wan: &str) -> Vec<(String, Element)> {
    if wan.is_empty() {
        return Vec::new();
    }
    let Some(wancfg) = interface_element(document, wan) else {
        return Vec::new();
    };
    if !has(wancfg, "enable") || text(wancfg, "ipaddrv6").is_empty() {
        return Vec::new();
    }
    ifdescrs(document)
        .into_iter()
        .filter(|(_, element, _)| has(element, "enable") && matches!(text(element, "ipaddrv6").as_str(), "idassoc6" | "track6") && text(element, "track6-interface") == wan)
        .map(|(key, element, _)| (key, element))
        .collect()
}

/// `find_track6_idassoc6($ifdescrs)`.
fn track6_parents(document: &Document) -> Vec<(String, String)> {
    ifdescrs(document)
        .into_iter()
        .filter(|(_, element, _)| matches!(text(element, "ipaddrv6").as_str(), "6rd" | "6to4" | "dhcp6"))
        .map(|(key, _, descr)| (key, descr))
        .collect()
}

/// `gatewayIterator()`: the configured gateway items as flat records.
fn gateway_records(document: &Document) -> Vec<Vec<(String, String)>> {
    let container = document.root.child("OPNsense").and_then(|node| node.child("Gateways")).or_else(|| document.root.child("gateways"));
    container
        .map(|container| {
            container
                .children_named("gateway_item")
                .map(|item| item.element_children().map(|child| (child.name.clone(), child.text())).collect())
                .collect()
        })
        .unwrap_or_default()
}

/// `userIsAdmin($user)`: the user or one of its groups holds `page-all`.
fn user_is_admin(document: &Document, user: Option<&str>) -> bool {
    let Some(system) = document.root.child("system") else {
        return false;
    };
    let Some(entry) = user.and_then(|user| system.children_named("user").find(|item| text(item, "name") == user)) else {
        return false;
    };
    let privs = |element: &Element| element.children_named("priv").any(|node| node.text().split(',').any(|item| item.trim() == "page-all"));
    if privs(entry) {
        return true;
    }
    let uid = text(entry, "uid");
    let name = text(entry, "name");
    system.children_named("group").any(|group| {
        let member = group.children_named("member").any(|node| node.text().split(',').any(|item| item == uid));
        (member || (text(group, "name") == "admins" && name == "root")) && privs(group)
    })
}

// ------------------------------------------------------------ GET

/// (value, label) options of a select.
type Options = Vec<(&'static str, &'static str)>;

/// Interface types the page offers (`$types4`, `$types6`).
fn types(ppp: Option<&Element>) -> (Options, Options) {
    let mut types4 = vec![("none", "None")];
    let mut types6 = vec![("none", "None"), ("staticv6", "Static IPv6"), ("dhcp6", "DHCPv6"), ("linklocal", "Link-local"), ("slaac", "SLAAC")];
    match ppp {
        None => {
            types4.push(("staticv4", "Static IPv4"));
            types4.push(("dhcp", "DHCP"));
        }
        Some(ppp) => match text(ppp, "type").as_str() {
            "ppp" => types4.push(("ppp", "PPP")),
            "pppoe" => {
                types4.push(("pppoe", "PPPoE"));
                types6.push(("pppoev6", "PPPoEv6"));
            }
            "pptp" => types4.push(("pptp", "PPTP")),
            "l2tp" => types4.push(("l2tp", "L2TP")),
            _ => {}
        },
    }
    types6.extend([("6rd", "6rd Tunnel"), ("6to4", "6to4 Tunnel"), ("idassoc6", "Identity association"), ("track6", "Track Interface (legacy)")]);
    (types4, types6)
}

fn ppps(document: &Document) -> Vec<Element> {
    document.root.child("ppps").map(|ppps| ppps.children_named("ppp").cloned().collect()).unwrap_or_default()
}

/// `$pppid`: the PPP entry for the interface's device, else `count($a_ppps)`.
fn ppp_index(document: &Document, element: &Element) -> (usize, Option<Element>) {
    let list = ppps(document);
    let device = text(element, "if");
    match list.iter().position(|ppp| text(ppp, "if") == device) {
        Some(index) => (index, Some(list[index].clone())),
        None => (list.len(), None),
    }
}

fn hex(value: &str) -> String {
    format!("{:x}", value.trim().parse::<u64>().unwrap_or(0))
}

/// The GET branch's `$pconfig` and the lists the page renders.
pub fn get(document: &Document, name: &str, element: &Element, live: &Live) -> Value {
    let mut config = Map::new();
    for field in COPY_FIELDS {
        config.insert(field.to_string(), element.child(field).map(|node| Value::String(node.text())).unwrap_or(Value::Null));
    }
    let field = |key: &str| config.get(key).map(php::scalar).unwrap_or_default();
    let set_hex = |key: &str| {
        let value = field(key);
        if value.is_empty() {
            String::new()
        } else {
            hex(&value)
        }
    };
    let (track6_ifid, dhcp6_prefix, dhcp6_ifid) = (set_hex("track6_ifid"), set_hex("dhcp6-prefix-id"), set_hex("dhcp6_ifid"));
    let track6_prefix = if empty_text(&field("track6-prefix-id")) { "0".to_string() } else { hex(&field("track6-prefix-id")) };
    let norequest = field("dhcp6_norequest_dns");
    config.insert("enable".into(), json!(has(element, "enable")));
    config.insert("lock".into(), json!(has(element, "lock")));
    config.insert("blockpriv".into(), json!(!empty_text(&text(element, "blockpriv"))));
    config.insert("blockbogons".into(), json!(!empty_text(&text(element, "blockbogons"))));
    config.insert("gateway_interface".into(), json!(has(element, "gateway_interface")));
    config.insert("promisc".into(), json!(has(element, "promisc")));
    config.insert("dhcpoverridemtu".into(), if empty_text(&text(element, "dhcphonourmtu")) { json!(true) } else { Value::Null });
    config.insert("dhcp6-ia-pd-send-hint".into(), json!(has(element, "dhcp6-ia-pd-send-hint")));
    config.insert("dhcp6prefixonly".into(), json!(has(element, "dhcp6prefixonly")));
    config.insert("track6-prefix-id--hex".into(), json!(track6_prefix));
    config.insert("track6_ifid--hex".into(), json!(track6_ifid));
    config.insert("dhcp6-prefix-id--hex".into(), json!(dhcp6_prefix));
    config.insert("dhcp6_ifid--hex".into(), json!(dhcp6_ifid));
    config.insert("dhcpd6track6allowoverride".into(), json!(has(element, "dhcpd6track6allowoverride")));
    config.insert("dhcp6_request_dns".into(), json!(empty_text(&norequest)));
    for suffix in ["-interface", "-prefix-id", "-prefix-id--hex", "_assoc_pd", "_ifid", "_ifid--hex", "_prefix_range"] {
        let value = config.get(&format!("track6{suffix}")).cloned().unwrap_or(Value::Null);
        config.insert(format!("idassoc6{suffix}"), value);
    }
    let (pppid, ppp) = ppp_index(document, element);
    config.insert("ports".into(), ppp.as_ref().and_then(|ppp| ppp.child("ports")).map(|node| json!(node.text())).unwrap_or(Value::Null));
    let ipaddr = text(element, "ipaddr");
    if is_ipv4(&ipaddr) {
        config.insert("type".into(), json!("staticv4"));
    } else {
        config.insert("type".into(), json!(if ipaddr.is_empty() || ipaddr == "0" { "none".to_string() } else { ipaddr }));
        config.insert("ipaddr".into(), Value::Null);
    }
    let ipaddrv6 = text(element, "ipaddrv6");
    if is_ipv6(&ipaddrv6) {
        config.insert("type6".into(), json!("staticv6"));
    } else {
        config.insert("type6".into(), json!(if ipaddrv6.is_empty() || ipaddrv6 == "0" { "none".to_string() } else { ipaddrv6 }));
        config.insert("ipaddrv6".into(), Value::Null);
    }
    let device = text(element, "if");
    let gateways = |v6: bool| -> Vec<Value> {
        gateway_records(document)
            .into_iter()
            .filter(|record| {
                let get = |key: &str| record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap_or_default();
                get("interface") == name && if v6 { is_ipv6(&get("gateway")) } else { is_ipv4(&get("gateway")) }
            })
            .map(|record| {
                let get = |key: &str| record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap_or_default();
                json!({"name": get("name"), "gateway": get("gateway")})
            })
            .collect()
    };
    let (types4, types6) = types(ppp.as_ref());
    let details = live.device(&device);
    let media: Vec<Value> = details.and_then(|details| details.get("supported_media")).and_then(Value::as_array).cloned().unwrap_or_default();
    let physical = details.is_some_and(|details| details.get("is_physical").and_then(Value::as_bool).unwrap_or(false));
    let parents: Vec<Value> = track6_parents(document)
        .into_iter()
        .map(|(key, descr)| json!({"key": key, "descr": descr, "dhcpv6_id": dhcpv6_id(document, &key)}))
        .collect();
    let mut wireless_form = Value::Null;
    if has(element, "wireless") {
        let mut synced = element.clone();
        ifwireless::sync_read(document, &mut synced);
        config.extend(ifwireless::pconfig(document, &synced));
        wireless_form = ifwireless::form(document, &synced, live.wireless.as_ref().unwrap_or(&WirelessLive::default()));
    }
    json!({
        "interface": config,
        "identifier": name,
        "descr": php::describe(name, element),
        "device": device,
        "types4": types4.iter().map(|(key, label)| json!([key, label])).collect::<Vec<_>>(),
        "types6": types6.iter().map(|(key, label)| json!([key, label])).collect::<Vec<_>>(),
        "gateways4": gateways(false),
        "gateways6": gateways(true),
        "track6_interfaces": parents,
        "dhcpv6_id": dhcpv6_id(document, name),
        "mediaopts": media,
        "hwif": physical,
        "pppid": pppid,
        "wireless": has(element, "wireless"),
        "wireless_form": wireless_form,
        "vlan_priorities": VLAN_PRIORITIES.iter().map(|(key, label)| json!([key, label])).collect::<Vec<_>>(),
        "dirty": dirty_file().exists(),
    })
}

// ------------------------------------------------------------ POST: validation

struct Posted<'a>(&'a Map<String, Value>);

impl Posted<'_> {
    fn get(&self, key: &str) -> String {
        self.0.get(key).map(php::scalar).unwrap_or_default()
    }
    fn isset(&self, key: &str) -> bool {
        self.0.get(key).is_some_and(|value| !value.is_null())
    }
    fn empty(&self, key: &str) -> bool {
        php::php_empty(self.0.get(key))
    }
}

/// `do_input_validation($pconfig, $reqdfields, $reqdfieldsn, $input_errors)`.
fn input_validation(posted: &Posted<'_>, required: &[(&str, &str)], errors: &mut Vec<String>) {
    for (key, value) in posted.0 {
        if let Value::String(text) = value {
            if text.bytes().any(|byte| matches!(byte, 0x00..=0x08 | 0x0b | 0x0c | 0x0e..=0x1f)) {
                let label = required.iter().find(|(field, _)| field == key).map(|(_, label)| label.to_string()).unwrap_or_else(|| key.clone());
                errors.push(format!("The field {label} contains invalid characters."));
            }
        }
    }
    for (field, label) in required {
        if field.split(',').all(|name| posted.empty(name)) {
            errors.push(format!("The field {label} is required."));
        }
    }
}

/// `do_input_validation()` over a posted map (the wireless section's second call).
pub(super) fn input_validation_map(pconfig: &Map<String, Value>, required: &[(&str, &str)], errors: &mut Vec<String>) {
    input_validation(&Posted(pconfig), required, errors);
}

/// `validate_track6_idassoc6($pconfig, $if)`.
fn validate_track6(document: &Document, posted: &Posted<'_>, name: &str, errors: &mut Vec<String>) {
    let kind = posted.get("type6");
    let prefix_hex = posted.get(&format!("{kind}-prefix-id--hex"));
    let parent = posted.get(&format!("{kind}-interface"));
    if !empty_text(&prefix_hex) && !ctype_xdigit(&prefix_hex) {
        errors.push("You must enter a valid hexadecimal number for the IPv6 prefix ID.".into());
    } else if !empty_text(&parent) {
        let length = delegation_length(document, &parent);
        if length >= 0.0 {
            let count = 2f64.powf(length);
            let prefix_id = if ctype_xdigit(&prefix_hex) { hexval(&prefix_hex) as f64 } else { 0.0 };
            let range = posted.get(&format!("{kind}_prefix_range"));
            if prefix_id < 0.0 || prefix_id >= count {
                errors.push("You specified an IPv6 prefix ID that is out of range.".into());
            } else if !range.is_empty() {
                if !ctype_digit(&range) {
                    errors.push("You specified an IPv6 prefix range that is not valid.".into());
                } else if number(&range) < 1.0 || prefix_id + number(&range) > count {
                    errors.push("You specified an IPv6 prefix range that is out of range.".into());
                }
            }
            let default_id = dhcpv6_id(document, &parent);
            let assoc = posted.get(&format!("{kind}_assoc_pd"));
            let assoc_ref = if !empty_text(&assoc) && ctype_digit(&assoc) { assoc } else { default_id.clone() };
            for (track, trackcfg) in link_track6(document, &parent) {
                if track == name {
                    continue;
                }
                let range_end = if empty_text(&range) { 0.0 } else { number(&range) - 1.0 } + prefix_id;
                let link_range = text(&trackcfg, "track6_prefix_range");
                let link_id = number(&text(&trackcfg, "track6-prefix-id"));
                let link_end = if empty_text(&link_range) { 0.0 } else { number(&link_range) - 1.0 } + link_id;
                if link_id == prefix_id {
                    errors.push("You specified an IPv6 prefix ID that is already in use.".into());
                    break;
                } else if link_id <= range_end && prefix_id <= link_end {
                    errors.push("You specified an IPv6 prefix range that is already in use.".into());
                    break;
                }
            }
            if let Some(parentcfg) = interface_element(document, &parent).filter(|element| element.child("dhcp6-prefix-id").is_some()) {
                let assoc_parent = if empty_text(&text(parentcfg, "dhcp6_assoc_pd")) { default_id } else { text(parentcfg, "dhcp6_assoc_pd") };
                if assoc_ref == assoc_parent && number(&text(parentcfg, "dhcp6-prefix-id")) == prefix_id {
                    errors.push("You specified an IPv6 prefix ID that is already in use.".into());
                }
            }
        }
    }
    let assoc = posted.get(&format!("{kind}_assoc_pd"));
    if !empty_text(&assoc) && !ctype_digit(&assoc) {
        errors.push("You must enter a valid number for the IPv6 prefix association identity.".into());
    }
    let ifid = posted.get(&format!("{kind}_ifid--hex"));
    if posted.isset(&format!("{kind}_ifid--hex")) && !ifid.is_empty() && !ctype_xdigit(&ifid) {
        errors.push("You must enter a valid hexadecimal number for the IPv6 interface ID.".into());
    }
}

/// `interface_parent_devices($device)` for VLAN/QinQ devices.
fn vlan_parent(document: &Document, device: &str) -> Option<String> {
    document.root.child("vlans")?.children_named("vlan").find(|vlan| text(vlan, "vlanif") == device).map(|vlan| text(vlan, "if"))
}

/// The POST branch's input validation for an enabled interface.
pub fn validate(document: &Document, live: &Live, name: &str, pconfig: &Map<String, Value>) -> Vec<String> {
    let posted = Posted(pconfig);
    let get = |key: &str| posted.get(key);
    let mut errors: Vec<String> = Vec::new();
    for (key, _, descr) in ifdescrs(document) {
        if key != name && descr == get("descr") {
            errors.push("An interface with the specified description already exists.".into());
            break;
        }
    }
    let service_enabled = |section: &str| document.root.child(section).and_then(|node| node.child(name)).and_then(|node| node.child("enable")).map(Element::text);
    if service_enabled("dhcpd").is_some() && !get("type").starts_with("staticv4") {
        errors.push("The DHCP Server is active on this interface and it can be used only with a static IP configuration. Please disable the DHCP Server service on this interface first, then change the interface configuration.".into());
    }
    if let Some(enable) = service_enabled("dhcpdv6") {
        if !get("type6").starts_with("staticv6") && !posted.isset("dhcpd6track6allowoverride") && enable != "-1" {
            errors.push("The DHCPv6 Server is active on this interface and it can be used only with a static IPv6 configuration. Please disable the DHCPv6 Server service on this interface first, then change the interface configuration.".into());
        }
    }
    let device = get("if");
    for (patterns, configurable) in DEVICES {
        let matched = patterns.iter().any(|pattern| match pattern.strip_prefix('^') {
            Some(prefix) => device.starts_with(prefix),
            None => device.contains(pattern),
        });
        if matched && !configurable && (get("type") != "none" || get("type6") != "none") {
            errors.push("Cannot assign an IP configuration type to a tunnel interface.".into());
        }
    }
    let admin = || user_is_admin(document, live.user.as_deref());
    match get("type").as_str() {
        "staticv4" => input_validation(&posted, &[("ipaddr", "IPv4 address"), ("subnet", "Subnet bit count"), ("gateway", "Gateway")], &mut errors),
        "dhcp" => {
            if (!posted.empty("adv_dhcp_config_advanced") || !posted.empty("adv_dhcp_config_file_override")) && !admin() {
                errors.push("Advanced options may only be edited by system administrators due to the increased possibility of privilege escalation.".into());
            }
            if !posted.empty("adv_dhcp_config_file_override") && !std::path::Path::new(&get("adv_dhcp_config_file_override_path")).exists() {
                errors.push(format!("The DHCP override file \"{}\" does not exist.", get("adv_dhcp_config_file_override_path")));
            }
        }
        _ => {}
    }
    match get("type6").as_str() {
        "staticv6" => input_validation(&posted, &[("ipaddrv6", "IPv6 address"), ("subnetv6", "Subnet bit count"), ("gatewayv6", "Gateway")], &mut errors),
        "dhcp6" => {
            if (!posted.empty("adv_dhcp6_config_advanced") || !posted.empty("adv_dhcp6_config_file_override")) && !admin() {
                errors.push("Advanced options may only be edited by system administrators due to the increased possibility of privilege escalation.".into());
            }
            if !posted.empty("adv_dhcp6_config_file_override") && !std::path::Path::new(&get("adv_dhcp6_config_file_override_path")).exists() {
                errors.push(format!("The DHCPv6 override file \"{}\" does not exist.", get("adv_dhcp6_config_file_override_path")));
            }
            let prefix_hex = get("dhcp6-prefix-id--hex");
            if posted.isset("dhcp6-prefix-id--hex") && !prefix_hex.is_empty() {
                if !ctype_xdigit(&prefix_hex) {
                    errors.push("You must enter a valid hexadecimal number for the IPv6 prefix ID.".into());
                } else {
                    let length = delegation_length(document, name);
                    let prefix_id = hexval(&prefix_hex) as f64;
                    if length >= 0.0 && prefix_id >= 2f64.powf(length) {
                        errors.push("You specified an IPv6 prefix ID that is out of range.".into());
                    }
                    let default_id = dhcpv6_id(document, name);
                    let assoc = get("dhcp6_assoc_pd");
                    let assoc_ref = if !empty_text(&assoc) && ctype_digit(&assoc) { assoc } else { default_id.clone() };
                    for (_, trackcfg) in link_track6(document, &get("track6-interface")) {
                        let link = if empty_text(&text(&trackcfg, "track6_assoc_pd")) { default_id.clone() } else { text(&trackcfg, "track6_assoc_pd") };
                        if assoc_ref == link && number(&text(&trackcfg, "track6-prefix-id")) == prefix_id {
                            errors.push("You specified an IPv6 prefix ID that is already in use.".into());
                            break;
                        }
                    }
                }
            }
            if !posted.empty("dhcp6_assoc_pd") && !ctype_digit(&get("dhcp6_assoc_pd")) {
                errors.push("You must enter a valid number for the IPv6 prefix association identity.".into());
            }
            if posted.isset("dhcp6_ifid--hex") && !get("dhcp6_ifid--hex").is_empty() && !ctype_xdigit(&get("dhcp6_ifid--hex")) {
                errors.push("You must enter a valid hexadecimal number for the IPv6 interface ID.".into());
            }
        }
        "6rd" => {
            if get("type") == "none" {
                errors.push("6RD requires an IPv4 configuration type to operate on.".into());
            }
            if posted.empty("gateway-6rd") || !is_ipv4(&get("gateway-6rd")) {
                errors.push("6RD border relay gateway must be a valid IPv4 address.".into());
            }
            if posted.empty("prefix-6rd") || subnet_family(&get("prefix-6rd")) != 6 {
                errors.push("6RD prefix must be a valid IPv6 subnet.".into());
            }
            if !posted.empty("prefix-6rd-v4addr") && !is_ipv4(&get("prefix-6rd-v4addr")) {
                errors.push("6RD IPv4 prefix address must be a valid IPv4 address.".into());
            }
            if !is_numeric(&get("prefix-6rd-v4plen")) {
                errors.push("6RD IPv4 prefix length must be a number.".into());
            }
            for (key, element, _) in ifdescrs(document) {
                if key != name && text(&element, "ipaddrv6") == "6rd" && text(&element, "prefix-6rd") == get("prefix-6rd") {
                    errors.push("You can only have one interface configured in 6rd with same prefix.".into());
                    break;
                }
            }
        }
        "6to4" => {
            if get("type") == "none" {
                errors.push("6to4 requires an IPv4 configuration type to operate on.".into());
            }
            if ifdescrs(document).iter().any(|(key, element, _)| key != name && text(element, "ipaddrv6") == "6to4") {
                errors.push("You can only have one interface configured as 6to4.".into());
            }
        }
        "idassoc6" | "track6" => validate_track6(document, &posted, name, &mut errors),
        _ => {}
    }
    let routes = static_route_subnets(document);
    if !posted.empty("ipaddr") {
        let ipaddr = get("ipaddr");
        if !is_ipv4(&ipaddr) {
            errors.push("A valid IPv4 address must be specified.".into());
        } else {
            if ipaddr_configured(document, live, &ipaddr, name) {
                errors.push("This IPv4 address is being used by another interface or VIP.".into());
            }
            if less_than(&get("subnet"), 31.0) {
                if ipaddr == gen_subnet(&ipaddr, &get("subnet"), false) {
                    errors.push("This IPv4 address is the network address and cannot be used".into());
                } else if ipaddr == gen_subnet(&ipaddr, &get("subnet"), true) {
                    errors.push("This IPv4 address is the broadcast address and cannot be used".into());
                }
            }
            for route in &routes {
                let (network, bits) = route.split_once('/').unwrap_or((route, ""));
                if get("subnet") == bits && network == gen_subnet(&ipaddr, &get("subnet"), false) {
                    errors.push("This IPv4 address conflicts with a Static Route.".into());
                    break;
                }
            }
        }
    }
    if !posted.empty("ipaddrv6") {
        let ipaddrv6 = get("ipaddrv6");
        if !is_ipv6(&ipaddrv6) {
            errors.push("A valid IPv6 address must be specified.".into());
        } else {
            if ipaddr_configured(document, live, &ipaddrv6, name) {
                errors.push("This IPv6 address is being used by another interface or VIP.".into());
            }
            for route in &routes {
                let (network, bits) = route.split_once('/').unwrap_or((route, ""));
                if get("subnetv6") == bits && network == gen_subnet_v6(&ipaddrv6, &get("subnetv6")) {
                    errors.push("This IPv6 address conflicts with a Static Route.".into());
                    break;
                }
            }
        }
    }
    for field in ["subnet", "subnetv6"] {
        if !posted.empty(field) && !is_numeric(&get(field)) {
            errors.push("A valid subnet bit count must be specified.".into());
        }
    }
    if !posted.empty("alias-address") && !is_ipv4(&get("alias-address")) {
        errors.push("A valid alias IP address must be specified.".into());
    }
    if !posted.empty("alias-subnet") && !is_numeric(&get("alias-subnet")) {
        errors.push("A valid alias subnet bit count must be specified.".into());
    }
    if !posted.empty("dhcphostname") && !is_hostname(&get("dhcphostname")) {
        errors.push("The DHCP hostname may only contain the characters a-z, 0-9 and '-'.".into());
    }
    if !posted.empty("dhcprejectfrom") && get("dhcprejectfrom").split(',').any(|address| !is_ipv4(address)) {
        errors.push("A valid IP address list must be specified to reject DHCP leases from.".into());
    }
    if get("gateway") != "none" || get("gatewayv6") != "none" {
        let (gateway, gatewayv6) = (get("gateway"), get("gatewayv6"));
        let matched = gateway_records(document).iter().any(|record| record.iter().any(|(_, value)| *value == gateway || *value == gatewayv6));
        if !matched {
            errors.push("A valid gateway must be specified.".into());
        }
    }
    if !posted.empty("spoofmac") && !is_macaddr(&get("spoofmac")) {
        errors.push("A valid MAC address must be specified.".into());
    }
    if !posted.empty("mtu") {
        let mtu = get("mtu");
        if less_than(&mtu, 576.0) || greater_than(&mtu, 65535.0) {
            errors.push("The MTU must be greater than 576 bytes and less than 65535.".into());
        }
        let own = interface_element(document, name).map(|element| text(element, "if")).unwrap_or_default();
        if own.contains("vlan") || own.contains("qinq") {
            let parent_mtu = vlan_parent(document, &own).and_then(|parent| live.device(&parent).and_then(|details| details.get("mtu")).map(php::scalar));
            let smaller = match parent_mtu {
                Some(value) if is_numeric(&value) && is_numeric(&mtu) => number(&value) < number(&mtu),
                Some(value) => value < mtu,
                None => true,
            };
            if smaller {
                errors.push("MTU of a VLAN should not be bigger than parent interface.".into());
            }
        }
    }
    if !posted.empty("mss") && less_than(&get("mss"), 576.0) {
        errors.push("The MSS must be greater than 576 bytes.".into());
    }
    if let Some(element) = interface_element(document, name).filter(|element| has(element, "wireless")) {
        ifwireless::validate(document, live, element, pconfig, &mut errors);
    }
    errors
}

// ------------------------------------------------------------ POST: save

/// `$new_config` as an ordered list; `None` is a PHP `false` (not written).
struct NewConfig(Vec<(String, Option<String>)>);

impl NewConfig {
    fn put(&mut self, key: &str, value: impl Into<String>) {
        let value = Some(value.into());
        match self.0.iter_mut().find(|(name, _)| name == key) {
            Some(slot) => slot.1 = value,
            None => self.0.push((key.to_string(), value)),
        }
    }
    fn flag(&mut self, key: &str, on: bool) {
        match self.0.iter_mut().find(|(name, _)| name == key) {
            Some(slot) => slot.1 = on.then(|| "1".to_string()),
            None => self.0.push((key.to_string(), on.then(|| "1".to_string()))),
        }
    }
}

/// `preg_replace('/[^a-z_0-9]/i', '', $descr)`.
pub fn clean_descr(descr: &str) -> String {
    descr.chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_').collect()
}

/// `store_track6_idassoc6($new_config, $pconfig)`.
fn store_track6(new: &mut NewConfig, posted: &Posted<'_>) {
    let kind = posted.get("type6");
    new.put("ipaddrv6", kind.clone());
    new.put("track6-interface", posted.get(&format!("{kind}-interface")));
    let prefix = posted.get(&format!("{kind}-prefix-id--hex"));
    new.put("track6-prefix-id", if ctype_xdigit(&prefix) { hexval(&prefix).to_string() } else { "0".into() });
    let ifid = posted.get(&format!("{kind}_ifid--hex"));
    if posted.isset(&format!("{kind}_ifid--hex")) && ctype_xdigit(&ifid) {
        new.put("track6_ifid", hexval(&ifid).to_string());
    }
    if !posted.empty(&format!("{kind}_prefix_range")) {
        new.put("track6_prefix_range", posted.get(&format!("{kind}_prefix_range")));
    }
    if !posted.empty(&format!("{kind}_assoc_pd")) {
        new.put("track6_assoc_pd", posted.get(&format!("{kind}_assoc_pd")));
    }
    if kind == "track6" {
        new.flag("dhcpd6track6allowoverride", !posted.empty("dhcpd6track6allowoverride"));
    }
}

/// The `$new_config` the save branch builds from the old entry and `$pconfig`.
pub fn new_config(old: &Element, pconfig: &Map<String, Value>) -> Element {
    let posted = Posted(pconfig);
    let get = |key: &str| posted.get(key);
    let mut new = NewConfig(Vec::new());
    new.put("if", text(old, "if"));
    let wireless = old.child("wireless").cloned();
    if wireless.is_some() {
        new.put("wireless", "");
    }
    new.put("descr", clean_descr(&get("descr")));
    new.flag("enable", !posted.empty("enable"));
    new.flag("lock", !posted.empty("lock"));
    new.put("spoofmac", get("spoofmac"));
    new.flag("blockpriv", !posted.empty("blockpriv"));
    new.flag("blockbogons", !posted.empty("blockbogons"));
    new.flag("gateway_interface", !posted.empty("gateway_interface"));
    new.flag("promisc", !posted.empty("promisc"));
    if !posted.empty("mtu") {
        new.put("mtu", get("mtu"));
    }
    if !posted.empty("mss") {
        new.put("mss", get("mss"));
    }
    if !posted.empty("mediaopt") {
        let parts: Vec<String> = get("mediaopt").split(' ').map(str::to_string).collect();
        new.put("media", parts[0].clone());
        if let Some(option) = parts.get(1) {
            new.put("mediaopt", option.clone());
        }
    }
    match get("type").as_str() {
        "staticv4" => {
            new.put("ipaddr", get("ipaddr"));
            new.put("subnet", get("subnet"));
            if get("gateway") != "none" {
                new.put("gateway", get("gateway"));
            }
        }
        "dhcp" => {
            new.put("ipaddr", "dhcp");
            for key in ["dhcphostname", "alias-address", "alias-subnet", "dhcprejectfrom"] {
                new.put(key, get(key));
            }
            for key in DHCP_COPY {
                new.put(key, get(key));
            }
            if posted.empty("dhcpoverridemtu") {
                new.flag("dhcphonourmtu", true);
            }
            if posted.isset("dhcpvlanprio") && !get("dhcpvlanprio").is_empty() {
                new.put("dhcpvlanprio", get("dhcpvlanprio"));
            }
        }
        kind @ ("l2tp" | "ppp" | "pppoe" | "pptp") => new.put("ipaddr", kind),
        _ => {}
    }
    match get("type6").as_str() {
        "staticv6" => {
            new.put("ipaddrv6", get("ipaddrv6"));
            new.put("subnetv6", get("subnetv6"));
            if get("gatewayv6") != "none" {
                new.put("gatewayv6", get("gatewayv6"));
            }
        }
        kind @ ("linklocal" | "slaac" | "6to4" | "pppoev6") => new.put("ipaddrv6", kind),
        "dhcp6" => {
            new.put("ipaddrv6", "dhcp6");
            new.put("dhcp6-ia-pd-len", get("dhcp6-ia-pd-len"));
            if !posted.empty("dhcp6-ia-pd-send-hint") {
                new.flag("dhcp6-ia-pd-send-hint", true);
            }
            if !posted.empty("dhcp6prefixonly") {
                new.flag("dhcp6prefixonly", true);
            }
            if posted.isset("dhcp6vlanprio") && !get("dhcp6vlanprio").is_empty() {
                new.put("dhcp6vlanprio", get("dhcp6vlanprio"));
            }
            if posted.isset("dhcp6-prefix-id--hex") && ctype_xdigit(&get("dhcp6-prefix-id--hex")) {
                new.put("dhcp6-prefix-id", hexval(&get("dhcp6-prefix-id--hex")).to_string());
            }
            if posted.isset("dhcp6_ifid--hex") && ctype_xdigit(&get("dhcp6_ifid--hex")) {
                new.put("dhcp6_ifid", hexval(&get("dhcp6_ifid--hex")).to_string());
            }
            if posted.empty("dhcp6_request_dns") {
                new.flag("dhcp6_norequest_dns", true);
            }
            if !posted.empty("dhcp6_rapid_commit") {
                new.flag("dhcp6_rapid_commit", true);
            }
            if !posted.empty("dhcp6_assoc_pd") {
                new.put("dhcp6_assoc_pd", get("dhcp6_assoc_pd"));
            }
            for key in DHCP6_COPY {
                new.put(key, get(key));
            }
        }
        "6rd" => {
            new.put("ipaddrv6", "6rd");
            for key in ["prefix-6rd", "prefix-6rd-v4addr", "prefix-6rd-v4plen", "gateway-6rd"] {
                new.put(key, get(key));
            }
        }
        "idassoc6" | "track6" => store_track6(&mut new, &posted),
        _ => {}
    }
    if !posted.empty("hw_settings_overwrite") {
        new.flag("hw_settings_overwrite", true);
        for key in ["disablechecksumoffloading", "disablesegmentationoffloading", "disablelargereceiveoffloading"] {
            if !posted.empty(key) {
                new.flag(key, true);
            }
        }
        if !posted.empty("disablevlanhwfilter") {
            new.put("disablevlanhwfilter", get("disablevlanhwfilter"));
        }
    }
    let mut element = Element::new(old.name.clone());
    for (key, value) in new.0 {
        let Some(value) = value else {
            continue;
        };
        if key == "wireless" {
            if let Some(wireless) = &wireless {
                *element.append_element("wireless") = wireless.clone();
            }
            continue;
        }
        element.append_element(&key).set_text(&value);
    }
    element
}

/// Replace `<interfaces><name>` in place.
fn put_interface(document: &mut Document, name: &str, element: Element) {
    let interfaces = document.root.child_mut("interfaces");
    if let Some(slot) = interfaces.child_where_mut(name, |_| true) {
        *slot = element;
    }
}

/// Remember the running config for `apply` unless the interface is listed already.
fn record_apply(name: &str, ifcfg: Php, ppps: Php) {
    record_apply_at(&apply_file(), name, ifcfg, ppps);
}

fn record_apply_at(path: &std::path::Path, name: &str, ifcfg: Php, ppps: Php) {
    let mut list = std::fs::read_to_string(path).ok().and_then(|text| phpser::unserialize(&text)).unwrap_or(Php::Arr(Vec::new()));
    if list.get(name).is_none_or(Php::is_empty) {
        list.set(name, Php::Arr(vec![(Key::Str("ifcfg".into()), ifcfg), (Key::Str("ppps".into()), ppps)]));
        let _ = std::fs::write(path, phpser::serialize(&list));
    }
}

fn with_devices(element: &Element, devices: &[String]) -> Php {
    let mut ifcfg = phpser::from_element(element);
    if matches!(ifcfg, Php::Str(_)) {
        ifcfg = Php::Arr(Vec::new());
    }
    ifcfg.set("devices", Php::Arr(devices.iter().enumerate().map(|(index, device)| (Key::Int(index as i64), Php::Str(device.clone()))).collect()));
    ifcfg
}

fn mark_dirty() {
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(dirty_file());
}

/// The POST branch (without `apply`).
fn save(app: &App, live: &Live, name: &str, mut pconfig: Map<String, Value>) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else {
        return json!({"result": "failed", "input_errors": ["config.xml could not be read"]});
    };
    let Some(old) = interface_element(&document, name).cloned() else {
        return json!({"result": "failed", "input_errors": ["Unknown interface."]});
    };
    pconfig.insert("if".into(), json!(text(&old, "if")));
    let ppps_before = phpser::list(&ppps(&document));
    if php::php_empty(pconfig.get("enable")) {
        // Disabled: only enable/lock/descr change, then the new entry is what apply resets.
        let mut element = old.clone();
        if has(&element, "wireless") {
            ifwireless::sync_read(&document, &mut element);
        }
        element.retain_elements(|child| child.name != "enable");
        let lock = !php::php_empty(pconfig.get("lock"));
        element.retain_elements(|child| child.name != "lock" || lock);
        if lock && element.child("lock").is_none() {
            element.append_element("lock").set_text("1");
        }
        let descr = clean_descr(&pconfig.get("descr").map(php::scalar).unwrap_or_default());
        element.child_mut("descr").set_text(&descr);
        put_interface(&mut document, name, element.clone());
        if let Err(message) = crate::store_config(app, &document) {
            return json!({"result": "failed", "input_errors": [message]});
        }
        mark_dirty();
        let devices = real_interface_both(&document, name);
        record_apply(name, with_devices(&element, &devices), ppps_before);
        return json!({"result": "saved"});
    }
    let errors = validate(&document, live, name, &pconfig);
    if !errors.is_empty() {
        return json!({"result": "failed", "input_errors": errors});
    }
    let devices = real_interface_both(&document, name);
    let mut old = old;
    if has(&old, "wireless") {
        ifwireless::prepare_old(&document, live, &mut old, &pconfig);
        ifwireless::fix_keys(&mut pconfig);
    }
    let mut element = new_config(&old, &pconfig);
    if let Some(wireless) = element.child_where_mut("wireless", |_| true) {
        let regdomain = live.wireless.as_ref().map(|wireless| wireless.regdomain.clone()).unwrap_or_default();
        let unset = ifwireless::store(wireless, &pconfig, &regdomain);
        ifwireless::persist(&mut document, &text(&old, "if"), &pconfig);
        ifwireless::sync_write(&mut document, &element, &unset);
    }
    put_interface(&mut document, name, element);
    if let Err(message) = crate::store_config(app, &document) {
        return json!({"result": "failed", "input_errors": [message]});
    }
    record_apply(name, with_devices(&old, &devices), ppps_before);
    mark_dirty();
    json!({"result": "saved"})
}

// ------------------------------------------------------------ POST: apply

/// The `apply` branch's PHP calls, run as the page runs them.
pub const APPLY_PHP: &str = r#"<?php
require_once("config.inc");
require_once("filter.inc");
require_once("system.inc");
require_once("interfaces.inc");
require_once("util.inc");
if (file_exists('/tmp/.interfaces.apply')) {
    $toapplylist = unserialize(file_get_contents('/tmp/.interfaces.apply'), ['allowed_classes' => false]);
    foreach ($toapplylist as $ifapply => $ifcfgo) {
        interface_reset($ifapply, $ifcfgo, isset($ifcfgo['enable']));
        interface_configure(false, $ifapply, true);
    }
    system_routing_configure(false, array_keys($toapplylist));
    filter_configure();
    echo "applied\n";
}
"#;

fn run_apply_php() -> bool {
    let Ok(mut child) = std::process::Command::new(php_binary())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(APPLY_PHP.as_bytes());
    }
    child.wait_with_output().is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains("applied"))
}

/// `if (!empty($pconfig['apply']))`: reset + configure every listed interface,
/// routing, filter, `webgui restart 3`; then clear the dirty flag and the list.
async fn apply(app: &App) -> Value {
    if !dirty_file().exists() {
        // PHP sets "$intput_errors" (sic) here, so nothing is shown.
        return json!({"result": "ok"});
    }
    if apply_file().exists() {
        let _ = tokio::task::spawn_blocking(run_apply_php).await;
        let _ = crate::configd::run(&app.inner.configd_socket, "webgui restart 3").await;
    }
    let _ = std::fs::remove_file(dirty_file());
    let _ = std::fs::remove_file(apply_file());
    json!({"result": "ok"})
}

// ------------------------------------------------------------ menu

/// `OPNsense\Interfaces\Menu\Menu::collect()`: the entries the menu system
/// adds at runtime: `[descr]` per assigned (non-virtual) interface and per
/// interface group under Interfaces (members of a group go under the group),
/// and `<descr> Status` per wireless interface under Interfaces: Wireless.
/// Each item names its parent path (menu keys joined with `.`).
pub fn menu(document: &Document) -> Value {
    let mut targets_if: Vec<(String, String)> = Vec::new();
    let mut targets_gr: Vec<String> = Vec::new();
    let mut targets_wl: Vec<(String, String)> = Vec::new();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let mut sequence: Vec<(String, i64)> = Vec::new();
    let interfaces = php::interfaces(document);
    let put = |list: &mut Vec<(String, String)>, key: &str, value: String| match list.iter_mut().find(|(name, _)| name == key) {
        Some(slot) => slot.1 = value,
        None => list.push((key.to_string(), value)),
    };
    if !interfaces.is_empty() {
        if let Some(ifgroups) = document.root.child("ifgroups") {
            for node in ifgroups.element_children() {
                if empty_text(&text(node, "members")) || !empty_text(&text(node, "nogroup")) {
                    continue;
                }
                let ifname = text(node, "ifname");
                if !empty_text(&text(node, "sequence")) {
                    let value = text(node, "sequence").trim().parse::<i64>().unwrap_or(0);
                    match sequence.iter_mut().find(|(name, _)| *name == ifname) {
                        Some(slot) => slot.1 = value,
                        None => sequence.push((ifname.clone(), value)),
                    }
                }
                put(&mut targets_if, &ifname, ifname.clone());
                if !targets_gr.contains(&ifname) {
                    targets_gr.push(ifname.clone());
                }
                for member in text(node, "members").split([' ', '|', ',']).filter(|member| !member.is_empty()) {
                    match groups.iter_mut().find(|(name, _)| name == member) {
                        Some(slot) => slot.1.push(ifname.clone()),
                        None => groups.push((member.to_string(), vec![ifname.clone()])),
                    }
                }
            }
        }
        for (key, element) in &interfaces {
            let descr = php::describe(key, element);
            if empty_text(&text(element, "virtual")) {
                put(&mut targets_if, key, descr.clone());
            }
            if has(element, "wireless") {
                put(&mut targets_wl, key, descr);
            }
        }
    }
    php::natcasesort(&mut targets_if);
    php::natcasesort(&mut targets_wl);
    let mut items: Vec<Value> = Vec::new();
    let mut order = sequence.iter().map(|(_, value)| *value).max().unwrap_or(0);
    for (key, descr) in &targets_if {
        if targets_gr.contains(key) {
            let seq = sequence.iter().find(|(name, _)| name == key).map(|(_, value)| *value);
            items.push(json!({"parent": "Interfaces", "key": key, "name": format!("[{descr}]"), "icon": "fa-sitemap", "order": seq.unwrap_or_else(|| { order += 1; order - 1 })}));
        } else if !groups.iter().any(|(member, _)| member == key) {
            items.push(json!({"parent": "Interfaces", "key": key, "name": format!("[{descr}]"), "icon": "fa-sitemap", "url": format!("/interfaces.php?if={key}"), "order": order}));
            order += 1;
        }
    }
    for (key, groupings) in &groups {
        let Some(position) = targets_if.iter().position(|(name, descr)| name == key && !descr.is_empty()) else {
            continue;
        };
        for grouping in groupings {
            items.push(json!({
                "parent": format!("Interfaces.{grouping}"), "key": key, "name": format!("[{}]", targets_if[position].1),
                "url": format!("/interfaces.php?if={key}&group={grouping}"), "order": position,
            }));
        }
    }
    for (index, (key, descr)) in targets_wl.iter().enumerate() {
        items.push(json!({"parent": "Interfaces.Wireless", "key": key, "name": format!("{descr} Status"), "url": format!("/status_wireless.php?if={key}"), "order": 100 + index}));
    }
    json!({"items": items})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(ifconfig: Value) -> Live {
        Live { ifconfig, user: Some("root".into()), wireless: None }
    }

    const CONFIG: &str = "<opnsense><system><user><name>root</name><uid>0</uid></user><group><name>admins</name><member>0</member><priv>page-all</priv></group></system>\
        <interfaces><lan><enable>1</enable><if>vtnet0</if><descr>LAN</descr><ipaddr>192.168.1.1</ipaddr><subnet>24</subnet><ipaddrv6>idassoc6</ipaddrv6><track6-interface>wan</track6-interface><track6-prefix-id>0</track6-prefix-id></lan>\
        <wan><enable>1</enable><if>vtnet1</if><ipaddr>dhcp</ipaddr><ipaddrv6>dhcp6</ipaddrv6><dhcp6-ia-pd-len>8</dhcp6-ia-pd-len></wan>\
        <opt1><if>lo1</if><descr>agent_f2_test</descr><spoofmac/></opt1></interfaces>\
        <staticroutes><route><network>10.9.0.0/24</network></route></staticroutes>\
        <OPNsense><Gateways><gateway_item><name>WAN_GW</name><interface>wan</interface><gateway>198.51.100.1</gateway><ipprotocol>inet</ipprotocol></gateway_item></Gateways></OPNsense></opnsense>";

    fn posted(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    #[test]
    fn get_builds_pconfig_like_the_get_branch() {
        let document = Document::parse(CONFIG).unwrap();
        let lan = interface_element(&document, "lan").unwrap().clone();
        let page = get(&document, "lan", &lan, &live(json!({"vtnet0": {"supported_media": ["autoselect"], "is_physical": true}})));
        assert_eq!(page["interface"]["type"], "staticv4");
        assert_eq!(page["interface"]["type6"], "idassoc6");
        assert_eq!(page["interface"]["ipaddrv6"], Value::Null);
        assert_eq!(page["interface"]["idassoc6-interface"], "wan");
        assert_eq!(page["interface"]["track6-prefix-id--hex"], "0");
        assert_eq!(page["interface"]["dhcp6_request_dns"], true);
        assert_eq!(page["interface"]["dhcpoverridemtu"], true);
        assert_eq!(page["track6_interfaces"], json!([{"key": "wan", "descr": "WAN", "dhcpv6_id": "1"}]));
        assert_eq!(page["types4"][1], json!(["staticv4", "Static IPv4"]));
        assert_eq!(page["hwif"], true);
        let wan = interface_element(&document, "wan").unwrap().clone();
        assert_eq!(get(&document, "wan", &wan, &live(Value::Null))["gateways4"], json!([{"name": "WAN_GW", "gateway": "198.51.100.1"}]));
    }

    #[test]
    fn validation_follows_the_post_branch() {
        let document = Document::parse(CONFIG).unwrap();
        let ifconfig = json!({"vtnet1": {"ipv4": [{"ipaddr": "198.51.100.7"}]}, "lo1": {"ipv4": [{"ipaddr": "10.0.0.9"}]}});
        let errors = validate(
            &document,
            &live(ifconfig.clone()),
            "opt1",
            &posted(json!({"if": "lo1", "enable": "yes", "descr": "LAN", "type": "staticv4", "type6": "none", "ipaddr": "198.51.100.7", "subnet": "24", "gateway": "none", "gatewayv6": "none", "mtu": "100", "spoofmac": "zz"})),
        );
        assert_eq!(
            errors,
            [
                "An interface with the specified description already exists.",
                "This IPv4 address is being used by another interface or VIP.",
                "A valid MAC address must be specified.",
                "The MTU must be greater than 576 bytes and less than 65535.",
            ]
        );
        // The device's own address is not "in use"; network/broadcast and static routes are checked.
        let errors = validate(&document, &live(ifconfig.clone()), "opt1", &posted(json!({"if": "lo1", "enable": "yes", "descr": "x", "type": "staticv4", "type6": "none", "ipaddr": "10.9.0.0", "subnet": "24", "gateway": "none", "gatewayv6": "none"})));
        assert_eq!(errors, ["This IPv4 address is the network address and cannot be used", "This IPv4 address conflicts with a Static Route."]);
        let errors = validate(&document, &live(ifconfig.clone()), "opt1", &posted(json!({"if": "lo1", "enable": "yes", "type": "staticv4", "type6": "staticv6", "ipaddr": "", "gateway": "none", "gatewayv6": "none"})));
        assert_eq!(
            errors,
            [
                "The field IPv4 address is required.", "The field Subnet bit count is required.", "The field IPv6 address is required.",
                "The field Subnet bit count is required.",
            ]
        );
        // Track6 on the wan prefix: id 0 is taken by lan, 256 (2^8) is out of range.
        let track = |id: &str| validate(&document, &live(Value::Null), "opt1", &posted(json!({"if": "lo1", "enable": "yes", "type": "none", "type6": "track6", "track6-interface": "wan", "track6-prefix-id--hex": id, "gateway": "none", "gatewayv6": "none"})));
        assert_eq!(track("0"), ["You specified an IPv6 prefix ID that is already in use."]);
        assert_eq!(track("100"), ["You specified an IPv6 prefix ID that is out of range."]);
        assert_eq!(track("zz"), ["You must enter a valid hexadecimal number for the IPv6 prefix ID."]);
        assert!(track("1").is_empty());
        let tunnel = validate(&document, &live(Value::Null), "opt1", &posted(json!({"if": "wg0", "enable": "yes", "type": "dhcp", "type6": "none", "gateway": "none", "gatewayv6": "none"})));
        assert_eq!(tunnel, ["Cannot assign an IP configuration type to a tunnel interface."]);
        let gateway = validate(&document, &live(Value::Null), "opt1", &posted(json!({"if": "lo1", "enable": "yes", "type": "none", "type6": "none", "gateway": "nope", "gatewayv6": "none"})));
        assert_eq!(gateway, ["A valid gateway must be specified."]);
    }

    #[test]
    fn new_config_is_built_in_php_order() {
        let document = Document::parse(CONFIG).unwrap();
        let old = interface_element(&document, "opt1").unwrap();
        let element = new_config(
            old,
            &posted(json!({"if": "lo1", "enable": "yes", "descr": "agent f2-test", "spoofmac": "", "type": "staticv4", "ipaddr": "10.200.0.1", "subnet": "24", "gateway": "none", "type6": "track6", "track6-interface": "wan", "track6-prefix-id--hex": "a", "track6_ifid--hex": "", "mtu": "1400", "hw_settings_overwrite": "yes", "disablevlanhwfilter": "0"})),
        );
        let names: Vec<(String, String)> = element.element_children().map(|child| (child.name.clone(), child.text())).collect();
        let expected: Vec<(String, String)> = [
            ("if", "lo1"), ("descr", "agentf2test"), ("enable", "1"), ("spoofmac", ""), ("mtu", "1400"), ("ipaddr", "10.200.0.1"), ("subnet", "24"),
            ("ipaddrv6", "track6"), ("track6-interface", "wan"), ("track6-prefix-id", "10"), ("hw_settings_overwrite", "1"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        assert_eq!(names, expected);
        let dhcp = new_config(old, &posted(json!({"if": "lo1", "enable": "yes", "type": "dhcp", "type6": "dhcp6", "dhcp6_request_dns": "yes", "dhcp6-ia-pd-len": "0", "dhcpvlanprio": ""})));
        let names: Vec<String> = dhcp.element_children().map(|child| child.name.clone()).collect();
        assert_eq!(&names[..6], ["if", "descr", "enable", "spoofmac", "ipaddr", "dhcphostname"]);
        assert!(names.contains(&"dhcphonourmtu".to_string()) && !names.contains(&"dhcpvlanprio".to_string()));
        assert!(names.contains(&"adv_dhcp6_config_file_override_path".to_string()) && !names.contains(&"dhcp6_norequest_dns".to_string()));
    }

    #[test]
    fn apply_list_keeps_the_first_running_config() {
        let document = Document::parse(CONFIG).unwrap();
        let path = std::env::temp_dir().join(format!("f2-ifapply-{}", crate::tests::uuid_nonce()));
        let old = interface_element(&document, "opt1").unwrap();
        record_apply_at(&path, "opt1", with_devices(old, &real_interface_both(&document, "opt1")), phpser::list(&[]));
        let first = std::fs::read_to_string(&path).unwrap();
        assert_eq!(first, r#"a:1:{s:4:"opt1";a:2:{s:5:"ifcfg";a:4:{s:2:"if";s:3:"lo1";s:5:"descr";s:13:"agent_f2_test";s:8:"spoofmac";s:0:"";s:7:"devices";a:1:{i:0;s:3:"lo1";}}s:4:"ppps";a:0:{}}}"#);
        // A second save before apply keeps the entry; another interface is appended.
        record_apply_at(&path, "opt1", Php::Str("x".into()), phpser::list(&[]));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
        let lan = interface_element(&document, "lan").unwrap();
        record_apply_at(&path, "lan", with_devices(lan, &real_interface_both(&document, "lan")), phpser::list(&[]));
        let both = phpser::unserialize(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(both.get("opt1").is_some() && both.get("lan").and_then(|entry| entry.get("ifcfg")).and_then(|cfg| cfg.get("devices")).is_some());
        let _ = std::fs::remove_file(path);
        assert_eq!(real_interface_both(&document, "wan"), ["vtnet1"]);
    }

    #[test]
    fn menu_lists_assigned_interfaces_by_description() {
        let document = Document::parse(CONFIG).unwrap();
        let listed = menu(&document);
        let names: Vec<&str> = listed["items"].as_array().unwrap().iter().map(|item| item["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["[agent_f2_test]", "[LAN]", "[WAN]"]);
        assert_eq!(listed["items"][1], json!({"parent": "Interfaces", "key": "lan", "name": "[LAN]", "icon": "fa-sitemap", "url": "/interfaces.php?if=lan", "order": 1}));
        // A group with sequence 5 collects its members; the rest follow after the highest sequence.
        let grouped = Document::parse(
            "<o><interfaces><lan><if>a</if><descr>LAN</descr></lan><wan><if>b</if></wan><opt2><if>c</if><descr>Wifi</descr><wireless/></opt2></interfaces><ifgroups><ifgroupentry><ifname>edge</ifname><members>wan opt2</members><sequence>5</sequence></ifgroupentry></ifgroups></o>",
        )
        .unwrap();
        let items = menu(&grouped)["items"].as_array().unwrap().clone();
        let short: Vec<(String, String, String)> = items.iter().map(|item| (item["parent"].as_str().unwrap().into(), item["name"].as_str().unwrap().into(), item["url"].as_str().unwrap_or("").into())).collect();
        assert_eq!(
            short,
            [
                ("Interfaces".into(), "[edge]".into(), "".into()),
                ("Interfaces".into(), "[LAN]".into(), "/interfaces.php?if=lan".into()),
                ("Interfaces.edge".into(), "[WAN]".into(), "/interfaces.php?if=wan&group=edge".into()),
                ("Interfaces.edge".into(), "[Wifi]".into(), "/interfaces.php?if=opt2&group=edge".into()),
                ("Interfaces.Wireless".into(), "Wifi Status".into(), "/status_wireless.php?if=opt2".into()),
            ]
        );
        assert_eq!(items[0]["order"], 5);
        assert_eq!(items[1]["order"], 5);
    }

    fn applied_configd(event: &str) -> &'static str {
        match event {
            "interface list ifconfig" => r#"{"vtnet0":{"ipv4":[{"ipaddr":"192.168.1.1"}]},"ath0_wlan1":{},"ath0_wlan2":{}}"#,
            "webgui restart 3" => "OK\n",
            _ => "",
        }
    }

    /// The LAN-affecting path, proven against a stand-in configd socket and
    /// PHP CLI: save queues the running config in `/tmp/.interfaces.apply` and
    /// marks `interfaces` dirty; apply hands the page's own PHP calls to the
    /// PHP CLI (compared line by line with the 26.7 page's apply branch),
    /// then sends `webgui restart 3`, and clears the marker and the list.
    #[tokio::test]
    async fn save_then_apply_runs_the_pages_php_calls_and_webgui_restart() {
        let stash = super::super::devices::stash_path("x").parent().unwrap().to_path_buf();
        let (php_bin, stdin_seen, apply_seen) = (php_binary(), stash.join("php.stdin"), stash.join("php.apply-seen"));
        for path in [&stdin_seen, &apply_seen, &apply_file(), &dirty_file()] {
            let _ = std::fs::remove_file(path);
        }
        std::fs::write(
            &php_bin,
            format!("#!/bin/sh\ncat > '{}'\ncp '{}' '{}'\necho applied\n", stdin_seen.display(), apply_file().display(), apply_seen.display()),
        )
        .unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&php_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let dir = std::env::temp_dir().join(format!("opn-ifapply-{}", crate::tests::uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        let wireless = "<opt2><if>ath0_wlan1</if><descr>Wifi</descr><enable>1</enable><wireless><mode>bss</mode><standard>11g</standard></wireless></opt2>\
            <opt3><if>ath0_wlan2</if><descr>Guest</descr><wireless><mode>bss</mode><standard>11g</standard><channel>1</channel></wireless></opt3>";
        std::fs::write(&config, CONFIG.replace("</interfaces>", &format!("{wireless}</interfaces>"))).unwrap();
        let (socket, seen, _thread) = crate::tests::fake_configd(applied_configd, 4);
        let app = App::with_socket(config.clone(), opn_model::Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), socket);
        // Nothing dirty yet: PHP shows nothing and runs nothing.
        assert_eq!(crate::tests::send(&app, "POST", "/api/interfaces/legacy_interface/apply/lan", "{}").await, json!({"result": "ok"}));
        let form = r#"{"interface":{"if":"lan","enable":"yes","descr":"LAN","type":"staticv4","ipaddr":"192.168.1.1","subnet":"24","gateway":"none","type6":"none","gatewayv6":"none","spoofmac":"","mtu":"","mss":""}}"#;
        assert_eq!(crate::tests::send(&app, "POST", "/api/interfaces/legacy_interface/set/lan", form).await, json!({"result": "saved"}));
        assert!(dirty_file().exists());
        let queued = std::fs::read_to_string(apply_file()).unwrap();
        assert!(queued.starts_with(r#"a:1:{s:3:"lan";a:2:{s:5:"ifcfg";a:"#) && queued.contains(r#"s:7:"devices";a:1:{i:0;s:6:"vtnet0";}"#), "{queued}");
        // The wireless clone: its block is written in PHP order and the sibling gets the shared settings.
        let wifi = r#"{"interface":{"if":"opt2","enable":"yes","descr":"Wifi","type":"none","type6":"none","gateway":"none","gatewayv6":"none","standard":"11g","protmode":"off","txpower":"","channel":"6","regdomain":"","regcountry":"","reglocation":"","mode":"bss","ssid":"agent-c2-test","key1":"","key2":"","key3":"","key4":"","identity":"","passphrase":"","wpa_mode":"1","wpa_key_mgmt":"WPA-PSK","wpa_eap_method":"PEAP","wpa_eap_p2_auth":"MD5","wpa_eap_cacertref":"","wpa_eap_cltcertref":"","auth_algs":"1","wpa_pairwise":"CCMP TKIP","wpa_group_rekey":"60","wpa_gmk_rekey":"3600","auth_server_addr":"","auth_server_port":"","auth_server_shared_secret":"","auth_server_addr2":"","auth_server_port2":"","auth_server_shared_secret2":""}}"#;
        assert_eq!(crate::tests::send(&app, "POST", "/api/interfaces/legacy_interface/set/opt2", wifi).await, json!({"result": "saved"}));
        let saved = Document::parse(&std::fs::read_to_string(&config).unwrap()).unwrap();
        let opt2 = interface_element(&saved, "opt2").unwrap();
        let names: Vec<&str> = opt2.element_children().map(|child| child.name.as_str()).collect();
        assert_eq!(&names[..4], ["if", "wireless", "descr", "enable"]);
        let block = opt2.child("wireless").unwrap();
        assert_eq!((text(block, "ssid"), text(block, "channel"), text(block, "protmode")), ("agent-c2-test".into(), "6".into(), "off".into()));
        assert_eq!(text(interface_element(&saved, "opt3").unwrap().child("wireless").unwrap(), "channel"), "6");
        let page = crate::tests::send(&app, "GET", "/api/interfaces/legacy_interface/get/opt2", "").await;
        assert_eq!((page["interface"]["ssid"].clone(), page["interface"]["mode"].clone()), (json!("agent-c2-test"), json!("bss")));
        assert_eq!(page["wireless_form"]["base"], "ath0");
        // Apply: the PHP CLI gets the page's calls while the list is still there, then configd.
        assert_eq!(crate::tests::send(&app, "POST", "/api/interfaces/legacy_interface/apply/lan", r#"{"apply":"Apply changes","if":"lan"}"#).await, json!({"result": "ok"}));
        let script = std::fs::read_to_string(&stdin_seen).unwrap();
        assert_eq!(script, APPLY_PHP);
        let handed = std::fs::read_to_string(&apply_seen).unwrap();
        assert!(handed.starts_with(r#"a:2:{s:3:"lan";"#) && handed.contains(&queued[r#"a:1:{"#.len()..queued.len() - 1]), "{handed}");
        let branch = include_str!("../../../testdata/interfaces/php/interfaces-apply-branch.php");
        for call in ["$toapplylist = unserialize(file_get_contents('/tmp/.interfaces.apply'), ['allowed_classes' => false]);", "foreach ($toapplylist as $ifapply => $ifcfgo) {", "interface_reset($ifapply, $ifcfgo, isset($ifcfgo['enable']));", "interface_configure(false, $ifapply, true);", "system_routing_configure(false, array_keys($toapplylist));", "filter_configure();"] {
            assert!(branch.contains(call) && script.contains(call), "{call}");
        }
        assert!(branch.contains("configd_run('webgui restart 3', true);"));
        assert!(!dirty_file().exists() && !apply_file().exists());
        let events = seen.lock().unwrap().clone();
        assert_eq!(events.iter().filter(|event| *event == "webgui restart 3").count(), 1, "{events:?}");
        assert_eq!(events.last().map(String::as_str), Some("webgui restart 3"));
        assert!(handed.contains(r#"s:4:"opt2""#));
        let _ = std::fs::remove_file(&php_bin);
    }

}
