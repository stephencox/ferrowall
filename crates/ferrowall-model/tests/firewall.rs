//! Where the lab's aliases, category and group are used, and what renaming each does to the
//! config, against what OPNsense's own Alias, Category and Group models answered over the
//! same config (`tools/goldens/firewall_refs.php`, recorded in `firewall_refs.json`).

use ferrowall_model::firewall::{alias, category, group};
use ferrowall_model::legacy_config::to_array;
use ferrowall_model::{Document, Node};
use serde_json::{json, Value};

fn testdata(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

fn golden(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(testdata("goldens").join(name)).unwrap()).unwrap()
}

/// `lab.in.xml` with `firewall_lab.xml`'s sections in their places, as
/// `firewall_seed.sh combine` makes it for the recorders: `<nat>`, `<filter>` and
/// `<ifgroups>` at the top, Alias, Category and Filter under `OPNsense/Firewall`.
pub fn firewall_lab() -> Document {
    let mut lab =
        Document::parse(&std::fs::read_to_string(testdata("xml/lab.in.xml")).unwrap()).unwrap();
    let sections =
        Document::parse(&std::fs::read_to_string(testdata("xml/firewall_lab.xml")).unwrap())
            .unwrap();
    for section in sections.root.elements() {
        let parent = match section.name.as_str() {
            "Alias" | "Category" | "Filter" => lab.find_or_create("OPNsense/Firewall"),
            _ => &mut lab.root,
        };
        let slot = parent
            .children
            .iter_mut()
            .find(|node| matches!(node, Node::Element(e) if e.name == section.name))
            .expect("the lab has each firewall section");
        *slot = Node::Element(section.clone());
    }
    lab
}

/// `[[key, value], ...]`, as the recorder writes PHP's ordered arrays.
fn pairs(found: &[(String, String)]) -> Value {
    found
        .iter()
        .map(|(key, value)| json!([key, value]))
        .collect()
}

/// The value without `persisted_at`, the time PHP's `serializeToConfig()` stamps.
fn unstamped(mut value: Value) -> Value {
    if let Some(attributes) = value
        .pointer_mut("/Alias/@attributes")
        .and_then(Value::as_object_mut)
    {
        attributes.shift_remove("persisted_at");
    }
    value
}

/// The sections a rename may change, as `firewall_refs.php`'s `sections()` gives them.
fn sections(doc: &Document) -> Value {
    let at = |path: &[&str]| {
        let mut element = Some(&doc.root);
        for name in path {
            element = element.and_then(|element| element.child(name));
        }
        element.map_or(Value::Null, to_array)
    };
    json!({
        "filter": at(&["filter"]),
        "nat": at(&["nat"]),
        "ifgroups": at(&["ifgroups"]),
        "Filter": at(&["OPNsense", "Firewall", "Filter"]),
        "Alias": at(&["OPNsense", "Firewall", "Alias"]),
    })
}

fn rename_alias(doc: &mut Document, old: &str, new: &str) {
    let aliases = doc.find_or_create("OPNsense/Firewall/Alias/aliases");
    for alias in aliases.elements_mut() {
        if let Some(name) = alias.child_mut("name").filter(|name| name.text() == old) {
            name.set_text(new);
        }
    }
}

#[test]
fn where_used_and_refactor_match_php() {
    let recorded = golden("firewall_refs.json");
    let lab = firewall_lab();
    for entry in recorded["alias_where_used"].as_array().unwrap() {
        let name = entry[0].as_str().unwrap();
        assert_eq!(
            pairs(&alias::where_used(&lab, name)),
            entry[1],
            "alias {name}"
        );
    }
    for entry in recorded["category_is_used"].as_array().unwrap() {
        let name = entry[0].as_str().unwrap();
        assert_eq!(
            json!(category::is_used(&lab, name)),
            entry[1],
            "category {name}"
        );
    }
    for entry in recorded["group_where_used"].as_array().unwrap() {
        let name = entry[0].as_str().unwrap();
        assert_eq!(
            pairs(&group::where_used(&lab, name)),
            entry[1],
            "group {name}"
        );
    }

    // As setItem() saves a rename: refactor(), then the alias's own name from the post.
    let mut renamed = firewall_lab();
    alias::refactor(&mut renamed, "lab_hosts", "lab_renamed");
    rename_alias(&mut renamed, "lab_hosts", "lab_renamed");
    assert_eq!(
        unstamped(sections(&renamed)),
        unstamped(recorded["alias_refactor"]["sections"].clone())
    );

    let mut renamed = firewall_lab();
    let changed = category::refactor(&mut renamed, "lab_cat", "lab_renamed_cat");
    assert_eq!(json!(changed), recorded["category_refactor"]["changed"]);
    assert_eq!(
        sections(&renamed),
        recorded["category_refactor"]["sections"]
    );

    let mut renamed = firewall_lab();
    let changed = group::refactor(&mut renamed, "lab_group", "lab_renamed_grp");
    assert_eq!(json!(changed), recorded["group_refactor"]["changed"]);
    assert_eq!(sections(&renamed), recorded["group_refactor"]["sections"]);
}
