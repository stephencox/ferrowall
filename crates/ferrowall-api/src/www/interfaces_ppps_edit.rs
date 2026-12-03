//! `www/interfaces_ppps_edit.php`: a Point-to-Point link's edit page. The GET is each link's
//! values as the page reads them (the per-port lists split, the password and init string
//! decoded), a new link's (the next free `ptpid`), the serial ports (`serial_devices()`:
//! `/dev/cua*`, read directly, with configd's `dev.u3g` modems) and the other ports
//! (`get_interface_list()`, the enabled interfaces, the VLANs). The POST is the page's
//! validation per link type, in its order, then the link as the page builds it; after the
//! save, each enabled interface on the link is reconfigured through the interfaces helper
//! (`interface_ppps_configure()`).
//!
//! The page's `ptpid` is a hidden field taken as posted, as 26.7 takes it.

use base64::Engine;
use ferrowall_model::interfaces_inc::{
    config_section, get_configured_interface_with_descr, get_interface_list,
};
use ferrowall_model::{sprintf, Error};
use serde_json::{json, Map, Value};

use super::interfaces_common::radios;
use super::interfaces_common::{field, posted_id};
use super::interfaces_ppps::{ppps, put_ppps};
use super::legacy::{Page, Saved, Step, Visit, Write};
use super::legacy_util::{do_input_validation, empty, is_domain, is_ipaddr, list, text};

