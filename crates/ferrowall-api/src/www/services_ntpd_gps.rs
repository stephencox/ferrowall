//! `www/services_ntpd_gps.php`: Services: Network Time: GPS. The GET is the page's
//! `$pconfig` (each stored field or null, the init commands decoded) and the serial ports
//! the page lists. The POST checks the stratum (it lets 17 through though its message says
//! 0..16: upstream-php-bugs.md), stores `prefer` inverted ("on" when unticked), writes
//! `<ntpd><gps>` anew from the fields that aren't empty with the init commands base64'd,
//! and restarts ntpd. Init commands posted as a list are PHP's TypeError: nothing saved.

use base64::Engine;
use ferrowall_model::{Element, Error};
use serde_json::{json, Map, Value};

use super::legacy::{section, Page, Saved, Step, Visit, Write};
use super::legacy_util::{above, below, empty, serial_ports, text};

pub const PAGE: Page = Page {
    name: "services_ntpd_gps.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `$copy_fields`, in the page's order.
const COPY_FIELDS: [&str; 16] = [
    "port", "type", "speed", "nmea", "fudge1", "fudge2", "stratum", "prefer", "noselect", "flag1",
    "flag2", "flag3", "flag4", "subsec", "refid", "initcmd",
];

/// The GET of the GPS and PPS pages: each of `fields` as stored under `<ntpd><kind>`, or
/// null, and the serial ports.
pub(super) fn stored(visit: &Visit, kind: &str, fields: &[&str]) -> (Map<String, Value>, Value) {
    let section = visit
        .doc
        .root
        .child("ntpd")
        .and_then(|ntpd| ntpd.child(kind));
    let mut pconfig = Map::new();
    for field in fields {
        let value = section
            .and_then(|section| section.child(field))
            .map(Element::text);
        pconfig.insert((*field).to_string(), json!(value));
    }
    (pconfig, json!(serial_ports(&visit.state.dev_dir)))
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let (mut pconfig, ports) = stored(visit, "gps", &COPY_FIELDS);
    let initcmd = pconfig
        .get("initcmd")
        .and_then(Value::as_str)
        .and_then(crate::php::base64_decode)
        .unwrap_or_default();
    pconfig.insert("initcmd".into(), json!(String::from_utf8_lossy(&initcmd)));
    Ok(json!({"pconfig": pconfig, "serialports": ports}))
}

/// The GPS and PPS pages' stratum check: set, and above 17, below 0 or not a number.
pub(super) fn stratum_errors(visit: &Visit, post: &Value) -> Vec<String> {
    let value = text(post, "stratum");
    if !empty(post.get("stratum"))
        && (above(&value, 17) || below(&value, 0) || !ferrowall_model::is_numeric(&value))
    {
        vec![visit
            .catalog
            .gettext("Clock stratum must be a number in the range 0..16")
            .to_string()]
    } else {
        Vec::new()
    }
}

/// `$config['ntpd'][$kind] = $section`: the new section in the old one's place, or last.
pub(super) fn replace(visit: &mut Visit, kind: &str, section_items: Vec<(String, String)>) {
    let mut fresh = Element::new(kind);
    for (key, value) in section_items {
        fresh.append_element(&key).set_text(&value);
    }
    let ntpd = section(visit.doc, "ntpd");
    let node = ferrowall_model::Node::Element(fresh);
    match ntpd
        .children
        .iter_mut()
        .find(|existing| matches!(existing, ferrowall_model::Node::Element(e) if e.name == kind))
    {
        Some(slot) => *slot = node,
        None => ntpd.children.push(node),
    }
    ntpd.children.retain({
        let mut seen = false;
        move |node| {
            let named = matches!(node, ferrowall_model::Node::Element(e) if e.name == kind);
            let keep = !(named && seen);
            seen |= named;
            keep
        }
    });
}

/// A copied field as the config stores it: text, or an item per element for a list.
pub(super) fn copied(fields: &[&str], post: &Value) -> Vec<(String, String)> {
    let mut items = Vec::new();
    for field in fields {
        match post.get(*field) {
            Some(value) if !empty(Some(value)) => match value {
                Value::Array(list) => items.extend(
                    list.iter()
                        .map(|item| ((*field).to_string(), crate::php::string(item))),
                ),
                Value::Object(list) => items.extend(
                    list.values()
                        .map(|item| ((*field).to_string(), crate::php::string(item))),
                ),
                other => items.push(((*field).to_string(), crate::php::string(other))),
            },
            _ => {}
        }
    }
    items
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let errors = stratum_errors(visit, post);
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let mut pconfig = post.as_object().cloned().unwrap_or_default();
    let prefer = if empty(pconfig.get("prefer")) {
        "on"
    } else {
        ""
    };
    pconfig.insert("prefer".into(), json!(prefer));
    let pconfig = Value::Object(pconfig);
    let initcmd = match pconfig.get("initcmd") {
        Some(Value::Array(_) | Value::Object(_)) if !empty(pconfig.get("initcmd")) => {
            return Saved::Page {
                answer: json!({"result": "failed", "input_errors": []}),
                write: None,
                steps: Vec::new(),
            };
        }
        Some(value) if !empty(Some(value)) => crate::php::string(value),
        _ => String::new(),
    };
    let mut items: Vec<(String, String)> = copied(&COPY_FIELDS[..15], &pconfig);
    items.push((
        "initcmd".into(),
        base64::engine::general_purpose::STANDARD.encode(initcmd),
    ));
    replace(visit, "gps", items);
    Saved::Page {
        answer: json!({"result": "saved"}),
        write: Some(Write::Described("Updated NTP GPS Settings".into())),
        steps: vec![Step::configd("service restart ntpd", &[])],
    }
}
