//! Option lists of the dynamic list fields used by the interfaces models,
//! ported from their `actionPostLoadingEvent` (26.7):
//! `InterfaceField`, `.\BridgeMemberField`, `.\DeviceField`,
//! `.\LaggInterfaceField`, `.\VipInterfaceField`, `.\VlanInterfaceField`, and
//! Diagnostics' `.\InterfaceField` (devices from `interface list ifconfig`).

use opn_model::{Document, FieldSpec, NodeKind, NodeSchema};
use serde_json::{Map, Value};

use super::mvc::{Mvc, Options};
use super::php::{self, J};
use crate::App;

/// Live data some option lists need from configd.
#[derive(Default)]
pub struct Live {
    pub ifconfig: Option<J>,
    pub assign_opts: Option<J>,
}

impl Live {
    fn ifconfig(&self) -> Vec<(String, J)> {
        self.ifconfig.as_ref().map(|value| value.entries().to_vec()).unwrap_or_default()
    }
}

fn leaves<'a>(schema: &'a [NodeSchema], out: &mut Vec<(&'a str, &'a FieldSpec)>) {
    for node in schema {
        match &node.kind {
            NodeKind::Leaf(spec) => out.push((node.name.as_str(), spec)),
            NodeKind::Container { children } | NodeKind::Array { children, .. } => leaves(children, out),
        }
    }
}

/// Fetch what the model's dynamic fields need, then build every list.
pub async fn for_model(app: &App, mvc: &Mvc, document: &Document) -> Options {
    let mut fields = Vec::new();
    leaves(&mvc.model.items, &mut fields);
    let needs_ifconfig = fields
        .iter()
        .any(|(_, spec)| matches!(spec.type_name.as_str(), ".\\VlanInterfaceField" | ".\\LaggInterfaceField" | ".\\InterfaceField"));
    let needs_assign = fields.iter().any(|(_, spec)| spec.type_name == ".\\DeviceField");
    let mut live = Live::default();
    if needs_ifconfig {
        live.ifconfig = php::configd_ordered(app, "interface list ifconfig").await;
    }
    if needs_assign {
        live.assign_opts = php::configd_ordered(app, "interface list assign-opts").await;
    }
    build(&fields, document, &live)
}

pub fn build(fields: &[(&str, &FieldSpec)], document: &Document, live: &Live) -> Options {
    let mut options = Options::new();
    for (name, spec) in fields {
        let list = match spec.type_name.as_str() {
            "InterfaceField" => interface_field(document, spec),
            ".\\BridgeMemberField" => bridge_members(document),
            ".\\VipInterfaceField" => vip_interfaces(document),
            ".\\VlanInterfaceField" => vlan_parents(document, live),
            ".\\LaggInterfaceField" => lagg_members(document, live),
            ".\\DeviceField" => devices(live),
            ".\\InterfaceField" => diag_devices(document, live),
            "ProtocolField" => match protocols(spec.required) {
                Some(list) => list,
                None => continue,
            },
            _ => continue,
        };
        options.insert(name.to_string(), list);
    }
    options
}

fn strings(pairs: Vec<(String, String)>) -> Vec<(String, J)> {
    pairs.into_iter().map(|(key, label)| (key, J::Str(label))).collect()
}

/// A tiny matcher for the `<filters>` patterns used by core models:
/// `/^(?!x).*$/` (does not start with x), `/^x$/`, `/^(x|y)$/`, `/.*/`.
fn filter_match(pattern: &str, value: &str) -> bool {
    let body = pattern.trim().trim_start_matches('/');
    let body = body.rsplit_once('/').map(|(inner, _)| inner).unwrap_or(body);
    if let Some(rest) = body.strip_prefix("^(?!") {
        let excluded = rest.split(')').next().unwrap_or("");
        return !excluded.split('|').any(|word| value.starts_with(word));
    }
    if body == ".*" || body == "^.*$" {
        return true;
    }
    if let Some(inner) = body.strip_prefix('^').and_then(|rest| rest.strip_suffix('$')) {
        let inner = inner.trim_start_matches('(').trim_end_matches(')');
        return inner.split('|').any(|word| word == value);
    }
    value.contains(body)
}

