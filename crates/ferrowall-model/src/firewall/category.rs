//! `models/OPNsense/Firewall/Category.php`: whether a category is used, and renaming it,
//! over the legacy rules' comma separated `<category>` (the MVC rules relate to categories
//! by uuid).

use super::{children_at, children_at_mut, present, text};
use crate::{Document, Element};

/// `ruleIterator()`'s sections.
const SOURCES: &[&[&str]] = &[
    &["filter", "rule"],
    &["nat", "rule"],
    &["nat", "outbound", "rule"],
];

fn rules(doc: &Document) -> Vec<&Element> {
    SOURCES
        .iter()
        .flat_map(|section| children_at(&doc.root, section))
        .filter(|rule| present(rule.child("category")))
        .collect()
}

/// `isUsed($name)`.
pub fn is_used(doc: &Document, name: &str) -> bool {
    rules(doc).iter().any(|rule| {
        text(rule, "category")
            .split(',')
            .any(|listed| listed == name)
    })
}

/// `refactor($oldname, $newname)`: in each rule, the first `old` dropped and `new` added at
/// the end; `true` when any rule changed.
pub fn refactor(doc: &mut Document, old: &str, new: &str) -> bool {
    let mut changed = false;
    for section in SOURCES {
        for rule in children_at_mut(&mut doc.root, section) {
            if !present(rule.child("category")) {
                continue;
            }
            let Some(category) = rule.child_mut("category") else {
                continue;
            };
            let mut list: Vec<String> = category.text().split(',').map(String::from).collect();
            if let Some(at) = list.iter().position(|listed| listed == old) {
                list.remove(at);
                list.push(new.to_string());
                category.set_text(&list.join(","));
                changed = true;
            }
        }
    }
    changed
}
