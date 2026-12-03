//! `models/OPNsense/Firewall/Menu/Menu.php`: the rules page of each enabled interface, the
//! migration assistant while legacy rules exist, and the legacy pages when installed.

use std::path::Path;

use ferrowall_model::{strnatcasecmp, Document, Element};

use super::menu_item::MenuItem;

fn text(node: &Element, name: &str) -> String {
    node.child(name).map(Element::text).unwrap_or_default()
}

fn append(root: &mut MenuItem, path: &str, id: &str, pairs: &[(&str, String)]) {
    if let Some(node) = root.find_mut(path) {
        let properties: Vec<(String, String)> = pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect();
        node.append(id, &properties);
    }
}

/// Whether `section` (`filter`, or `nat/outbound`) holds a legacy `rule`.
fn has_rules(doc: &Document, section: &[&str]) -> bool {
    let mut node = Some(&doc.root);
    for name in section {
        node = node.and_then(|node| node.child(name));
    }
    node.is_some_and(|node| node.child("rule").is_some())
}

/// The enabled interfaces but loopback, by label.
fn targets(doc: &Document) -> Vec<(String, String)> {
    let mut targets: Vec<(String, String)> = doc
        .root
        .child("interfaces")
        .into_iter()
        .flat_map(Element::elements)
        .filter(|node| node.child("enable").is_some() && text(node, "if") != "lo0")
        .map(|node| {
            let descr = text(node, "descr");
            let label = if descr.is_empty() || descr == "0" {
                node.name.to_uppercase()
            } else {
                descr
            };
            (node.name.clone(), label)
        })
        .collect();
    targets.sort_by(|(_, a), (_, b)| strnatcasecmp(a, b));
    targets
}

pub(super) fn collect(root: &mut MenuItem, doc: &Document, www_dir: &Path) {
    let mut targets = targets(doc);
    let legacy_rules = has_rules(doc, &["filter"]);
    let legacy_outbound = has_rules(doc, &["nat", "outbound"]);
    if legacy_rules || legacy_outbound {
        append(
            root,
            "Firewall",
            "Migration",
            &[
                ("url", "/ui/firewall/migration".into()),
                ("fixedname", "Migration assistant".into()),
                ("cssClass", "fa fa-gears fa-fw".into()),
                ("order", "0".into()),
            ],
        );
    }
    // The legacy rules page stays in the menu while its plugin is installed (26.7.10: under
    // a "Rules [legacy]" node of its own, which Core's Menu.xml no longer has).
    if www_dir.join("firewall_rules.php").is_file() {
        targets.insert(0, ("FloatingRules".into(), "Floating".into()));
        append(
            root,
            "Firewall",
            "Rules",
            &[
                ("fixedname", "Rules [legacy]".into()),
                ("cssClass", "fa fa-check fa-fw".into()),
            ],
        );
        add_legacy_rules(root, &targets);
    } else {
        for (index, (key, descr)) in targets.iter().enumerate() {
            append(
                root,
                "Firewall.Rule",
                key,
                &[
                    ("url", format!("/ui/firewall/filter/#interface={key}")),
                    ("visibility", "menu".into()),
                    ("fixedname", descr.clone()),
                    ("order", (index + 1).to_string()),
                ],
            );
        }
    }
    // "do not hide the legacy outbound NAT rules GUI when the plugin is installed" (26.7.10:
    // whether or not legacy outbound rules are stored).
    if www_dir.join("firewall_nat_out.php").is_file() {
        let outbound = [
            ("url", "/firewall_nat_out.php".into()),
            ("fixedname", "Outbound [legacy]".into()),
            ("order", "300".into()),
        ];
        append(root, "Firewall.NAT", "Outbound", &outbound);
    }
}

/// The legacy rules pages of each interface, with their hidden select, add and edit pages.
fn add_legacy_rules(root: &mut MenuItem, targets: &[(String, String)]) {
    for (index, (key, descr)) in targets.iter().enumerate() {
        let page = [
            ("url", format!("/firewall_rules.php?if={key}")),
            ("fixedname", descr.clone()),
            ("order", (index + 1).to_string()),
        ];
        append(root, "Firewall.Rules", key, &page);
        let below = format!("Firewall.Rules.{key}");
        let hidden = |url: String| vec![("url", url), ("visibility", "hidden".to_string())];
        append(
            root,
            &below,
            &format!("Select{key}"),
            &hidden(format!("/firewall_rules.php?if={key}&*")),
        );
        if key == "FloatingRules" {
            append(
                root,
                &below,
                &format!("Top{key}"),
                &hidden("/firewall_rules.php".into()),
            );
        }
        append(
            root,
            &below,
            &format!("Add{key}"),
            &hidden(format!("/firewall_rules_edit.php?if={key}")),
        );
        append(
            root,
            &below,
            &format!("Edit{key}"),
            &hidden(format!("/firewall_rules_edit.php?if={key}&*")),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the legacy plugin's pages installed (26.7.10's Menu.php): the rules pages under
    /// a "Rules [legacy]" node of their own (Core's Menu.xml no longer has one), and
    /// "Outbound [legacy]" under NAT though no legacy outbound rule is stored.
    #[test]
    fn the_legacy_plugin_pages_get_their_own_nodes() {
        let mut root = MenuItem::new("root", 0);
        root.append("Firewall", &[]).append("NAT", &[]);
        let doc = Document::parse(
            "<opnsense><interfaces><lan><if>vtnet0</if><enable>1</enable><descr>LAN</descr></lan></interfaces></opnsense>",
        )
        .unwrap();
        let www = tempfile::tempdir().unwrap();
        for page in ["firewall_rules.php", "firewall_nat_out.php"] {
            std::fs::write(www.path().join(page), "").unwrap();
        }
        collect(&mut root, &doc, www.path());
        assert!(root.find_mut("Firewall.Rules").is_some());
        assert!(root.find_mut("Firewall.Rules.lan").is_some());
        assert!(root.find_mut("Firewall.Rules.FloatingRules").is_some());
        assert!(root.find_mut("Firewall.NAT.Outbound").is_some());
        assert!(root.find_mut("Firewall.Migration").is_none());
    }
}