/// `InterfaceField::actionPostLoadingEvent`.
pub fn interface_field(document: &Document, spec: &FieldSpec) -> Vec<(String, J)> {
    let allow_dynamic = spec.rules.allow_dynamic;
    let mut all: Vec<(String, Map<String, Value>)> = Vec::new();
    let mut by_device: Vec<(String, String)> = Vec::new();
    for (key, element) in php::interfaces(document) {
        let dynamic = !php::text(&element, "internal_dynamic").is_empty() && php::text(&element, "internal_dynamic") != "0";
        if allow_dynamic == 0 && dynamic {
            continue;
        }
        if allow_dynamic == 2 && dynamic && php::text(&element, "ipaddr").is_empty() && php::text(&element, "ipaddrv6").is_empty() {
            continue;
        }
        let mut fields = Map::new();
        for child in element.element_children() {
            fields.insert(child.name.clone(), Value::String(child.text()));
        }
        let device = php::text(&element, "if");
        if !device.is_empty() {
            by_device.push((device, key.clone()));
        }
        all.push((key, fields));
    }
    if spec.rules.add_parent_devices {
        let mut parents: Vec<(String, Vec<String>)> = Vec::new();
        let mut push = |parent: String, device: String| match parents.iter_mut().find(|(name, _)| name == &parent) {
            Some((_, list)) => list.push(device),
            None => parents.push((parent, vec![device])),
        };
        for lagg in section(document, "laggs", "lagg") {
            for member in php::text(&lagg, "members").split(',').filter(|m| !m.is_empty()) {
                push(member.to_string(), php::text(&lagg, "laggif"));
            }
        }
        for vlan in section(document, "vlans", "vlan") {
            push(php::text(&vlan, "if"), php::text(&vlan, "vlanif"));
        }
        for (parent, devices) in parents {
            let mut enable = "0".to_string();
            for device in devices {
                if let Some((_, key)) = by_device.iter().find(|(dev, _)| dev == &device) {
                    if let Some((_, fields)) = all.iter().find(|(name, _)| name == key) {
                        let value = fields.get("enable").map(php::scalar).unwrap_or_default();
                        if !value.is_empty() && value != "0" {
                            enable = value;
                        }
                    }
                }
            }
            if !by_device.iter().any(|(dev, _)| dev == &parent) {
                let mut fields = Map::new();
                fields.insert("enable".into(), Value::String(enable));
                fields.insert("descr".into(), Value::String(format!("[{parent}]")));
                fields.insert("if".into(), Value::String(parent.clone()));
                all.push((parent, fields));
            }
        }
    }
    let mut data = Vec::new();
    for (key, fields) in all {
        let matched = spec.rules.filters.iter().all(|(field, pattern)| {
            let value = fields.get(field).map(php::scalar).unwrap_or_else(|| "0".into());
            filter_match(pattern, &value)
        });
        if matched {
            let descr = fields.get("descr").map(php::scalar).unwrap_or_default();
            data.push((key.clone(), if descr.is_empty() { key.to_uppercase() } else { descr }));
        }
    }
    php::natcasesort(&mut data);
    strings(data)
}

pub fn section(document: &Document, outer: &str, inner: &str) -> Vec<opn_model::Element> {
    document
        .root
        .child(outer)
        .map(|node| node.children_named(inner).cloned().collect())
        .unwrap_or_default()
}

/// `BridgeMemberField`: assigned, non-virtual interfaces. PHP's
/// `str_starts_with('gre', $node->if)` test is kept as written.
pub fn bridge_members(document: &Document) -> Vec<(String, J)> {
    let mut out = Vec::new();
    for (key, element) in php::interfaces(document) {
        let device = php::text(&element, "if");
        if !php::text(&element, "virtual").is_empty() && php::text(&element, "virtual") != "0" {
            continue;
        }
        if !device.is_empty() && ("gre".starts_with(&device) || "lo".starts_with(&device)) {
            continue;
        }
        out.push((key.clone(), php::describe(&key, &element)));
    }
    strings(out)
}

/// `VipInterfaceField`: assigned interfaces except groups and `enc0`.
pub fn vip_interfaces(document: &Document) -> Vec<(String, J)> {
    let mut out = Vec::new();
    for (key, element) in php::interfaces(document) {
        if php::text(&element, "type") == "group" || php::text(&element, "if") == "enc0" {
            continue;
        }
        out.push((key.clone(), php::describe(&key, &element)));
    }
    strings(out)
}

fn has_flag(details: &J, flag: &str) -> bool {
    details.get("flags").is_some_and(|flags| flags.items().iter().any(|item| item.text() == flag))
}

