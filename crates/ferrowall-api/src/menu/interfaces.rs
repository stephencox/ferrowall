//! `models/OPNsense/Interfaces/Menu/Menu.php`: one item per assigned interface and group
//! under Interfaces, the members of a group under it, and the wireless status pages.

use ferrowall_model::{strnatcasecmp, Document, Element};

use super::menu_item::MenuItem;

fn text(node: &Element, name: &str) -> String {
    node.child(name).map(Element::text).unwrap_or_default()
}

fn empty(text: &str) -> bool {
    text.is_empty() || text == "0"
}

/// `natcasesort()` of `(key, label)` pairs by label, keeping equal ones in order.
fn natcasesort(pairs: &mut [(String, String)]) {
    pairs.sort_by(|(_, a), (_, b)| strnatcasecmp(a, b));
}

/// `$array[$key] = $value` on an ordered map.
fn insert(pairs: &mut Vec<(String, String)>, key: &str, value: String) {
    match pairs.iter_mut().find(|(existing, _)| existing == key) {
        Some(entry) => entry.1 = value,
        None => pairs.push((key.to_string(), value)),
    }
}

fn properties(pairs: &[(&str, String)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| (name.to_string(), value.clone()))
        .collect()
}

fn append(root: &mut MenuItem, path: &str, id: &str, pairs: &[(&str, String)]) {
    if let Some(node) = root.find_mut(path) {
        node.append(id, &properties(pairs));
    }
}

/// What the collector reads from the config: the interfaces and groups by label, the
/// wireless interfaces, each member's groups, and the groups' sequence numbers.
#[derive(Default)]
struct Targets {
    interfaces: Vec<(String, String)>,
    groups: Vec<(String, String)>,
    wireless: Vec<(String, String)>,
    memberships: Vec<(String, Vec<String>)>,
    sequences: Vec<(String, i64)>,
}

fn read(doc: &Document) -> Targets {
    let mut targets = Targets::default();
    let Some(interfaces) = doc
        .root
        .child("interfaces")
        .filter(|node| node.elements().next().is_some())
    else {
        return targets;
    };
    for node in doc
        .root
        .child("ifgroups")
        .into_iter()
        .flat_map(Element::elements)
    {
        if empty(&text(node, "members")) || !empty(&text(node, "nogroup")) {
            continue;
        }
        let ifname = text(node, "ifname");
        let sequence = text(node, "sequence");
        if !sequence.is_empty() {
            let value = sequence.trim().parse::<i64>().unwrap_or(0);
            match targets
                .sequences
                .iter_mut()
                .find(|(name, _)| *name == ifname)
            {
                Some(entry) => entry.1 = value,
                None => targets.sequences.push((ifname.clone(), value)),
            }
        }
        insert(&mut targets.interfaces, &ifname, ifname.clone());
        insert(&mut targets.groups, &ifname, ifname.clone());
        for member in split_members(&text(node, "members")) {
            match targets
                .memberships
                .iter_mut()
                .find(|(name, _)| *name == member)
            {
                Some(entry) => entry.1.push(ifname.clone()),
                None => targets.memberships.push((member, vec![ifname.clone()])),
            }
        }
    }
    for node in interfaces.elements() {
        let descr = text(node, "descr");
        let label = if empty(&descr) {
            node.name.to_uppercase()
        } else {
            descr
        };
        if empty(&text(node, "virtual")) {
            insert(&mut targets.interfaces, &node.name, label.clone());
        }
        // A wireless clone's device is named `<parent>_wlan<n>`.
        if text(node, "if").contains("_wlan") {
            insert(&mut targets.wireless, &node.name, label);
        }
    }
    natcasesort(&mut targets.interfaces);
    natcasesort(&mut targets.groups);
    natcasesort(&mut targets.wireless);
    targets
}

pub(super) fn collect(root: &mut MenuItem, doc: &Document) {
    let targets = read(doc);
    add_interfaces(root, &targets);
    add_group_members(root, &targets);
    for (offset, (key, descr)) in targets.wireless.iter().enumerate() {
        append(
            root,
            "Interfaces.Wireless",
            key,
            &[
                ("fixedname", format!("{descr} Status")),
                ("url", format!("/status_wireless.php?if={key}")),
                ("order", (100 + offset).to_string()),
            ],
        );
    }
}

/// A group, or an interface in no group, as an item under Interfaces, numbered after the
/// highest group sequence.
fn add_interfaces(root: &mut MenuItem, targets: &Targets) {
    let mut order = targets
        .sequences
        .iter()
        .map(|(_, value)| *value)
        .max()
        .unwrap_or(0);
    let mut next = || {
        let value = order;
        order += 1;
        value
    };
    for (key, descr) in &targets.interfaces {
        let label = ("fixedname", format!("[{descr}]"));
        let css = ("cssclass", "fa fa-sitemap".to_string());
        if targets.groups.iter().any(|(group, _)| group == key) {
            let sequence = targets
                .sequences
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| *value);
            let order = sequence.unwrap_or_else(&mut next);
            append(
                root,
                "Interfaces",
                key,
                &[label, css, ("order", order.to_string())],
            );
        } else if !targets.memberships.iter().any(|(member, _)| member == key) {
            let order = next();
            let url = ("url", format!("/interfaces.php?if={key}"));
            append(
                root,
                "Interfaces",
                key,
                &[url, label, css, ("order", order.to_string())],
            );
        }
    }
}

/// Each group's members under it, the first group of a member also getting a hidden
/// `Origin` item for the member's own page.
fn add_group_members(root: &mut MenuItem, targets: &Targets) {
    for (key, groupings) in &targets.memberships {
        let mut first = true;
        for grouping in groupings {
            let found = targets
                .interfaces
                .iter()
                .position(|(target, descr)| target == key && !empty(descr));
            let Some(position) = found else {
                continue;
            };
            let descr = &targets.interfaces[position].1;
            append(
                root,
                &format!("Interfaces.{grouping}"),
                key,
                &[
                    ("url", format!("/interfaces.php?if={key}&group={grouping}")),
                    ("fixedname", format!("[{descr}]")),
                    ("order", position.to_string()),
                ],
            );
            if first {
                let origin = [
                    ("url", format!("/interfaces.php?if={key}")),
                    ("visibility", "hidden".to_string()),
                ];
                append(
                    root,
                    &format!("Interfaces.{grouping}.{key}"),
                    "Origin",
                    &origin,
                );
                first = false;
            }
        }
    }
}

/// `preg_split('/[ |,]+/', $members)`: runs of separators split, empty ends kept.
fn split_members(members: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut in_separator = false;
    for c in members.chars() {
        if matches!(c, ' ' | '|' | ',') {
            if !in_separator {
                out.push(String::new());
                in_separator = true;
            }
        } else {
            in_separator = false;
            if let Some(last) = out.last_mut() {
                last.push(c);
            }
        }
    }
    out
}
