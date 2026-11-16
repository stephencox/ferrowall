//! The wireless section of `interfaces.php?if=<name>` (26.7): the "Common
//! wireless configuration" and "Network-specific wireless configuration"
//! tables of a `<wireless>` interface.
//!
//! - GET: `interface_sync_wireless_clones($ifcfg, false)` (shared settings of
//!   a sibling clone, `wireless/interfaces/<base>`, the clone's mode), then
//!   the page's `$pconfig` wireless fields, and the lists the page renders
//!   from live reads: `ifconfig -v <dev> list chan` (standards and channels,
//!   `get_wireless_modes()`), `ifconfig <dev> list txpower`
//!   (`get_wireless_channel_info()`), `ifconfig <dev> list caps`
//!   (`test_wireless_capability()`), `sysctl -i dev.<drv>.<n>.{diversity,
//!   txantenna,rxantenna}` and `/etc/regdomain.xml` (`parse_xml_regdomain()`).
//! - POST: the wireless validation (mode / SSID, the temporary clone on a
//!   mode change, WEP key sizes, passphrase length) and the `$new_config`
//!   wireless block in PHP array order, the persisted common settings and
//!   `interface_sync_wireless_clones($new_config, true)`.

use std::cmp::Ordering;

use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::ifpage::{is_numeric, Live};
use super::legacy;
use super::php;

/// `interface_sync_wireless_clones()`'s `$shared_settings`.
const SHARED: [&str; 11] = ["channel", "diversity", "protmode", "regcountry", "regdomain", "reglocation", "rxantenna", "standard", "turbo", "txantenna", "txpower"];

/// `$std_wl_copy_fieldnames`.
const COPY: [&str; 20] = [
    "standard", "mode", "protmode", "ssid", "channel", "txpower", "diversity", "txantenna", "rxantenna", "regdomain", "regcountry", "reglocation",
    "authmode", "auth_server_addr", "auth_server_port", "auth_server_shared_secret", "auth_server_addr2", "auth_server_port2",
    "auth_server_shared_secret2", "mac_acl",
];

/// `$std_wl_wpa_copy_fieldnames`.
const WPA_COPY: [&str; 15] = [
    "debug_mode", "macaddr_acl", "auth_algs", "wpa_mode", "wpa_eap_method", "wpa_eap_p2_auth", "wpa_key_mgmt", "wpa_pairwise", "wpa_eap_cacertref",
    "wpa_eap_cltcertref", "wpa_group_rekey", "wpa_gmk_rekey", "identity", "passphrase", "ext_wpa_sw",
];

/// `$wlan_modes` (guiconfig.inc).
const WLAN_MODES: [(&str, &str); 3] = [("bss", "Infrastructure (BSS)"), ("adhoc", "Ad-hoc (IBSS)"), ("hostap", "Access Point")];

const REGDOMAIN_XML: &str = "/etc/regdomain.xml";

/// What the page reads from the running system for a wireless interface.
#[derive(Debug, Default, Clone)]
pub struct WirelessLive {
    /// `ifconfig -v <dev> list chan`.
    pub chan: String,
    /// `ifconfig <dev> list txpower`.
    pub txpower: String,
    /// `ifconfig <dev> list caps`.
    pub caps: String,
    /// `sysctl -i dev.<drv>.<n>.diversity .txantenna .rxantenna` (name, value).
    pub sysctl: Vec<(String, String)>,
    /// `/etc/regdomain.xml`.
    pub regdomain: String,
}

impl WirelessLive {
    /// Run the reads the page runs (only on an OPNsense userland).
    pub fn fetch(device: &str) -> WirelessLive {
        let mut live = WirelessLive { regdomain: std::fs::read_to_string(REGDOMAIN_XML).unwrap_or_default(), ..WirelessLive::default() };
        if !legacy::valid_ifname(device) || !cfg!(target_os = "freebsd") {
            return live;
        }
        let run = |program: &str, args: &[&str]| {
            std::process::Command::new(program).args(args).output().map(|output| String::from_utf8_lossy(&output.stdout).into_owned()).unwrap_or_default()
        };
        live.chan = run("/sbin/ifconfig", &["-v", device, "list", "chan"]);
        live.txpower = run("/sbin/ifconfig", &[device, "list", "txpower"]);
        live.caps = run("/sbin/ifconfig", &[device, "list", "caps"]);
        let prefix = sysctl_prefix(legacy::wireless_base(device));
        let names: Vec<String> = ["diversity", "txantenna", "rxantenna"].iter().map(|name| format!("{prefix}.{name}")).collect();
        let mut args = vec!["-i"];
        args.extend(names.iter().map(String::as_str));
        live.sysctl = run("/sbin/sysctl", &args)
            .lines()
            .filter_map(|line| line.split_once(": ").map(|(name, value)| (name.to_string(), value.to_string())))
            .collect();
        live
    }
}

/// `preg_match("/^(.*?)([0-9]*)$/", $wlanbaseif)` → `dev.<driver>.<unit>`.
pub fn sysctl_prefix(base: &str) -> String {
    let unit_at = base.trim_end_matches(|ch: char| ch.is_ascii_digit()).len();
    format!("dev.{}.{}", &base[..unit_at], &base[unit_at..])
}

// ------------------------------------------------------------ PHP array helpers on elements

fn child<'a>(element: &'a Element, path: &[&str]) -> Option<&'a Element> {
    let mut node = element;
    for name in path {
        node = node.child(name)?;
    }
    Some(node)
}

fn isset(element: &Element, path: &[&str]) -> bool {
    child(element, path).is_some()
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// `$array[$name] = <element>` (replaced in place or appended).
fn put_element(parent: &mut Element, value: Element) {
    let name = value.name.clone();
    match parent.child_where_mut(&name, |_| true) {
        Some(slot) => *slot = value,
        None => *parent.append_element(&name) = value,
    }
}

/// `$array[$name] = $value` for a scalar (`None` is PHP `null`, an empty element).
fn put(parent: &mut Element, name: &str, value: Option<&str>) {
    let mut fresh = Element::new(name);
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        fresh.set_text(value);
    }
    put_element(parent, fresh);
}

