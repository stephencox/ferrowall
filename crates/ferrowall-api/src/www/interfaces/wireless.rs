//! interfaces.php for a wireless interface (one whose config has `<wireless>`): its settings
//! as the GET reads them (the shared settings synced from the radio's other clones first,
//! and the clone made again in the configured mode, as the page does on every GET), the
//! radio's standards and channels (`ifconfig -v … list chan`), each channel's power
//! (`list txpower`), whether it can be an access point or ad-hoc (`list caps`), its antenna
//! sysctls, and the regulatory domains and countries (`/etc/regdomain.xml`, read directly).
//!
//! The POST's checks (the mode, the SSID for an access point, a mode change tested on a
//! temporary clone, the WEP keys, the WPA passphrase) and `$new_config['wireless']`, then
//! the shared settings synced to the radio's other clones.

use std::collections::BTreeMap;

use ferrowall_model::interfaces_inc::{
    config_section, get_real_interface, interface_get_wireless_base, interface_sync_wireless_clones,
};
use ferrowall_model::{Document, Element};
use regex::Regex;
use serde_json::{json, Map, Value};

use super::Form;
use crate::backend::configdp;
use crate::www::legacy::Visit;
use crate::www::legacy_util::{do_input_validation, empty, text, wlan_mode};

/// The wireless settings the GET copies as they are.
const COPY_FIELDS: &[&str] = &[
    "standard",
    "mode",
    "protmode",
    "ssid",
    "channel",
    "txpower",
    "diversity",
    "txantenna",
    "rxantenna",
    "regdomain",
    "regcountry",
    "reglocation",
    "authmode",
    "auth_server_addr",
    "auth_server_port",
    "auth_server_shared_secret",
    "auth_server_addr2",
    "auth_server_port2",
    "auth_server_shared_secret2",
    "mac_acl",
];

const WPA_FIELDS: &[&str] = &[
    "debug_mode",
    "macaddr_acl",
    "auth_algs",
    "wpa_mode",
    "wpa_eap_method",
    "wpa_eap_p2_auth",
    "wpa_key_mgmt",
    "wpa_pairwise",
    "wpa_eap_cacertref",
    "wpa_eap_cltcertref",
    "wpa_group_rekey",
    "wpa_gmk_rekey",
    "identity",
    "passphrase",
    "ext_wpa_sw",
];

fn isset(value: Option<&Value>) -> bool {
    value.is_some_and(|found| !found.is_null())
}

/// `ifconfig … list <what>` through the interfaces helper, as the page reads it.
fn listed(visit: &Visit, device: &str, what: &str) -> String {
    visit.configd(&configdp("ferrowall interfaces list", &[device, what]))
}

/// PHP 8's order of two strings: as numbers when both are numeric, else byte by byte.
fn php_order(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(left), Ok(right))
            if ferrowall_model::is_numeric(a) && ferrowall_model::is_numeric(b) =>
        {
            left.partial_cmp(&right)
                .unwrap_or(std::cmp::Ordering::Equal)
        }
        _ => a.cmp(b),
    }
}

/// `get_wireless_modes($interface)`: each standard's channels, from `list chan`.
pub fn wireless_modes(chan_list: &str) -> BTreeMap<String, Vec<String>> {
    let pattern = r"Channel\s+([^\s]+)\s+:\s+[^\s]+\s+[^\s]+\s+([^\s]+(?:\sht(?:/[^\s]+)?)?)";
    let mut channels: Vec<(String, String)> = Regex::new(pattern)
        .map(|found| {
            found
                .captures_iter(chan_list)
                .map(|caps| (caps[1].to_string(), caps[2].to_string()))
                .collect()
        })
        .unwrap_or_default();
    // array_multisort(): by channel, numbers as numbers, then by mode.
    channels.sort_by(|a, b| php_order(&a.0, &b.0).then_with(|| php_order(&a.1, &b.1)));
    let mut modes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (channel, mode) in channels {
        // "discard possible channel width for now"
        let mode = mode.split('/').next().unwrap_or_default();
        let mode = match mode {
            "11g ht" => "11ng",
            "11a ht" => "11na",
            other => other,
        };
        modes.entry(mode.to_string()).or_default().push(channel);
    }
    modes
}

