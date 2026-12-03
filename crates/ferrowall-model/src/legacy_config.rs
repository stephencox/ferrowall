//! `$config`, the legacy code's view of config.xml: `Config::toArray(listtags())` as
//! `config.inc` reads it, and `Config::fromArray()` as `write_config()` writes it back.
//! The legacy pages edit sections of it as arrays (`$a_interfaces[$if] = $new_config`);
//! ferrowall converts only the section a page replaces, which `fromArray()` rebuilds the
//! same way from the whole array.

use serde_json::{Map, Value};

use crate::Element;

/// `listtags()` (config.inc): the tags `toArray()` always puts in a list.
pub const LISTTAGS: &[&str] = &[
    "acls",
    "alias",
    "aliasurl",
    "allowedip",
    "allowedhostname",
    "authserver",
    "bridged",
    "build_port_path",
    "ca",
    "cacert",
    "cert",
    "crl",
    "clone",
    "config",
    "container",
    "columnitem",
    "dhcp_ranges",
    "disk",
    "dnsserver",
    "dnsupdate",
    "domainoverrides",
    "element",
    "encryption-algorithm-option",
    "field",
    "fieldname",
    "gateway_item",
    "gateway_group",
    "gif",
    "gre",
    "group",
    "hash-algorithm-option",
    "hosts",
    "ifgroupentry",
    "igmpentry",
    "interface_array",
    "item",
    "key",
    "lagg",
    "lbpool",
    "member",
    "menu",
    "mobilekey",
    "monitor_type",
    "mount",
    "npt",
    "ntpserver",
    "onetoone",
    "openvpn-server",
    "openvpn-client",
    "openvpn-csc",
    "option",
    "package",
    "passthrumac",
    "phase1",
    "phase2",
    "ppp",
    "pppoe",
    "priv",
    "proxyarpnet",
    "pool",
    "pages",
    "pipe",
    "radnsserver",
    "roll",
    "route",
    "row",
    "rrddatafile",
    "rule",
    "schedule",
    "service",
    "servernat",
    "servers",
    "serversdisabled",
    "staticmap",
    "subqueue",
    "tab",
    "timerange",
    "tunnel",
    "user",
    "vip",
    "virtual_server",
    "vlan",
    "winsserver",
    "wolentry",
    "widget",
];

/// `Config::toArray(listtags(), $node)`: the element's children by tag, a repeated tag or
/// a [`LISTTAGS`] one as a list, a leaf as its text (a forced list of an empty leaf is
/// empty), attributes under `@attributes` (a leaf's as `<tag>@attributes`).
pub fn to_array(element: &Element) -> Value {
    let mut result = Map::new();
    if !element.attributes.is_empty() {
        result.insert("@attributes".into(), attributes(element));
    }
    for child in element.elements() {
        let name = child.name.clone();
        let forced = LISTTAGS.contains(&name.as_str());
        if child.elements().next().is_some() {
            let content = to_array(child);
            match result.get_mut(&name) {
                Some(Value::Array(list)) => list.push(content),
                Some(old) => *old = Value::Array(vec![old.take(), content]),
                None if forced => {
                    result.insert(name, Value::Array(vec![content]));
                }
                None => {
                    result.insert(name, content);
                }
            }
            continue;
        }
        let text = child.text();
        match result.get_mut(&name) {
            Some(Value::Array(list)) => list.push(Value::String(text)),
            Some(old) => *old = Value::Array(vec![old.take(), Value::String(text)]),
            None => {
                let content = if !forced {
                    Value::String(text)
                } else if text.trim().is_empty() {
                    Value::Array(Vec::new())
                } else {
                    Value::Array(vec![Value::String(text)])
                };
                result.insert(name.clone(), content);
                if !child.attributes.is_empty() {
                    result.insert(format!("{name}@attributes"), attributes(child));
                }
            }
        }
    }
    Value::Object(result)
}

fn attributes(element: &Element) -> Value {
    element
        .attributes
        .iter()
        .map(|(key, value)| (key.clone(), Value::String(value.clone())))
        .collect::<Map<String, Value>>()
        .into()
}

/// `Config::fromArray($source)` for one section: the element `name` built from `value`.
pub fn from_array(name: &str, value: &Value) -> Element {
    let mut element = Element::new(name);
    match value {
        Value::Array(_) | Value::Object(_) => fill(&mut element, value, name),
        scalar => element.set_text(&text(scalar)),
    }
    element
}