/// `$array[$name] = $flag`: `Config::fromArray()` skips `false`.
fn put_flag(parent: &mut Element, name: &str, on: bool) {
    if on {
        put(parent, name, Some("1"));
    } else {
        remove(parent, name);
    }
}

/// `$array[$name] = array()`.
fn put_array<'a>(parent: &'a mut Element, name: &str) -> &'a mut Element {
    put_element(parent, Element::new(name));
    parent.child_mut(name)
}

fn remove(parent: &mut Element, name: &str) {
    parent.retain_elements(|node| node.name != name);
}

/// PHP `empty()` of a config element (`toArray()`: text, or the children).
fn element_empty(element: &Element) -> bool {
    !element.has_element_child() && php::php_empty(Some(&Value::String(element.text())))
}

/// PHP 8 `==` / sort order of two strings (numeric strings compare as numbers).
fn php_compare(left: &str, right: &str) -> Ordering {
    match (php_number(left), php_number(right)) {
        (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
        _ => left.cmp(right),
    }
}

fn php_number(text: &str) -> Option<f64> {
    is_numeric(text).then(|| text.trim().parse::<f64>().ok()).flatten()
}

// ------------------------------------------------------------ interface_sync_wireless_clones()

/// Assigned non-virtual interfaces (`legacy_config_get_interfaces(['virtual' => false])`).
fn physical_interfaces(document: &Document) -> Vec<(String, Element)> {
    php::interfaces(document).into_iter().filter(|(_, element)| php::php_empty(Some(&Value::String(text(element, "virtual"))))).collect()
}

fn shared_area<'a>(document: &'a Document, base: &str) -> Option<&'a Element> {
    child(&document.root, &["wireless", "interfaces", base])
}

/// `interface_sync_wireless_clones($ifcfg, false)`: read the shared settings
/// into `$ifcfg` (an interface element with `<wireless>`).
pub fn sync_read(document: &Document, ifcfg: &mut Element) {
    let device = text(ifcfg, "if");
    let base = legacy::wireless_base(&device).to_string();
    for (_, other) in physical_interfaces(document) {
        let other_if = text(&other, "if");
        if base == legacy::wireless_base(&other_if) && device != other_if && isset(&other, &["wireless", "standard"]) {
            let wireless = ifcfg.child_mut("wireless");
            for setting in SHARED {
                match child(&other, &["wireless", setting]) {
                    Some(value) => put_element(wireless, value.clone()),
                    None => remove(wireless, setting),
                }
            }
            break;
        }
    }
    if let Some(shared) = shared_area(document, &base).filter(|shared| !element_empty(shared)) {
        let wireless = ifcfg.child_mut("wireless");
        for setting in SHARED {
            if let Some(value) = shared.child(setting) {
                put_element(wireless, value.clone());
            }
        }
    }
    if device.contains("_wlan") {
        if let Some(clone) = document.root.child("wireless").into_iter().flat_map(|wireless| wireless.children_named("clone")).find(|clone| text(clone, "cloneif") == device) {
            let mode = clone.child("mode").map(Element::text);
            put(ifcfg.child_mut("wireless"), "mode", mode.as_deref());
        }
    }
}

/// `interface_sync_wireless_clones($new_config, true)`: write the shared
/// settings of `ifcfg` to the sibling clones, the shared area (when it is
/// not empty) and the clone's mode. `unset` lists the shared settings that
/// are PHP `null` in `$new_config` (not `isset`).
pub fn sync_write(document: &mut Document, ifcfg: &Element, unset: &[&str]) {
    let device = text(ifcfg, "if");
    let base = legacy::wireless_base(&device).to_string();
    let value_of = |setting: &str| child(ifcfg, &["wireless", setting]).filter(|_| !unset.contains(&setting)).cloned();
    let siblings: Vec<String> = physical_interfaces(document)
        .into_iter()
        .filter(|(_, other)| {
            let other_if = text(other, "if");
            base == legacy::wireless_base(&other_if) && device != other_if
        })
        .map(|(key, _)| key)
        .collect();
    for key in siblings {
        let Some(other) = document.root.child_where_mut("interfaces", |_| true).and_then(|interfaces| interfaces.child_where_mut(&key, |_| true)) else {
            continue;
        };
        for setting in SHARED {
            match value_of(setting) {
                Some(value) => put_element(other.child_mut("wireless"), value),
                None => {
                    if let Some(wireless) = other.child_where_mut("wireless", |_| true) {
                        remove(wireless, setting);
                    }
                }
            }
        }
    }
    if shared_area(document, &base).is_some_and(|shared| !element_empty(shared)) {
        let shared = document.root.child_mut("wireless").child_mut("interfaces").child_mut(&base);
        for setting in SHARED {
            match value_of(setting) {
                Some(value) => put_element(shared, value),
                None => remove(shared, setting),
            }
        }
    }
    if device.contains("_wlan") {
        let mode = child(ifcfg, &["wireless", "mode"]).map(Element::text);
        if let Some(wireless) = document.root.child_where_mut("wireless", |_| true) {
            if let Some(clone) = wireless.child_where_mut("clone", |clone| text(clone, "cloneif") == device) {
                put(clone, "mode", mode.as_deref());
            }
        }
    }
}

// ------------------------------------------------------------ GET