pub const PAGE: Page = Page {
    name: "interfaces_ppps_edit.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// The link types the page offers.
pub const PTP_TYPES: &[(&str, &str)] = &[
    ("ppp", "PPP"),
    ("pppoe", "PPPoE"),
    ("pptp", "PPTP"),
    ("l2tp", "L2TP"),
];

const COPY_FIELDS: &[&str] = &[
    "ptpid",
    "type",
    "username",
    "idletimeout",
    "descr",
    "simpin",
    "pin-wait",
    "apn",
    "apnum",
    "phone",
    "connect-timeout",
    "provider",
    "hostuniq",
];
const EXPLODE_FIELDS: &[&str] = &[
    "mtu",
    "mru",
    "mrru",
    "bandwidth",
    "localip",
    "gateway",
    "subnet",
    "ports",
    "remotenet",
];
const BOOL_FIELDS: &[&str] = &[
    "ondemand",
    "shortseq",
    "acfcomp",
    "protocomp",
    "vjcomp",
    "tcpmssfix",
];

fn base64_text(encoded: &str) -> String {
    let decoded = crate::php::base64_decode(encoded).unwrap_or_default();
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The GET's `$pconfig` for a link (or, for a new one, an empty array with `ptpid` set).
fn pconfig(ppp: Option<&Value>, next: usize) -> Value {
    let get = |key: &str| {
        ppp.and_then(|ppp| ppp.get(key))
            .filter(|value| !value.is_null())
    };
    let mut p = Map::new();
    for key in COPY_FIELDS {
        p.insert((*key).into(), get(key).cloned().unwrap_or(Value::Null));
    }
    for key in EXPLODE_FIELDS {
        let parts: Vec<Value> = get(key)
            .map(|value| {
                crate::php::string(value)
                    .split(',')
                    .map(|part| json!(part))
                    .collect()
            })
            .unwrap_or_default();
        p.insert((*key).into(), Value::Array(parts));
    }
    for key in BOOL_FIELDS {
        p.insert((*key).into(), json!(get(key).is_some()));
    }
    for key in ["password", "initstr"] {
        let decoded = get(key).map(|value| base64_text(&crate::php::string(value)));
        p.insert(key.into(), decoded.map_or(Value::Null, Value::String));
    }
    if p["ptpid"].is_null() {
        p.insert("ptpid".into(), json!(next.to_string()));
    }
    Value::Object(p)
}

/// `interfaces_ptpid_next()`: the first id from 0 no link has (`==`, so `"00"` is 0).
fn ptpid_next(links: &[Value]) -> usize {
    (0..)
        .find(|id: &usize| {
            !links
                .iter()
                .any(|ppp| crate::php::loose_eq(&id.to_string(), &field(ppp, "ptpid")))
        })
        .unwrap_or_default()
}

/// `serial_devices()`: `/dev/cua?[0-9]` then `/dev/cua?[0-9].[0-9]` (glob's brace order,
/// each sorted), a modem's `dev.u3g` details where its `ttyname` is the port's.
fn serial_devices(visit: &Visit) -> Vec<Value> {
    let answer: Value =
        serde_json::from_str(&visit.configd("system sysctl values dev.u3g")).unwrap_or(Value::Null);
    let mut modems: Vec<(String, Map<String, Value>)> = Vec::new();
    for (key, value) in answer.as_object().into_iter().flatten() {
        let line = format!("{key}: {}", crate::php::string(value));
        let Some(port) = line
            .split('.')
            .nth(2)
            .filter(|part| part.parse::<f64>().is_ok())
        else {
            continue;
        };
        let at = match modems.iter().position(|(found, _)| found == port) {
            Some(at) => at,
            None => {
                modems.push((port.to_string(), Map::new()));
                modems.len() - 1
            }
        };
        let modem = &mut modems[at].1;
        if let Some((_, descr)) = line.split_once("%desc:") {
            modem.insert("descr".into(), json!(descr));
        } else if let Some((_, info)) = line.split_once("%pnpinfo:") {
            for prop in info.split(' ') {
                let parts: Vec<&str> = prop.split('=').collect();
                if let [name, value] = parts[..] {
                    modem.insert(name.into(), json!(value));
                }
            }
        }
    }
    let names: Vec<String> = std::fs::read_dir(&visit.state.dev_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let matches = |dotted: bool| {
        let mut found: Vec<&String> = names
            .iter()
            .filter(|name| {
                let bytes = name.as_bytes();
                let tail = bytes.get(5..).unwrap_or_default();
                name.starts_with("cua")
                    && bytes.len() >= 5
                    && bytes[4].is_ascii_digit()
                    && if dotted {
                        tail.len() == 2 && tail[0] == b'.' && tail[1].is_ascii_digit()
                    } else {
                        tail.is_empty()
                    }
            })
            .collect();
        found.sort();
        found
    };
    let mut ports = Vec::new();
    for name in matches(false).into_iter().chain(matches(true)) {
        let device = format!("/dev/{name}");
        let tty = name
            .split_once("cua")
            .map(|(_, rest)| rest.split('.').next().unwrap_or_default())
            .unwrap_or_default();
        let modem = modems
            .iter()
            .find(|(_, modem)| modem.get("ttyname").map(crate::php::string).as_deref() == Some(tty))
            .map(|(_, modem)| modem.clone());
        let descr = modem
            .and_then(|modem| modem.get("descr").cloned())
            .unwrap_or_else(|| json!(""));
        ports.push(json!({"port": device, "descr": descr}));
    }
    ports
}

/// The ports offered after the serial ones: `get_interface_list()` merged with the enabled
/// interfaces and the VLANs, by key, each with the device's MAC where it is one.
fn port_list(visit: &Visit) -> Vec<Value> {
    let details: Value =
        serde_json::from_str(&visit.configd("interface list ifconfig")).unwrap_or(Value::Null);
    let mut ports: Map<String, Value> = get_interface_list(&details, &radios(visit))
        .into_iter()
        .map(|(name, info)| {
            let mac = info.get("mac").cloned().unwrap_or(Value::Null);
            (name, mac)
        })
        .collect();
    for name in get_configured_interface_with_descr(visit.doc).keys() {
        ports.insert(name.clone(), Value::Null);
    }
    let vlans = config_section(visit.doc, "vlans");
    let items = match vlans.get("vlan") {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    for vlan in items {
        ports.insert(field(&vlan, "vlanif"), Value::Null);
    }
    ports
        .into_iter()
        .map(|(name, mac)| json!({"port": name, "mac": mac}))
        .collect()
}

/// The link `?id=` names, or a new one, as the page fills `$pconfig`: only that link's
/// settings (and its password) go to the browser.
fn get(visit: &Visit) -> Result<Value, Error> {
    let links = ppps(visit.doc);
    let next = ptpid_next(&links);
    let id = posted_id(&visit.query, links.len());
    Ok(json!({
        "id": id,
        "pconfig": pconfig(id.and_then(|id| links.get(id)), next),
        "serial": serial_devices(visit),
        "ports": port_list(visit),
        "types": PTP_TYPES.iter().map(|(kind, label)| json!([kind, label])).collect::<Vec<_>>(),
    }))
}

/// `is_numericint()` of a posted string: one or more digits.
fn is_numericint(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `$value < 576` as PHP 8 compares a posted string with an int: as numbers when the string
/// is numeric (whitespace around it allowed), else as strings.
fn below_576(text: &str) -> bool {
    let trimmed = text.trim();
    let numeric = trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '+' | '-' | 'e' | 'E'))
        && trimmed.chars().any(|c| c.is_ascii_digit());
    match trimmed.parse::<f64>() {
        Ok(number) if numeric => number < 576.0,
        _ => text < "576",
    }
}

/// The page's required fields for the link type, `None` for no type it knows.
fn required(kind: &str, ondemand: bool) -> Option<Vec<(&'static str, &'static str)>> {
    let ports = ("ports", "Link Interface(s)");
    let user = [("username", "Username"), ("password", "Password")];
    match kind {
        "ppp" => Some(vec![ports, ("phone", "Phone Number")]),
        "pppoe" => {
            let mut fields = vec![ports, user[0], user[1]];
            if ondemand {
                fields.push(("ondemand", "Dial on demand"));
            }
            Some(fields)
        }
        "l2tp" | "pptp" => {
            let mut fields = vec![
                ports,
                user[0],
                user[1],
                ("localip", "Local IP address"),
                ("subnet", "Subnet"),
                ("gateway", "Remote IP address"),
            ];
            // 26.7.10 adds `remotenet` to the fields but not to their labels, which
            // do_input_validation() pairs by position: each later field takes the label
            // after its own, the last none (upstream-php-bugs #78).
            if ondemand {
                fields.push(("remotenet", "Dial on demand"));
                fields.push(("ondemand", "Idle timeout value"));
                fields.push(("idletimeout", ""));
            } else {
                fields.push(("remotenet", ""));
            }
            Some(fields)
        }
        _ => None,
    }
}

/// A chosen port's field, the test that refuses its value, and the message.
type PortCheck = (&'static str, fn(&str) -> bool, &'static str);

/// The page's checks of each chosen port's values, in its order.
const PORT_CHECKS: [PortCheck; 8] = [
    (
        "localip",
        |v| !is_ipaddr(v),
        "A valid local IP address must be specified for %s.",
    ),
    (
        "gateway",
        |v| !is_ipaddr(v),
        "A valid gateway IP address must be specified for %s.",
    ),
    (
        "bandwidth",
        |v| !is_numericint(v),
        "The bandwidth value for %s must be an integer.",
    ),
    // 26.7.10: the sizes must be integers, then at least 576.
    (
        "mtu",
        |v| !is_numericint(v),
        "The MTU for %s must be an integer.",
    ),
    (
        "mru",
        |v| !is_numericint(v),
        "The MRU for %s must be an integer.",
    ),
    (
        "mrru",
        |v| !is_numericint(v),
        "The MRRU for %s must be an integer.",
    ),
    (
        "mtu",
        below_576,
        "The MTU for %s must be greater than 576 bytes.",
    ),
    (
        "mru",
        below_576,
        "The MRU for %s must be greater than 576 bytes.",
    ),
];

fn validate(visit: &Visit, post: &Value, ports: &[String]) -> Vec<String> {
    let catalog = visit.catalog;
    let kind = text(post, "type");
    let mut errors = Vec::new();
    match required(&kind, !empty(post.get("ondemand"))) {
        Some(fields) => do_input_validation(post, &fields, catalog, &mut errors),
        None => errors.push(catalog.gettext("Please choose a Link Type.").to_string()),
    }
    if kind == "ppp" && ports.len() > 1 {
        errors.push(catalog.gettext("Multilink connections (MLPPP) using the PPP link type is not currently supported. Please select only one Link Interface.").to_string());
    }
    let provider = text(post, "provider");
    if !empty(post.get("provider")) && !is_domain(&provider, false) {
        errors.push(
            catalog
                .gettext("The Service name contains invalid characters.")
                .to_string(),
        );
    }
    let idle = text(post, "idletimeout");
    if !idle.is_empty() && !is_numericint(&idle) {
        errors.push(
            catalog
                .gettext("The idle timeout value must be an integer.")
                .to_string(),
        );
    }
    // 26.7.10: any posted text (or list entry) with a line break, by its field name.
    for (key, value) in post.as_object().into_iter().flatten() {
        let entries = match value {
            Value::Array(items) => items.clone(),
            other => vec![other.clone()],
        };
        for entry in entries {
            if entry
                .as_str()
                .is_some_and(|text| text.contains(['\n', '\r']))
            {
                errors.push(sprintf(
                    catalog.gettext("The %s field contains invalid characters."),
                    &[key],
                ));
            }
        }
    }
    let at = |name: &str, index: usize| list(post, name).get(index).cloned().unwrap_or_default();
    for (index, port) in ports.iter().enumerate() {
        for (name, bad, message) in PORT_CHECKS {
            let value = at(name, index);
            if !crate::php::empty_text(&value) && bad(&value) {
                errors.push(sprintf(catalog.gettext(message), &[port]));
            }
        }
    }
    errors
}

/// The link as the page builds it, in its keys' order.
fn build(post: &Value, ports: &[String]) -> Value {
    let posted = |name: &str| post.get(name).cloned().unwrap_or(Value::Null);
    let filled = |name: &str| !empty(post.get(name));
    let encode =
        |name: &str| json!(base64::engine::general_purpose::STANDARD.encode(text(post, name)));
    let kind = text(post, "type");
    let mut ppp = Map::new();
    ppp.insert("ptpid".into(), posted("ptpid"));
    ppp.insert("type".into(), posted("type"));
    ppp.insert("if".into(), json!(format!("{kind}{}", text(post, "ptpid"))));
    ppp.insert("ports".into(), json!(ports.join(",")));
    ppp.insert("username".into(), posted("username"));
    ppp.insert("password".into(), encode("password"));
    ppp.insert("ondemand".into(), json!(filled("ondemand")));
    if filled("idletimeout") {
        ppp.insert("idletimeout".into(), posted("idletimeout"));
    }
    if filled("descr") {
        ppp.insert("descr".into(), posted("descr"));
    }
    // "Loop through fields associated with a individual link/port"
    let port_data = |name: &str| -> String {
        let values = list(post, name);
        (0..ports.len())
            .filter_map(|index| values.get(index).cloned())
            .collect::<Vec<_>>()
            .join(",")
    };
    match kind.as_str() {
        "ppp" => {
            if filled("initstr") {
                ppp.insert("initstr".into(), encode("initstr"));
            }
            if filled("simpin") {
                ppp.insert("simpin".into(), posted("simpin"));
                ppp.insert("pin-wait".into(), posted("pin-wait"));
            }
            if filled("apn") {
                ppp.insert("apn".into(), posted("apn"));
                ppp.insert("apnum".into(), posted("apnum"));
            }
            ppp.insert("phone".into(), posted("phone"));
            ppp.insert("localip".into(), json!(port_data("localip")));
            ppp.insert("gateway".into(), json!(port_data("gateway")));
            if filled("connect-timeout") {
                ppp.insert("connect-timeout".into(), posted("connect-timeout"));
            }
        }
        // 26.7.10: PPPoE falls through to the PPTP and L2TP addresses.
        "pppoe" | "pptp" | "l2tp" => {
            if kind == "pppoe" {
                ppp.insert("provider".into(), posted("provider"));
                if filled("hostuniq") {
                    ppp.insert("hostuniq".into(), posted("hostuniq"));
                }
            }
            for name in ["localip", "subnet", "gateway", "remotenet"] {
                ppp.insert(name.into(), json!(port_data(name)));
            }
        }
        _ => {}
    }
    for name in ["shortseq", "acfcomp", "protocomp", "vjcomp", "tcpmssfix"] {
        ppp.insert(name.into(), json!(filled(name)));
    }
    for name in ["bandwidth", "mtu", "mru", "mrru"] {
        ppp.insert(name.into(), json!(port_data(name)));
    }
    Value::Object(ppp)
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let mut links = ppps(visit.doc);
    let id = posted_id(post, links.len());
    let ports = list(post, "ports");
    let errors = validate(visit, post, &ports);
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let ppp = build(post, &ports);
    let device = field(&ppp, "if");
    match id {
        Some(id) => links[id] = ppp,
        None => links.push(ppp),
    }
    put_ppps(visit.doc, links);
    let interfaces = config_section(visit.doc, "interfaces");
    // 26.7.10: configd's `interface ppp configure` for the first interface on the link, once
    // the save succeeded.
    let steps = get_configured_interface_with_descr(visit.doc)
        .keys()
        .find(|name| field(&interfaces[name.as_str()], "if") == device)
        .map(|name| Step::configd("interface ppp configure", &[name]))
        .into_iter()
        .collect();
    Saved::Page {
        answer: json!({"result": "saved", "savemsg": null}),
        write: Some(Write::Default),
        steps,
    }
}
