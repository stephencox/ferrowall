//! `models/OPNsense/Firewall/Group.php`: where an interface group is used, and renaming it,
//! over the legacy and MVC rules: their interfaces, their networks and a NAT target.

use super::{children_at, children_at_mut, present, text};
use crate::{Document, Element};

/// `ruleIterator()`'s sections.
const SOURCES: &[&[&str]] = &[
    &["filter", "rule"],
    &["nat", "rule"],
    &["nat", "outbound", "rule"],
    &["OPNsense", "Firewall", "Filter", "rules", "rule"],
    &["OPNsense", "Firewall", "Filter", "snatrules", "rule"],
    &["OPNsense", "Firewall", "Filter", "npt", "rule"],
    &["OPNsense", "Firewall", "Filter", "onetoone", "rule"],
];

/// `$node->source->network`, when both are there.
fn legacy_network<'a>(rule: &'a Element, net: &str) -> Option<&'a Element> {
    let side = rule.child(net).filter(|side| present(Some(side)))?;
    side.child("network")
        .filter(|network| present(Some(network)))
}

fn uses(rule: &Element, name: &str) -> bool {
    let listed = |value: &str| value.split(',').any(|item| item == name);
    listed(&text(rule, "interface"))
        || ["source", "destination"].iter().any(|net| {
            legacy_network(rule, net).is_some_and(|network| network.text() == name) || {
                let value = text(rule, &format!("{net}_net"));
                !crate::php::empty(&value) && listed(&value)
            }
        })
        || (present(rule.child("target")) && text(rule, "target") == name)
}

/// `whereUsed($name)`: each rule that uses the group, by its path (the uuid, or the index
/// for a legacy rule), with its description.
pub fn where_used(doc: &Document, name: &str) -> Vec<(String, String)> {
    let mut result = Vec::new();
    for section in SOURCES {
        for (index, rule) in children_at(&doc.root, section).into_iter().enumerate() {
            if !uses(rule, name) {
                continue;
            }
            let key = match rule.attr("uuid").filter(|uuid| !uuid.is_empty()) {
                Some(uuid) => uuid.to_string(),
                None => index.to_string(),
            };
            let descr = if present(rule.child("descr")) {
                text(rule, "descr")
            } else {
                String::new()
            };
            result.push((format!("{}.{key}", section.join(".")), descr));
        }
    }
    result
}

/// Sets the first `old` in a comma list to `new`; `true` when there was one.
fn replace_first(element: &mut Element, old: &str, new: &str) -> bool {
    let mut list: Vec<String> = element.text().split(',').map(String::from).collect();
    let Some(at) = list.iter().position(|item| item == old) else {
        return false;
    };
    list[at] = new.to_string();
    element.set_text(&list.join(","));
    true
}

/// `refactor($oldname, $newname)`; `true` when any rule changed.
pub fn refactor(doc: &mut Document, old: &str, new: &str) -> bool {
    let mut changed = false;
    for section in SOURCES {
        for rule in children_at_mut(&mut doc.root, section) {
            if let Some(interface) = rule.child_mut("interface") {
                changed |= replace_first(interface, old, new);
            }
            for net in ["source", "destination"] {
                if legacy_network(rule, net).is_some_and(|network| network.text() == old) {
                    if let Some(network) = rule
                        .child_mut(net)
                        .and_then(|side| side.child_mut("network"))
                    {
                        network.set_text(new);
                        changed = true;
                    }
                }
                let field = format!("{net}_net");
                if !crate::php::empty(&text(rule, &field)) {
                    if let Some(nets) = rule.child_mut(&field) {
                        changed |= replace_first(nets, old, new);
                    }
                }
            }
            if present(rule.child("target")) && text(rule, "target") == old {
                if let Some(target) = rule.child_mut("target") {
                    target.set_text(new);
                    changed = true;
                }
            }
        }
    }
    changed
}