/// `get_wireless_channel_info($interface)`: each channel's `freq unit@power/reg`.
pub fn channel_info(txpower_list: &str) -> BTreeMap<i64, String> {
    let pattern = r"Channel\s+([^\s]+)\s+:\s+([^\s]+)\s+([^\s]+)\s+([^\s]+)\s+[^\s]+\s+([^\s]+)";
    Regex::new(pattern)
        .map(|found| {
            found
                .captures_iter(txpower_list)
                .map(|caps| {
                    let channel = crate::php::sanitized_int(&caps[1]);
                    (
                        channel,
                        format!("{} {}@{}/{}", &caps[2], &caps[3], &caps[4], &caps[5]),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `test_wireless_capability($if, $cap)`: `drivercaps=<…HOSTAP…>` or `<…IBSS…>`.
pub fn capable(caps_list: &str, cap: &str) -> bool {
    let flag = match cap {
        "hostap" => "HOSTAP",
        "adhoc" => "IBSS",
        _ => return false,
    };
    let pattern = format!("^drivercaps=.*<.*{flag}.*>$");
    Regex::new(&pattern).is_ok_and(|found| caps_list.lines().any(|line| found.is_match(line)))
}

/// `/etc/regdomain.xml`'s regulatory domains (`ID`, name) and countries (`ID`, name, the
/// domain it references), as `parse_xml_regdomain()` gives the form them.
fn regdomain(visit: &Visit) -> (Vec<Value>, Vec<Value>) {
    let parsed = std::fs::read_to_string(&visit.state.regdomain)
        .ok()
        .and_then(|xml| Document::parse(&xml).ok());
    let Some(doc) = parsed else {
        return (Vec::new(), Vec::new());
    };
    let section = |name: &str| -> Vec<Element> {
        doc.root
            .child(name)
            .map(|found| found.elements().cloned().collect())
            .unwrap_or_default()
    };
    let name = |element: &Element| element.child("name").map(Element::text).unwrap_or_default();
    let domains = section("regulatory-domains")
        .iter()
        .filter(|rd| rd.name == "rd")
        .map(|rd| json!([rd.attr("id").unwrap_or_default(), name(rd)]))
        .collect();
    let countries = section("country-codes")
        .iter()
        .filter(|country| country.name == "country")
        .map(|country| {
            let reference = country
                .child("rd")
                .and_then(|rd| rd.attr("ref"))
                .unwrap_or_default();
            json!([
                country.attr("id").unwrap_or_default(),
                name(country),
                reference
            ])
        })
        .collect();
    (domains, countries)
}

/// The GET's wireless part: `$pconfig`'s wireless settings, and what the form lists.
pub fn get(visit: &Visit, name: &str, p: &mut Form) -> Option<Value> {
    let interfaces = config_section(visit.doc, "interfaces");
    let iface = interfaces.get(name)?.clone();
    if !isset(iface.get("wireless")) {
        return None;
    }
    // "Sync first to be sure it displays the actual settings that will be used"
    let mut synced = iface.clone();
    let mut doc = visit.doc.clone();
    interface_sync_wireless_clones(&mut doc, &mut synced, false);
    let device = get_real_interface(visit.doc, name, "all");
    let wireless = synced.get("wireless").cloned().unwrap_or(Value::Null);
    let mode = text(&wireless, "mode");
    // "Get wireless modes": the page makes the clone again in its mode on each GET.
    visit.configd(&configdp(
        "ferrowall interfaces clone",
        &[&device, &text(&synced, "if"), &mode],
    ));
    let base = interface_get_wireless_base(&text(&synced, "if"));
    for key in COPY_FIELDS {
        p.insert(
            (*key).into(),
            wireless.get(*key).cloned().unwrap_or(Value::Null),
        );
    }
    let common = config_section(visit.doc, "wireless");
    let persisted = common
        .get("interfaces")
        .and_then(|radios| radios.get(base.as_str()));
    p.insert("persistcommonwireless".into(), json!(isset(persisted)));
    for (key, path) in [
        ("wme_enable", "wme"),
        ("apbridge_enable", "apbridge"),
        ("hidessid_enable", "hidessid"),
        ("wep_enable", "wep"),
    ] {
        let set = isset(wireless.get(path).and_then(|found| found.get("enable")));
        p.insert(key.into(), json!(set));
    }
    let puremode = if isset(wireless.get("puren").and_then(|found| found.get("enable"))) {
        "11n"
    } else if isset(wireless.get("pureg").and_then(|found| found.get("enable"))) {
        "11g"
    } else {
        "any"
    };
    p.insert("puremode".into(), json!(puremode));
    if let Some(wpa) = wireless.get("wpa").filter(|wpa| wpa.is_object()) {
        for key in WPA_FIELDS {
            p.insert((*key).into(), wpa.get(*key).cloned().unwrap_or(Value::Null));
        }
        let ieee8021x = isset(wpa.get("ieee8021x").and_then(|found| found.get("enable")));
        p.insert("ieee8021x".into(), json!(ieee8021x));
        for key in ["rsn_preauth", "mac_acl_enable", "wpa_strict_rekey"] {
            p.insert(key.into(), json!(isset(wpa.get(key))));
        }
        p.insert("wpa_enable".into(), json!(isset(wpa.get("enable"))));
    }
    let keys: Vec<Value> = match wireless.get("wep").and_then(|wep| wep.get("key")) {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Object(entries)) => entries.values().cloned().collect(),
        _ => Vec::new(),
    };
    if !keys.is_empty() {
        for (at, key) in keys.iter().enumerate() {
            p.insert(
                format!("key{}", at + 1),
                key.get("value").cloned().unwrap_or(Value::Null),
            );
            if isset(key.get("txkey")) {
                p.insert("txkey".into(), json!(at + 1));
            }
        }
        if keys.last().is_some_and(|key| !isset(key.get("txkey"))) {
            p.insert("txkey".into(), json!(1));
        }
    }
    Some(radio_lists(visit, &device, &base))
}

/// What the form lists for the radio: its standards and channels, each channel's power,
/// whether it can be an access point or ad-hoc, its antenna sysctls, the regulatory domains
/// and countries, and the certificates EAP TLS may use.
fn radio_lists(visit: &Visit, device: &str, base: &str) -> Value {
    let modes = wireless_modes(&listed(visit, device, "chan"));
    let info = channel_info(&listed(visit, device, "txpower"));
    let caps = listed(visit, device, "caps");
    let prefix = Regex::new(r"^(.*?)([0-9]*)$")
        .ok()
        .and_then(|split| {
            split
                .captures(base)
                .map(|found| format!("dev.{}.{}", &found[1], &found[2]))
        })
        .unwrap_or_default();
    let names: Vec<String> = ["diversity", "txantenna", "rxantenna"]
        .iter()
        .map(|what| format!("{prefix}.{what}"))
        .collect();
    let sysctl: Value = serde_json::from_str(
        &visit.configd(&configdp("system sysctl values", &[&names.join(",")])),
    )
    .unwrap_or(Value::Null);
    let antennas: Vec<&str> = ["diversity", "txantenna", "rxantenna"]
        .into_iter()
        .filter(|what| sysctl.get(format!("{prefix}.{what}")).is_some())
        .collect();
    let (domains, countries) = regdomain(visit);
    // config_read_array('ca') and ('cert'): the EAP TLS certificates offered.
    let refs = |tag: &str| -> Vec<Value> {
        visit
            .doc
            .root
            .children_named(tag)
            .map(|item| {
                let field = |name: &str| item.child(name).map(Element::text).unwrap_or_default();
                json!([field("refid"), field("descr")])
            })
            .collect()
    };
    json!({
        "cas": refs("ca"),
        "certs": refs("cert"),
        "base": base,
        "modes": modes,
        "channel_info": info,
        "hostap": capable(&caps, "hostap"),
        "adhoc": capable(&caps, "adhoc"),
        "antennas": antennas,
        "regdomains": domains,
        "countries": countries,
    })
}

/// The wireless checks (lines 984-1054 of the page).
pub fn validate(visit: &Visit, name: &str, form: &mut Form, errors: &mut Vec<String>) {
    let interfaces = config_section(visit.doc, "interfaces");
    let Some(iface) = interfaces
        .get(name)
        .filter(|iface| isset(iface.get("wireless")))
    else {
        return;
    };
    let posted = Value::Object(form.clone());
    let get = |key: &str| text(&posted, key);
    let mut required = vec![("mode", "Mode")];
    if get("mode") == "hostap" {
        required.push(("ssid", "SSID"));
    }
    do_input_validation(&posted, &required, visit.catalog, errors);
    // "validations should not even perform temporary actions": a mode change is tried on a
    // test clone when the radio already has another.
    let saved_mode = iface
        .get("wireless")
        .map(|wireless| text(wireless, "mode"))
        .filter(|mode| !mode.is_empty())
        .unwrap_or_else(|| "bss".into());
    if saved_mode != get("mode") {
        let base = interface_get_wireless_base(&text(iface, "if"));
        let wlan0 = format!("{base}_wlan0");
        let details: Value =
            serde_json::from_str(&visit.configd("interface list ifconfig")).unwrap_or(Value::Null);
        let mut count = usize::from(details.get(&wlan0).is_some());
        let common = config_section(visit.doc, "wireless");
        count += match common.get("clone") {
            Some(Value::Array(clones)) => clones
                .iter()
                .filter(|clone| text(clone, "if") == base)
                .count(),
            _ => 0,
        };
        if count > 1 {
            let device = get_real_interface(visit.doc, name, "all");
            let test = format!("{device}_");
            let made = visit.configd(&configdp(
                "ferrowall interfaces clone",
                &[&test, &text(iface, "if"), &get("mode")],
            ));
            if made.trim().is_empty() {
                errors.push(ferrowall_model::sprintf(
                    visit.catalog.gettext("Unable to change mode to %s. You may already have the maximum number of wireless clones supported in this mode."),
                    &[wlan_mode(&get("mode"))],
                ));
            } else {
                visit.configd(&configdp("ferrowall interfaces destroy", &[&test]));
            }
        }
    }
    check_keys(visit, form, errors);
    if !empty(form.get("passphrase")) {
        let length = get("passphrase").len();
        if !(8..=63).contains(&length) {
            errors.push(
                visit
                    .catalog
                    .gettext("The length of the passphrase should be between 8 and 63 characters.")
                    .to_string(),
            );
        }
    }
}

/// The WEP keys' sizes ("loop through keys and enforce size"): a 10- or 12-character hex key
/// gets `0x` in `$pconfig`, which the save reads; a 26-character one gets it in `$_POST`,
/// which it doesn't, so that one is saved as posted (upstream-php-bugs #25).
pub fn check_keys(visit: &Visit, form: &mut Form, errors: &mut Vec<String>) {
    for at in 1..=4 {
        let name = format!("key{at}");
        let key = text(&Value::Object(form.clone()), &name);
        if key.is_empty() || key == "0" {
            continue;
        }
        match key.len() {
            10 | 12 => {
                if !key.to_ascii_lowercase().contains("0x") {
                    form.insert(name, json!(format!("0x{key}")));
                }
            }
            5 | 13 | 26 | 28 => {}
            _ => errors.push(
                visit
                    .catalog
                    .gettext(
                        "Invalid WEP key size. Sizes should be 40 (64) bit keys or 104 (128) bit.",
                    )
                    .to_string(),
            ),
        }
    }
}

/// `$new_config['wireless']` as the save builds it (lines 1229-1336), then the shared
/// settings synced to the radio's other clones.
pub fn store(visit: &mut Visit, form: &Form, new_config: &mut Map<String, Value>) {
    let Some(old) = new_config.get("wireless").cloned() else {
        return;
    };
    let mut wireless = match old {
        Value::Object(entries) => entries,
        _ => Map::new(),
    };
    // The page's checks set an empty mode to bss in the interface's own config, so the
    // saved settings start from it there.
    if empty(wireless.get("mode")) {
        wireless.insert("mode".into(), json!("bss"));
    }
    let posted = Value::Object(form.clone());
    let value = |key: &str| form.get(key).cloned().unwrap_or(Value::Null);
    let flag = |key: &str| json!(!empty(form.get(key)));
    for key in [
        "wpa",
        "wme",
        "wep",
        "hidessid",
        "pureg",
        "puren",
        "ieee8021x",
    ] {
        wireless.insert(key.into(), json!({}));
    }
    for key in ["standard", "mode", "protmode", "ssid"] {
        wireless.insert(key.into(), value(key));
    }
    wireless["hidessid"]["enable"] = flag("hidessid_enable");
    for key in [
        "channel",
        "authmode",
        "txpower",
        "regdomain",
        "regcountry",
        "reglocation",
    ] {
        wireless.insert(key.into(), value(key));
    }
    if !empty(form.get("regcountry")) && !empty(form.get("reglocation")) {
        let (_, countries) = regdomain(visit);
        if let Some(country) = countries
            .iter()
            .find(|country| country[0] == posted["regcountry"])
        {
            wireless.insert("regdomain".into(), country[2].clone());
        }
    }
    for key in ["diversity", "txantenna", "rxantenna"] {
        if isset(form.get(key)) && ferrowall_model::is_numeric(&text(&posted, key)) {
            wireless.insert(key.into(), value(key));
        } else {
            wireless.shift_remove(key);
        }
    }
    wireless.insert("wpa".into(), store_wpa(form));
    for key in [
        "auth_server_addr",
        "auth_server_port",
        "auth_server_shared_secret",
        "auth_server_addr2",
        "auth_server_port2",
        "auth_server_shared_secret2",
    ] {
        wireless.insert(key.into(), value(key));
    }
    wireless["wep"]["enable"] = flag("wep_enable");
    wireless["wme"]["enable"] = flag("wme_enable");
    let puremode = text(&posted, "puremode");
    wireless["pureg"]["enable"] = json!(puremode == "11g");
    wireless["puren"]["enable"] = json!(puremode == "11n");
    wireless.insert(
        "apbridge".into(),
        json!({ "enable": flag("apbridge_enable") }),
    );
    let standard = text(&posted, "standard");
    let turbo = standard == "11g Turbo" || standard == "11a Turbo";
    wireless.insert("turbo".into(), json!({ "enable": turbo }));
    let keys: Vec<Value> = (1..=4)
        .filter(|at| !empty(form.get(&format!("key{at}"))))
        .map(|at| {
            let mut key = json!({ "value": value(&format!("key{at}")) });
            if text(&posted, "txkey") == at.to_string() {
                key["txkey"] = json!(true);
            }
            key
        })
        .collect();
    wireless["wep"]["key"] = Value::Array(keys);
    new_config.insert("wireless".into(), Value::Object(wireless));
    share_settings(visit, form, new_config);
}

/// `$new_config['wireless']['wpa']`, as the save builds it.
fn store_wpa(form: &Form) -> Value {
    let value = |key: &str| form.get(key).cloned().unwrap_or(Value::Null);
    let flag = |key: &str| json!(!empty(form.get(key)));
    let mut wpa = Map::new();
    for key in [
        "macaddr_acl",
        "auth_algs",
        "wpa_mode",
        "wpa_key_mgmt",
        "wpa_eap_method",
        "wpa_eap_p2_auth",
        "wpa_eap_cacertref",
        "wpa_eap_cltcertref",
        "wpa_pairwise",
        "wpa_group_rekey",
        "wpa_gmk_rekey",
        "identity",
        "passphrase",
        "ext_wpa_sw",
    ] {
        wpa.insert(key.into(), value(key));
    }
    wpa.insert("mac_acl_enable".into(), flag("mac_acl_enable"));
    wpa.insert("rsn_preauth".into(), flag("rsn_preauth"));
    wpa.insert("ieee8021x".into(), json!({ "enable": flag("ieee8021x") }));
    wpa.insert("wpa_strict_rekey".into(), flag("wpa_strict_rekey"));
    wpa.insert("debug_mode".into(), flag("debug_mode"));
    wpa.insert("enable".into(), flag("wpa_enable"));
    Value::Object(wpa)
}

/// The radio's shared settings: kept in `<wireless><interfaces>` when "Persist common
/// settings" is ticked, removed when it no longer is, then synced to its other clones.
fn share_settings(visit: &mut Visit, form: &Form, new_config: &mut Map<String, Value>) {
    let mut common = config_section(visit.doc, "wireless");
    let base = interface_get_wireless_base(&text(&Value::Object(new_config.clone()), "if"));
    let persist = !empty(form.get("persistcommonwireless"));
    let persisted = common
        .get("interfaces")
        .and_then(|radios| radios.get(base.as_str()))
        .is_some();
    if let Some(entries) = common.as_object_mut() {
        if persist {
            // config_read_array('wireless', 'interfaces', $wlanbaseif)
            let radios = entries.entry("interfaces").or_insert_with(|| json!({}));
            if !radios.is_object() {
                *radios = json!({});
            }
            if let Some(radios) = radios.as_object_mut() {
                radios.entry(base.clone()).or_insert_with(|| json!({}));
            }
        } else if persisted {
            if let Some(radios) = entries.get_mut("interfaces").and_then(Value::as_object_mut) {
                radios.shift_remove(&base);
            }
        }
        if persist || persisted {
            ferrowall_model::interfaces_inc::set_config_section(visit.doc, "wireless", &common);
        }
    }
    // "quite obscure this... copies parts of the config"
    let mut ifcfg = Value::Object(new_config.clone());
    interface_sync_wireless_clones(visit.doc, &mut ifcfg, true);
    if let Value::Object(entries) = ifcfg {
        *new_config = entries;
    }
}