/// `fromArray()`'s loop: `false`, empty tag names and names that aren't XML names skipped,
/// attributes copied, a list
/// written as repeated tags of its parent's name.
fn fill(node: &mut Element, source: &Value, parent: &str) {
    let entries: Vec<(String, &Value)> = match source {
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(at, item)| (at.to_string(), item))
            .collect(),
        Value::Object(map) => map.iter().map(|(key, item)| (key.clone(), item)).collect(),
        _ => return,
    };
    for (key, item) in entries {
        if *item == Value::Bool(false) || key.trim().is_empty() {
            continue;
        }
        if key == "@attributes" {
            copy_attributes(node, item);
            continue;
        }
        if let Some(original) = key.strip_suffix("@attributes") {
            let original = original.replace("@attributes", "");
            if let Some(target) = node.child_mut(&original) {
                copy_attributes(target, item);
            }
            continue;
        }
        let integer = key.parse::<i64>().is_ok_and(|int| int.to_string() == key);
        let placeholder = !integer && is_list(item);
        if placeholder {
            fill(node, item, &key);
            continue;
        }
        let name = if integer { parent } else { key.as_str() };
        // A key that isn't an XML name (a crafted index such as `01` or `a b`) would make
        // the saved file unreadable to every reader; it is left out.
        if !xml_name(name) {
            continue;
        }
        let child = node.append_element(name);
        match item {
            Value::Array(_) | Value::Object(_) => fill(child, item, &key),
            scalar => child.set_text(&text(scalar)),
        }
    }
}

/// An XML element name, as written by the config's own sections: a letter or `_` first,
/// then letters, digits, `_`, `-` and `.` (no `:`: the config has no namespaces).
fn xml_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_')
        && chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// An array whose first key is an integer: written as repeated tags.
fn is_list(value: &Value) -> bool {
    match value {
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => map
            .keys()
            .next()
            .is_some_and(|key| key.parse::<i64>().is_ok_and(|int| int.to_string() == *key)),
        _ => false,
    }
}

fn copy_attributes(element: &mut Element, attributes: &Value) {
    if let Value::Object(map) = attributes {
        for (key, value) in map {
            element.set_attr(key, text(value));
        }
    }
}

/// A scalar as SimpleXML stores it: `true` as `1`, `null` as nothing.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(true) => "1".into(),
        Value::Null | Value::Bool(false) => String::new(),
        other => other.to_string(),
    }
}

/// guiconfig.inc's `date_default_timezone_set()`: the config's `<timezone>`, else UTC.
pub fn timezone(doc: &crate::Document) -> jiff::tz::TimeZone {
    doc.root
        .child("system")
        .and_then(|system| system.child("timezone"))
        .map(Element::text)
        .filter(|zone| !zone.is_empty())
        .and_then(|zone| jiff::tz::TimeZone::get(&zone).ok())
        .unwrap_or(jiff::tz::TimeZone::UTC)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::Document;

    fn element(xml: &str) -> Element {
        Document::parse(xml).unwrap().root
    }

    #[test]
    fn to_array_reads_like_config_to_array_with_listtags() {
        let ppps =
            element("<ppps><ppp><if>pppoe0</if><ports>vtnet2</ports><password/></ppp></ppps>");
        assert_eq!(
            to_array(&ppps),
            json!({"ppp": [{"if": "pppoe0", "ports": "vtnet2", "password": ""}]})
        );
        let wireless = element(
            "<wireless><clone><if>wtap0</if></clone><clone><if>wtap1</if></clone><interfaces/></wireless>",
        );
        assert_eq!(
            to_array(&wireless),
            json!({"clone": [{"if": "wtap0"}, {"if": "wtap1"}], "interfaces": ""})
        );
        let repeats = element(
            "<x><a>1</a><a>2</a><b><c>1</c></b><b><c>2</c></b><member/><attr k=\"v\">t</attr></x>",
        );
        assert_eq!(
            to_array(&repeats),
            json!({"a": ["1", "2"], "b": [{"c": "1"}, {"c": "2"}], "member": [], "attr": "t", "attr@attributes": {"k": "v"}})
        );
    }

    #[test]
    fn from_array_writes_like_config_from_array() {
        let built = from_array(
            "opt1",
            &json!({"if": "vtnet1", "enable": true, "spoofmac": false, "media": "", "mtu": 1500, "wireless": {"wep": {"key": [{"value": "a"}, {"value": "b"}]}}, "": "x", "member": []}),
        );
        assert_eq!(
            built.as_xml(),
            "<opt1><if>vtnet1</if><enable>1</enable><media/><mtu>1500</mtu><wireless><wep><key><value>a</value></key><key><value>b</value></key></wep></wireless><member/></opt1>"
        );
    }

    #[test]
    fn a_section_survives_to_array_and_back() {
        let xml = "<interfaces><lan><enable>1</enable><if>vtnet0</if><media/></lan><opt1><descr>A</descr><wireless><mode>adhoc</mode></wireless></opt1></interfaces>";
        let section = element(xml);
        assert_eq!(from_array("interfaces", &to_array(&section)).as_xml(), xml);
    }
}