/// `get_wireless_modes()`: standard → channels, from `ifconfig -v list chan`.
pub fn wireless_modes(chan_list: &str) -> Vec<(String, Vec<String>)> {
    // preg_match_all('/Channel\s+([^\s]+)\s+:\s+[^\s]+\s+[^\s]+\s+([^\s]+(?:\sht(?:\/[^\s]+)?)?)/')
    let mut channels: Vec<(String, String)> = Vec::new();
    let mut from = 0;
    while let Some(found) = chan_list[from..].find("Channel") {
        let start = from + found;
        match channel_match(chan_list, start + "Channel".len(), 3) {
            Some((end, tokens)) => {
                let mut mode = tokens[3].clone();
                let rest = &chan_list[end..];
                let mut tail = 0;
                let mut chars = rest.char_indices();
                if let Some((_, first)) = chars.next() {
                    if first.is_whitespace() && rest[first.len_utf8()..].starts_with("ht") {
                        tail = first.len_utf8() + 2;
                        if rest[tail..].starts_with('/') {
                            let extra = rest[tail + 1..].find(char::is_whitespace).unwrap_or(rest.len() - tail - 1);
                            if extra > 0 {
                                tail += 1 + extra;
                            }
                        }
                    }
                }
                mode.push_str(&rest[..tail]);
                channels.push((tokens[0].clone(), mode));
                from = end + tail;
            }
            None => from = start + 1,
        }
    }
    // array_multisort($interface_channels): by channel, then mode.
    channels.sort_by(|a, b| php_compare(&a.0, &b.0).then_with(|| php_compare(&a.1, &b.1)));
    let mut modes: Vec<(String, Vec<String>)> = Vec::new();
    for (channel, info) in channels {
        let mode = match info.split('/').next().unwrap_or("") {
            "11g ht" => "11ng".to_string(),
            "11a ht" => "11na".to_string(),
            other => other.to_string(),
        };
        match modes.iter_mut().find(|(name, _)| *name == mode) {
            Some((_, list)) => list.push(channel),
            None => modes.push((mode, vec![channel])),
        }
    }
    modes.sort_by(|a, b| php_compare(&a.0, &b.0));
    modes
}

/// After `Channel`: `\s+(\S+)\s+:` then `count` more `\s+(\S+)` tokens (the
/// first of them is the frequency, kept in the list). Returns the end offset
/// and `[channel, tok1, .., tokN]`.
fn channel_match(text: &str, mut at: usize, count: usize) -> Option<(usize, Vec<String>)> {
    let skip_space = |at: &mut usize| -> bool {
        let rest = &text[*at..];
        let trimmed = rest.trim_start();
        let moved = rest.len() - trimmed.len();
        *at += moved;
        moved > 0
    };
    let token = |at: &mut usize| -> Option<String> {
        let rest = &text[*at..];
        let len = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if len == 0 {
            return None;
        }
        *at += len;
        Some(rest[..len].to_string())
    };
    if !skip_space(&mut at) {
        return None;
    }
    let channel = token(&mut at)?;
    if !skip_space(&mut at) || !text[at..].starts_with(':') {
        return None;
    }
    at += 1;
    let mut tokens = vec![channel];
    for _ in 0..count {
        if !skip_space(&mut at) {
            return None;
        }
        tokens.push(token(&mut at)?);
    }
    Some((at, tokens))
}

/// `get_wireless_channel_info()`: channel → "freq MHz@max/reg".
pub fn channel_info(txpower: &str) -> Vec<(String, String)> {
    // '/Channel\s+([^\s]+)\s+:\s+([^\s]+)\s+([^\s]+)\s+([^\s]+)\s+[^\s]+\s+([^\s]+)/'
    let mut info: Vec<(String, String)> = Vec::new();
    let mut from = 0;
    while let Some(found) = txpower[from..].find("Channel") {
        let start = from + found;
        match channel_match(txpower, start + "Channel".len(), 5) {
            Some((end, tokens)) => {
                let value = format!("{} {}@{}/{}", tokens[1], tokens[2], tokens[3], tokens[5]);
                match info.iter_mut().find(|(channel, _)| *channel == tokens[0]) {
                    Some(slot) => slot.1 = value,
                    None => info.push((tokens[0].clone(), value)),
                }
                from = end;
            }
            None => from = start + 1,
        }
    }
    info.sort_by(|a, b| php_compare(&a.0, &b.0));
    info
}

/// `test_wireless_capability($if, $cap)` over `ifconfig <dev> list caps`.
pub fn has_capability(caps: &str, cap: &str) -> bool {
    let flag = match cap {
        "hostap" => "HOSTAP",
        "adhoc" => "IBSS",
        _ => return false,
    };
    caps.lines().any(|line| {
        line.strip_prefix("drivercaps=").is_some_and(|rest| {
            rest.ends_with('>') && rest.find('<').is_some_and(|open| rest[open + 1..rest.len() - 1].contains(flag))
        })
    })
}

/// A country of `/etc/regdomain.xml`: (id, name, regulatory domain ref).
type Country = (String, String, String);

/// `parse_xml_regdomain()`: regulatory domains (id, name) and countries.
pub fn regdomains(xml: &str) -> (Vec<(String, String)>, Vec<Country>) {
    let Ok(document) = Document::parse(xml) else {
        return (Vec::new(), Vec::new());
    };
    let domains = document
        .root
        .child("regulatory-domains")
        .map(|node| node.children_named("rd").map(|rd| (rd.attr("id").unwrap_or("").to_string(), text(rd, "name"))).collect())
        .unwrap_or_default();
    let countries = document
        .root
        .child("country-codes")
        .map(|node| {
            node.children_named("country")
                .map(|country| {
                    let reference = country.child("rd").and_then(|rd| rd.attr("ref")).unwrap_or("").to_string();
                    (country.attr("id").unwrap_or("").to_string(), text(country, "name"), reference)
                })
                .collect()
        })
        .unwrap_or_default();
    (domains, countries)
}