/// `VlanInterfaceField`: VLAN-capable devices from ifconfig, then configured VLANs (QinQ parents).
pub fn vlan_parents(document: &Document, live: &Live) -> Vec<(String, J)> {
    let names = php::device_names(document);
    let suffix = |device: &str| php::lookup(&names, device).filter(|name| !name.is_empty()).map(|name| format!(" [{name}]")).unwrap_or_default();
    let mut out: Vec<(String, String)> = Vec::new();
    for (device, details) in live.ifconfig() {
        let skip = ["qinq", "lo", "enc", "pflog", "pfsync", "bridge"].iter().any(|prefix| device.starts_with(prefix)) || has_flag(&details, "pointopoint");
        if skip {
            continue;
        }
        if details.get("vlan").is_none_or(J::is_empty_php) {
            let mac = details.get("macaddr").map(J::text).unwrap_or_default();
            out.push((device.clone(), format!("{device} ({mac}){}", suffix(&device))));
        }
    }
    for vlan in section(document, "vlans", "vlan") {
        let vlanif = php::text(&vlan, "vlanif");
        if vlanif.starts_with("qinq") {
            continue;
        }
        let label = format!("{vlanif} (Tag: {}, Parent: {}){}", php::text(&vlan, "tag"), php::text(&vlan, "if"), suffix(&vlanif));
        match out.iter_mut().find(|(key, _)| key == &vlanif) {
            Some(slot) => slot.1 = label,
            None => out.push((vlanif, label)),
        }
    }
    strings(out)
}

/// `LaggInterfaceField`: physical devices that are not assigned.
pub fn lagg_members(document: &Document, live: &Live) -> Vec<(String, J)> {
    let assigned: Vec<String> = php::interfaces(document).iter().map(|(_, element)| php::text(element, "if")).filter(|dev| !dev.is_empty()).collect();
    let mut out = Vec::new();
    for (device, details) in live.ifconfig() {
        let physical = details.get("is_physical").is_some_and(|value| !value.is_empty_php());
        if assigned.contains(&device) || !physical {
            continue;
        }
        let mac = details.get("macaddr").map(J::text).unwrap_or_default();
        out.push((device.clone(), format!("{device} ({mac})")));
    }
    strings(out)
}

/// `DeviceField`: `interface list assign-opts`, objects passed through.
pub fn devices(live: &Live) -> Vec<(String, J)> {
    live.assign_opts.as_ref().map(|value| value.entries().to_vec()).unwrap_or_default()
}

/// `ProtocolField::actionPostLoadingEvent`: `/etc/protocols` (upper case, IPv6
/// extension headers skipped), priority protocols first, `any` on top when required.
pub fn protocols(required: bool) -> Option<Vec<(String, J)>> {
    let text = std::fs::read_to_string("/etc/protocols").ok()?;
    let skip = ["IPV6-ROUTE", "IPV6-FRAG", "IPV6-OPTS", "IPV6-NONXT", "MOBILITY-HEADER"];
    let prio = ["TCP", "UDP", "TCP/UDP", "ICMP", "ESP", "AH", "GRE", "IGMP", "PIM", "OSPF"];
    let mut list: Vec<(String, String)> = Vec::new();
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 || parts[1].parse::<i64>().unwrap_or(0) <= 0 {
            continue;
        }
        let name = parts[0].to_uppercase();
        if skip.contains(&name.as_str()) {
            continue;
        }
        match list.iter_mut().find(|(key, _)| key == &name) {
            Some(slot) => slot.1 = name.clone(),
            None => list.push((name.clone(), name)),
        }
    }
    php::natcasesort(&mut list);
    let mut out: Vec<(String, J)> = Vec::new();
    if required {
        out.push(("any".into(), J::str("any")));
    }
    for name in prio {
        if let Some((key, value)) = list.iter().find(|(key, _)| key == name) {
            out.push((key.clone(), J::Str(value.clone())));
        }
    }
    for (key, value) in list {
        if !prio.contains(&key.as_str()) {
            out.push((key, J::Str(value)));
        }
    }
    Some(out)
}

/// Diagnostics `InterfaceField`: every ifconfig device, with its assigned name.
pub fn diag_devices(document: &Document, live: &Live) -> Vec<(String, J)> {
    let names = php::device_names(document);
    let mut out = Vec::new();
    for (device, _) in live.ifconfig() {
        let label = match php::lookup(&names, &device).filter(|name| !name.is_empty()) {
            Some(name) => format!("{device} [{name}]"),
            None => device.clone(),
        };
        out.push((device, label));
    }
    strings(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_patterns() {
        assert!(filter_match("/^(?!0).*$/", "1"));
        assert!(!filter_match("/^(?!0).*$/", "0"));
        assert!(filter_match("/^(?!1).*$/", "0"));
        assert!(!filter_match("/^(?!1).*$/", "1"));
        assert!(filter_match("/^(lan|wan)$/", "wan"));
    }
}