/// The GET branch's wireless `$pconfig` fields (from the synced interface).
pub fn pconfig(document: &Document, ifcfg: &Element) -> Map<String, Value> {
    let mut config = Map::new();
    let empty = Element::new("wireless");
    let wireless = ifcfg.child("wireless").unwrap_or(&empty);
    let base = legacy::wireless_base(&text(ifcfg, "if")).to_string();
    let value = |node: Option<&Element>| node.map(|node| Value::String(node.text())).unwrap_or(Value::Null);
    for field in COPY {
        config.insert(field.into(), value(wireless.child(field)));
    }
    config.insert("persistcommonwireless".into(), json!(shared_area(document, &base).is_some()));
    for (key, node) in [("wme_enable", "wme"), ("apbridge_enable", "apbridge"), ("hidessid_enable", "hidessid"), ("wep_enable", "wep")] {
        config.insert(key.into(), json!(isset(wireless, &[node, "enable"])));
    }
    let puremode = if isset(wireless, &["puren", "enable"]) {
        "11n"
    } else if isset(wireless, &["pureg", "enable"]) {
        "11g"
    } else {
        "any"
    };
    config.insert("puremode".into(), json!(puremode));
    if let Some(wpa) = wireless.child("wpa").filter(|wpa| wpa.has_element_child()) {
        for field in WPA_COPY {
            config.insert(field.into(), value(wpa.child(field)));
        }
        config.insert("ieee8021x".into(), json!(isset(wpa, &["ieee8021x", "enable"])));
        config.insert("rsn_preauth".into(), json!(isset(wpa, &["rsn_preauth"])));
        config.insert("mac_acl_enable".into(), json!(isset(wpa, &["mac_acl_enable"])));
        config.insert("wpa_strict_rekey".into(), json!(isset(wpa, &["wpa_strict_rekey"])));
        config.insert("wpa_enable".into(), json!(isset(wpa, &["enable"])));
    }
    let keys: Vec<&Element> = wireless.child("wep").map(|wep| wep.children_named("key").collect()).unwrap_or_default();
    if keys.iter().any(|key| !element_empty(key)) || keys.len() > 1 {
        for (index, key) in keys.iter().enumerate() {
            config.insert(format!("key{}", index + 1), value(key.child("value")));
            if key.child("txkey").is_some() {
                config.insert("txkey".into(), json!(index + 1));
            }
        }
        // PHP looks at the last key only after the loop.
        if keys.last().is_some_and(|key| key.child("txkey").is_none()) {
            config.insert("txkey".into(), json!(1));
        }
    }
    config
}

/// The lists the wireless tables render (`$wl_modes`, channels, antenna
/// sysctls, regulatory data, capabilities, CAs and client certificates).
pub fn form(document: &Document, ifcfg: &Element, live: &WirelessLive) -> Value {
    let device = text(ifcfg, "if");
    let base = legacy::wireless_base(&device).to_string();
    let modes = wireless_modes(&live.chan);
    let has = |standard: &str| modes.iter().any(|(name, _)| name == standard);
    let info = channel_info(&live.txpower);
    let mut chanlist: Vec<(String, Vec<String>)> = Vec::new();
    for (standard, channels) in &modes {
        for channel in channels {
            match chanlist.iter_mut().find(|(name, _)| name == channel) {
                Some((_, list)) => {
                    if !list.contains(standard) {
                        list.push(standard.clone());
                    }
                }
                None => chanlist.push((channel.clone(), vec![standard.clone()])),
            }
        }
    }
    chanlist.sort_by(|a, b| php_compare(&a.0, &b.0));
    let channels: Vec<Value> = chanlist
        .iter()
        .map(|(channel, standards)| {
            let detail = info.iter().find(|(name, _)| name == channel).map(|(_, value)| format!(" ({value})")).unwrap_or_default();
            json!([channel, format!("{channel} - {}{detail}", standards.join(", "))])
        })
        .collect();
    let prefix = sysctl_prefix(&base);
    let sysctl = |name: &str| live.sysctl.iter().any(|(key, _)| *key == format!("{prefix}.{name}"));
    let puremode = if has("11ng") || has("11na") {
        "select"
    } else if has("11g") {
        "checkbox"
    } else {
        "none"
    };
    let (domains, countries) = regdomains(&live.regdomain);
    let modes_offered: Vec<Value> = WLAN_MODES
        .iter()
        .filter(|(mode, _)| *mode == "bss" || has_capability(&live.caps, mode))
        .map(|(mode, label)| json!([mode, label]))
        .collect();
    let cas: Vec<Value> = document.root.children_named("ca").map(|ca| json!([text(ca, "refid"), text(ca, "descr")])).collect();
    let certs: Vec<Value> = document.root.children_named("cert").filter(|cert| cert.child("prv").is_some()).map(|cert| json!([text(cert, "refid"), text(cert, "descr")])).collect();
    json!({
        "base": base,
        "standards": modes.iter().map(|(name, _)| json!([name, format!("802.{name}")])).collect::<Vec<_>>(),
        "protmode": has("11g"),
        "channels": channels,
        "antenna": {"diversity": sysctl("diversity"), "txantenna": sysctl("txantenna"), "rxantenna": sysctl("rxantenna")},
        "regdomains": domains.iter().map(|(id, name)| json!([id, name])).collect::<Vec<_>>(),
        "countries": countries.iter().map(|(id, name, reference)| json!([id, format!("{name} ({id} {})", reference.to_uppercase())])).collect::<Vec<_>>(),
        "modes": modes_offered,
        "puremode": puremode,
        "puremode_11g": has("11g"),
        "cas": cas,
        "certs": certs,
    })
}

// ------------------------------------------------------------ POST

fn posted(pconfig: &Map<String, Value>, key: &str) -> Option<String> {
    pconfig.get(key).filter(|value| !value.is_null()).map(php::scalar)
}

fn posted_empty(pconfig: &Map<String, Value>, key: &str) -> bool {
    php::php_empty(pconfig.get(key))
}

/// `does_interface_exist("{$wlanbaseif}_wlan0") ? 1 : 0` plus the configured clones of the base.
fn clone_count(document: &Document, live: &Live, base: &str) -> usize {
    let wlan0 = format!("{base}_wlan0");
    let exists = live.ifconfig.as_object().is_some_and(|devices| devices.contains_key(&wlan0));
    let clones = document.root.child("wireless").map(|wireless| wireless.children_named("clone").filter(|clone| text(clone, "if") == base).count()).unwrap_or(0);
    usize::from(exists) + clones
}

/// The wireless part of the POST validation; the temporary `<dev>_` clone of
/// a mode change runs like the page's (`_interfaces_wlan_clone()` then
/// `legacy_interface_destroy()`).
pub fn validate(document: &Document, live: &Live, ifcfg: &Element, pconfig: &Map<String, Value>, errors: &mut Vec<String>) {
    let mode = posted(pconfig, "mode").unwrap_or_default();
    let mut required = vec![("mode", "Mode")];
    if mode == "hostap" {
        required.push(("ssid", "SSID"));
    }
    super::ifpage::input_validation_map(pconfig, &required, errors);
    let device = text(ifcfg, "if");
    let current = text(child(ifcfg, &["wireless"]).unwrap_or(&Element::new("wireless")), "mode");
    let current = if current.is_empty() || current == "0" { "bss".to_string() } else { current };
    if current != mode && clone_count(document, live, legacy::wireless_base(&device)) > 1 {
        let probe = format!("{device}_");
        // `_interfaces_wlan_clone()` falls back to `bss` for an empty mode.
        let clone_mode = if mode.is_empty() { "bss" } else { mode.as_str() };
        if cfg!(target_os = "freebsd") && legacy::wlan_clone(&probe, &device, clone_mode) {
            let _ = legacy::ifconfig(&[probe, "destroy".into()]);
        } else {
            let label = WLAN_MODES.iter().find(|(name, _)| *name == mode).map(|(_, label)| *label).unwrap_or("");
            errors.push(format!("Unable to change mode to {label}. You may already have the maximum number of wireless clones supported in this mode."));
        }
    }
    for index in 1..=4 {
        let key = format!("key{index}");
        if posted_empty(pconfig, &key) {
            continue;
        }
        if ![5, 10, 12, 13, 26, 28].contains(&posted(pconfig, &key).unwrap_or_default().len()) {
            errors.push("Invalid WEP key size. Sizes should be 40 (64) bit keys or 104 (128) bit.".into());
        }
    }
    if !posted_empty(pconfig, "passphrase") {
        let length = posted(pconfig, "passphrase").unwrap_or_default().len();
        if !(8..=63).contains(&length) {
            errors.push("The length of the passphrase should be between 8 and 63 characters.".into());
        }
    }
}

/// What the validation changes on the stored interface before the save
/// copies it: an empty mode becomes `bss`, and a mode change of a base with
/// more than one clone is written at once.
pub fn prepare_old(document: &Document, live: &Live, old: &mut Element, pconfig: &Map<String, Value>) {
    let device = text(old, "if");
    let wireless = old.child_mut("wireless");
    if php::php_empty(Some(&Value::String(text(wireless, "mode")))) {
        put(wireless, "mode", Some("bss"));
    }
    let mode = posted(pconfig, "mode").unwrap_or_default();
    if text(wireless, "mode") != mode && clone_count(document, live, legacy::wireless_base(&device)) > 1 {
        put(wireless, "mode", Some(&mode));
    }
}

/// The validation rewrites 10 and 12 character WEP keys in `$pconfig` with a
/// `0x` prefix (a 26 character key is written to `$_POST` only, so it is
/// stored as typed).
pub fn fix_keys(pconfig: &mut Map<String, Value>) {
    for index in 1..=4 {
        let key = format!("key{index}");
        if posted_empty(pconfig, &key) {
            continue;
        }
        let value = posted(pconfig, &key).unwrap_or_default();
        if matches!(value.len(), 10 | 12) && !value.to_lowercase().contains("0x") {
            pconfig.insert(key, json!(format!("0x{value}")));
        }
    }
}

/// The save branch's wireless block on `$new_config['wireless']` (a copy of
/// the stored one), in PHP array order. Returns the shared settings that are
/// `null` in `$new_config` (for `sync_write`).
pub fn store(wireless: &mut Element, pconfig: &Map<String, Value>, regdomain_xml: &str) -> Vec<&'static str> {
    let p = |key: &str| posted(pconfig, key);
    let on = |key: &str| !posted_empty(pconfig, key);
    for name in ["wpa", "wme", "wep", "hidessid", "pureg", "puren", "ieee8021x"] {
        put_array(wireless, name);
    }
    for key in ["standard", "mode", "protmode", "ssid"] {
        put(wireless, key, p(key).as_deref());
    }
    put_flag(wireless.child_mut("hidessid"), "enable", on("hidessid_enable"));
    for key in ["channel", "authmode", "txpower", "regdomain", "regcountry", "reglocation"] {
        put(wireless, key, p(key).as_deref());
    }
    let mut unset: Vec<&'static str> = ["standard", "protmode", "channel", "txpower", "regdomain", "regcountry", "reglocation"].into_iter().filter(|key| p(key).is_none()).collect();
    if on("regcountry") && on("reglocation") {
        let country = p("regcountry").unwrap_or_default();
        if let Some((_, _, reference)) = regdomains(regdomain_xml).1.into_iter().find(|(id, _, _)| *id == country) {
            put(wireless, "regdomain", Some(&reference));
            unset.retain(|key| *key != "regdomain");
        }
    }
    for key in ["diversity", "txantenna", "rxantenna"] {
        match p(key).filter(|value| is_numeric(value)) {
            Some(value) => put(wireless, key, Some(&value)),
            None => {
                remove(wireless, key);
                unset.push(match key {
                    "diversity" => "diversity",
                    "txantenna" => "txantenna",
                    _ => "rxantenna",
                });
            }
        }
    }
    {
        let wpa = wireless.child_mut("wpa");
        for key in [
            "macaddr_acl", "auth_algs", "wpa_mode", "wpa_key_mgmt", "wpa_eap_method", "wpa_eap_p2_auth", "wpa_eap_cacertref", "wpa_eap_cltcertref",
            "wpa_pairwise", "wpa_group_rekey", "wpa_gmk_rekey", "identity", "passphrase", "ext_wpa_sw",
        ] {
            put(wpa, key, p(key).as_deref());
        }
        put_flag(wpa, "mac_acl_enable", on("mac_acl_enable"));
        put_flag(wpa, "rsn_preauth", on("rsn_preauth"));
        let ieee8021x = put_array(wpa, "ieee8021x");
        put_flag(ieee8021x, "enable", on("ieee8021x"));
        put_flag(wpa, "wpa_strict_rekey", on("wpa_strict_rekey"));
        put_flag(wpa, "debug_mode", on("debug_mode"));
        put_flag(wpa, "enable", on("wpa_enable"));
    }
    for key in ["auth_server_addr", "auth_server_port", "auth_server_shared_secret", "auth_server_addr2", "auth_server_port2", "auth_server_shared_secret2"] {
        put(wireless, key, p(key).as_deref());
    }
    put_flag(wireless.child_mut("wep"), "enable", on("wep_enable"));
    put_flag(wireless.child_mut("wme"), "enable", on("wme_enable"));
    let puremode = p("puremode").unwrap_or_default();
    put_flag(wireless.child_mut("pureg"), "enable", on("puremode") && puremode == "11g");
    put_flag(wireless.child_mut("puren"), "enable", on("puremode") && puremode == "11n");
    let apbridge = put_array(wireless, "apbridge");
    put_flag(apbridge, "enable", on("apbridge_enable"));
    let standard = p("standard").unwrap_or_default();
    let turbo = put_array(wireless, "turbo");
    put_flag(turbo, "enable", standard == "11g Turbo" || standard == "11a Turbo");
    // `$new_config['wireless']['wep']['key'] = array()` then one `[] = $newkey` per key;
    // an empty list is written as an empty <key/>.
    let wep = wireless.child_mut("wep");
    remove(wep, "key");
    let txkey = p("txkey").unwrap_or_default();
    let mut written = 0;
    for index in 1..=4 {
        let key = format!("key{index}");
        if posted_empty(pconfig, &key) {
            continue;
        }
        let entry = wep.append_element("key");
        entry.append_element("value").set_text(&p(&key).unwrap_or_default());
        if php_compare(&txkey, &index.to_string()) == Ordering::Equal && !txkey.is_empty() {
            entry.append_element("txkey").set_text("1");
        }
        written += 1;
    }
    if written == 0 {
        wep.append_element("key");
    }
    unset
}

/// The persisted common settings: `config_read_array('wireless', 'interfaces', $base)`
/// when the box is set, otherwise the shared entry is removed.
pub fn persist(document: &mut Document, device: &str, pconfig: &Map<String, Value>) {
    let base = legacy::wireless_base(device).to_string();
    if !posted_empty(pconfig, "persistcommonwireless") {
        document.root.child_mut("wireless").child_mut("interfaces").child_mut(&base);
    } else if shared_area(document, &base).is_some() {
        if let Some(interfaces) = document.root.child_where_mut("wireless", |_| true).and_then(|wireless| wireless.child_where_mut("interfaces", |_| true)) {
            remove(interfaces, &base);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ifconfig -v ath0_wlan1 list chan` in the layout FreeBSD's ifieee80211.c prints (no wlan on the guest to record from).
    const CHAN: &str = "Channel   1 : 2412       MHz 11b\nChannel   1 : 2412       MHz 11g\nChannel   1 : 2412       MHz 11g ht/20\nChannel   1 : 2412       MHz 11g ht/40+\n\
Channel   6 : 2437       MHz 11b\nChannel   6 : 2437       MHz 11g\nChannel   6 : 2437       MHz 11g ht/20\n\
Channel  11 : 2462       MHz 11b\nChannel  11 : 2462       MHz 11g\n\
Channel  36 : 5180       MHz 11a\nChannel  36 : 5180       MHz 11a ht/20\nChannel  36 : 5180       MHz 11a ht/40+\n\
Channel 100 : 5500*D     MHz 11a\n";
    /// `ifconfig ath0_wlan1 list txpower`.
    const TXPOWER: &str = "Channel   1 : 2412 MHz 20.0 reg 30  Channel   6 : 2437 MHz 20.0 reg 30\nChannel  11 : 2462 MHz 20.0 reg 30  Channel  36 : 5180 MHz 17.0 reg 23\nChannel 100 : 5500 MHz 17.0 reg 20\n";
    const CAPS: &str = "drivercaps=6f85edc1<STA,FF,TURBOP,IBSS,HOSTAP,AHDEMO,TXPMGT,SHSLOT,SHPREAMBLE,MONITOR,MBSS,WPA1,WPA2,BURST,WME,WDS,TXFRAG>\ncryptocaps=1f<WEP,TKIP,AES,AES_CCM,TKIPMIC>\nhtcaps=701ce<CHWIDTH40,SHORTGI40,DELBA,MAXAMSDU/3839,DSSSCCK40>\n";

    const CONFIG: &str = "<opnsense><interfaces>\
        <lan><if>vtnet0</if><descr>LAN</descr><enable>1</enable></lan>\
        <opt1><if>ath0_wlan1</if><descr>Wifi</descr><enable>1</enable><wireless><mode>hostap</mode><ssid>office</ssid><standard>11g</standard><channel>6</channel>\
          <wpa><enable>1</enable><wpa_mode>2</wpa_mode><wpa_key_mgmt>WPA-PSK</wpa_key_mgmt><passphrase>secret-pass</passphrase><wpa_pairwise>CCMP</wpa_pairwise><ieee8021x/></wpa>\
          <wme><enable>1</enable></wme><hidessid/><wep><key><value>abcde</value></key><key><value>0x0102030405</value><txkey>1</txkey></key></wep><pureg><enable>1</enable></pureg></wireless></opt1>\
        <opt2><if>ath0_wlan2</if><descr>Guest</descr><wireless><mode>bss</mode><standard>11a</standard><channel>36</channel><txpower>10</txpower></wireless></opt2>\
        </interfaces><wireless><clone><if>ath0</if><cloneif>ath0_wlan1</cloneif><mode>hostap</mode></clone><clone><if>ath0</if><cloneif>ath0_wlan2</cloneif><mode>bss</mode></clone>\
        <interfaces><ath0><channel>11</channel><standard>11ng</standard></ath0></interfaces></wireless>\
        <ca><refid>ca1</refid><descr>Root CA</descr></ca><cert><refid>c1</refid><descr>client</descr><prv>x</prv></cert><cert><refid>c2</refid><descr>nokey</descr></cert></opnsense>";

    fn regdomain_xml() -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/interfaces/regdomain.xml")).unwrap()
    }

    fn live() -> Live {
        Live { ifconfig: json!({"ath0_wlan1": {}, "ath0_wlan2": {}}), user: Some("root".into()), wireless: None }
    }

    fn opt(document: &Document, name: &str) -> Element {
        document.root.child("interfaces").unwrap().child(name).unwrap().clone()
    }

    #[test]
    fn modes_channels_and_caps_follow_the_page_helpers() {
        let modes = wireless_modes(CHAN);
        let names: Vec<&str> = modes.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["11a", "11b", "11g", "11na", "11ng"]);
        assert_eq!(modes[0].1, ["36", "100"]);
        // 11g ht/20 and ht/40+ both count as 11ng (the page keeps the duplicate).
        assert_eq!(modes[4].1, ["1", "1", "6"]);
        let info = channel_info(TXPOWER);
        assert_eq!(info[0], ("1".to_string(), "2412 MHz@20.0/30".to_string()));
        assert_eq!(info.iter().map(|(channel, _)| channel.as_str()).collect::<Vec<_>>(), ["1", "6", "11", "36", "100"]);
        assert!(has_capability(CAPS, "hostap") && has_capability(CAPS, "adhoc") && !has_capability(CAPS, "monitor"));
        assert!(!has_capability("drivercaps=1<STA>\n", "hostap"));
        assert_eq!(sysctl_prefix("ath0"), "dev.ath.0");
        assert_eq!(sysctl_prefix("run10"), "dev.run.10");
    }

    #[test]
    fn regdomain_lists_come_from_the_freebsd_file() {
        let (domains, countries) = regdomains(&regdomain_xml());
        assert_eq!(domains.len(), 19);
        assert_eq!(domains[0], ("debug".to_string(), "DEBUG".to_string()));
        assert_eq!(countries.len(), 113);
        assert_eq!(countries[0], ("AL".to_string(), "Albania".to_string(), "none".to_string()));
        assert!(countries.iter().any(|(id, _, reference)| id == "US" && reference == "fcc"));
    }

    #[test]
    fn get_reads_shared_settings_and_renders_the_lists() {
        let document = Document::parse(CONFIG).unwrap();
        let mut ifcfg = opt(&document, "opt1");
        sync_read(&document, &mut ifcfg);
        // The sibling (opt2 has a standard) gives standard/channel/txpower, the shared area overrides.
        let wireless = ifcfg.child("wireless").unwrap();
        assert_eq!(text(wireless, "standard"), "11ng");
        assert_eq!(text(wireless, "channel"), "11");
        assert_eq!(text(wireless, "txpower"), "10");
        let config = pconfig(&document, &ifcfg);
        assert_eq!(config["mode"], "hostap");
        assert_eq!(config["ssid"], "office");
        assert_eq!(config["persistcommonwireless"], true);
        assert_eq!(config["wme_enable"], true);
        assert_eq!(config["hidessid_enable"], false);
        assert_eq!(config["puremode"], "11g");
        assert_eq!(config["wpa_enable"], true);
        assert_eq!(config["passphrase"], "secret-pass");
        assert_eq!(config["ieee8021x"], false);
        assert_eq!((config["key1"].clone(), config["key2"].clone(), config["txkey"].clone()), (json!("abcde"), json!("0x0102030405"), json!(2)));
        assert_eq!(config["authmode"], Value::Null);
        let lists = form(&document, &ifcfg, &WirelessLive { chan: CHAN.into(), txpower: TXPOWER.into(), caps: CAPS.into(), sysctl: vec![("dev.ath.0.diversity".into(), "1".into())], regdomain: regdomain_xml() });
        assert_eq!(lists["base"], "ath0");
        assert_eq!(lists["standards"][0], json!(["11a", "802.11a"]));
        assert_eq!(lists["channels"][0], json!(["1", "1 - 11b, 11g, 11ng (2412 MHz@20.0/30)"]));
        assert_eq!(lists["channels"][3], json!(["36", "36 - 11a, 11na (5180 MHz@17.0/23)"]));
        assert_eq!(lists["modes"], json!([["bss", "Infrastructure (BSS)"], ["adhoc", "Ad-hoc (IBSS)"], ["hostap", "Access Point"]]));
        assert_eq!(lists["antenna"], json!({"diversity": true, "txantenna": false, "rxantenna": false}));
        assert_eq!(lists["puremode"], "select");
        assert_eq!(lists["protmode"], true);
        assert_eq!(lists["cas"], json!([["ca1", "Root CA"]]));
        assert_eq!(lists["certs"], json!([["c1", "client"]]));
        assert!(lists["countries"].as_array().unwrap().iter().any(|item| item == &json!(["US", "United States (US FCC)"])));
        // Without a channel list: no standards, no protection-mode select, no minimum-standard row, BSS only.
        let bare = form(&document, &ifcfg, &WirelessLive::default());
        assert_eq!((bare["standards"].clone(), bare["protmode"].clone(), bare["puremode"].clone()), (json!([]), json!(false), json!("none")));
        assert_eq!(bare["modes"], json!([["bss", "Infrastructure (BSS)"]]));
    }

    #[test]
    fn validation_matches_the_post_branch() {
        let document = Document::parse(CONFIG).unwrap();
        let ifcfg = opt(&document, "opt1");
        let run = |value: Value| {
            let mut errors = Vec::new();
            validate(&document, &live(), &ifcfg, value.as_object().unwrap(), &mut errors);
            errors
        };
        assert_eq!(run(json!({"mode": "hostap", "ssid": ""})), ["The field SSID is required."]);
        // A mode change on a base with two clones probes a `<dev>_` clone first (refused off FreeBSD).
        assert_eq!(
            run(json!({"mode": ""})),
            ["The field Mode is required.", "Unable to change mode to . You may already have the maximum number of wireless clones supported in this mode."]
        );
        assert_eq!(run(json!({"mode": "bss"})), ["Unable to change mode to Infrastructure (BSS). You may already have the maximum number of wireless clones supported in this mode."]);
        assert_eq!(
            run(json!({"mode": "hostap", "ssid": "x", "key1": "abc", "key2": "abcde", "key3": "0123456789abcdef0123456789", "key4": "0", "passphrase": "short"})),
            ["Invalid WEP key size. Sizes should be 40 (64) bit keys or 104 (128) bit.", "The length of the passphrase should be between 8 and 63 characters."]
        );
        assert!(run(json!({"mode": "hostap", "ssid": "x", "passphrase": "longenough"})).is_empty());
        let mut keys = json!({"key1": "0102030405", "key2": "0x01020304", "key3": "0123456789abcdef0123456789", "key4": "abcde"}).as_object().unwrap().clone();
        fix_keys(&mut keys);
        assert_eq!(Value::Object(keys), json!({"key1": "0x0102030405", "key2": "0x01020304", "key3": "0123456789abcdef0123456789", "key4": "abcde"}));
    }

    #[test]
    fn save_writes_the_wireless_block_in_php_order_and_syncs_the_clones() {
        let mut document = Document::parse(CONFIG).unwrap();
        let mut old = opt(&document, "opt1");
        let form = json!({
            "persistcommonwireless": "yes", "standard": "11na", "protmode": "off", "txpower": "", "channel": "36", "diversity": "", "regdomain": "",
            "regcountry": "US", "reglocation": "indoor", "mode": "hostap", "ssid": "office2", "puremode": "11n", "apbridge_enable": "yes", "wme_enable": "yes",
            "key1": "", "key2": "abcde", "key3": "", "key4": "", "txkey": "2", "wpa_enable": "yes", "identity": "", "passphrase": "longenough",
            "wpa_mode": "2", "wpa_key_mgmt": "WPA-PSK", "wpa_eap_method": "PEAP", "wpa_eap_p2_auth": "MD5", "wpa_eap_cacertref": "", "wpa_eap_cltcertref": "",
            "auth_algs": "1", "wpa_pairwise": "CCMP", "wpa_group_rekey": "60", "wpa_gmk_rekey": "3600", "auth_server_addr": "", "auth_server_port": "",
            "auth_server_shared_secret": "", "auth_server_addr2": "", "auth_server_port2": "", "auth_server_shared_secret2": ""
        });
        let pconfig = form.as_object().unwrap().clone();
        prepare_old(&document, &live(), &mut old, &pconfig);
        let mut wireless = old.child("wireless").unwrap().clone();
        let unset = store(&mut wireless, &pconfig, &regdomain_xml());
        let names: Vec<&str> = wireless.element_children().map(|node| node.name.as_str()).collect();
        // Existing keys keep their place, new ones follow in assignment order.
        assert_eq!(
            names,
            [
                "mode", "ssid", "standard", "channel", "wpa", "wme", "hidessid", "wep", "pureg", "puren", "ieee8021x", "protmode", "authmode", "txpower",
                "regdomain", "regcountry", "reglocation", "auth_server_addr", "auth_server_port", "auth_server_shared_secret", "auth_server_addr2",
                "auth_server_port2", "auth_server_shared_secret2", "apbridge", "turbo",
            ]
        );
        assert_eq!(text(&wireless, "regdomain"), "fcc");
        assert_eq!(text(&wireless, "ssid"), "office2");
        let wpa = wireless.child("wpa").unwrap();
        let wpa_names: Vec<&str> = wpa.element_children().map(|node| node.name.as_str()).collect();
        assert_eq!(
            wpa_names,
            [
                "macaddr_acl", "auth_algs", "wpa_mode", "wpa_key_mgmt", "wpa_eap_method", "wpa_eap_p2_auth", "wpa_eap_cacertref", "wpa_eap_cltcertref",
                "wpa_pairwise", "wpa_group_rekey", "wpa_gmk_rekey", "identity", "passphrase", "ext_wpa_sw", "ieee8021x", "enable",
            ]
        );
        assert!(!wpa.child("ieee8021x").unwrap().has_element_child());
        assert_eq!(text(wireless.child("puren").unwrap(), "enable"), "1");
        assert!(wireless.child("pureg").unwrap().child("enable").is_none());
        let wep = wireless.child("wep").unwrap();
        assert!(wep.child("enable").is_none());
        let keys: Vec<(String, bool)> = wep.children_named("key").map(|key| (text(key, "value"), key.child("txkey").is_some())).collect();
        assert_eq!(keys, [("abcde".to_string(), true)]);
        assert!(unset.contains(&"diversity") && !unset.contains(&"txpower") && !unset.contains(&"regdomain"));
        // Persist + sync: the sibling and the (non-empty) shared area get the shared settings, the clone its mode.
        let device = text(&old, "if");
        persist(&mut document, &device, &pconfig);
        let mut ifcfg = old.clone();
        *ifcfg.child_mut("wireless") = wireless;
        sync_write(&mut document, &ifcfg, &unset);
        let sibling = document.root.child("interfaces").unwrap().child("opt2").unwrap().child("wireless").unwrap().clone();
        assert_eq!((text(&sibling, "standard"), text(&sibling, "channel"), text(&sibling, "regdomain")), ("11na".into(), "36".into(), "fcc".into()));
        assert_eq!(text(&sibling, "mode"), "bss");
        assert!(sibling.child("turbo").is_some() && sibling.child("diversity").is_none());
        let shared = shared_area(&document, "ath0").unwrap();
        assert_eq!(text(shared, "standard"), "11na");
        let clone = document.root.child("wireless").unwrap().children_named("clone").next().unwrap();
        assert_eq!(text(clone, "mode"), "hostap");
        // Clearing the box removes the shared entry.
        persist(&mut document, &device, &Map::new());
        assert!(shared_area(&document, "ath0").is_none());
    }

    #[test]
    fn an_empty_wep_list_is_an_empty_key_element_and_mode_defaults_to_bss() {
        let document = Document::parse("<o><interfaces><opt1><if>ath0</if><wireless/></opt1></interfaces></o>").unwrap();
        let mut old = opt(&document, "opt1");
        let pconfig = json!({"mode": "bss", "standard": "11g"}).as_object().unwrap().clone();
        prepare_old(&document, &live(), &mut old, &pconfig);
        assert_eq!(text(old.child("wireless").unwrap(), "mode"), "bss");
        let mut wireless = old.child("wireless").unwrap().clone();
        store(&mut wireless, &pconfig, "");
        let wep = wireless.child("wep").unwrap();
        assert_eq!(wep.children_named("key").count(), 1);
        assert!(!wep.child("key").unwrap().has_element_child());
        assert!(wireless.child("turbo").is_some_and(|turbo| !turbo.has_element_child()));
    }
}
