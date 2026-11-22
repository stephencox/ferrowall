//! The rules lab the firewall recorders use, for the tests that replay their recordings.

use ferrowall_model::{Document, Node};

use crate::common::{lab_with, testdata};

/// `lab.in.xml` with `rules_lab.xml`'s sections in their places, as `firewall_seed.sh
/// combine-rules` makes it for the recorders.
pub fn rules_lab() -> Document {
    let mut lab = lab_with(None);
    let sections =
        Document::parse(&std::fs::read_to_string(testdata("xml/rules_lab.xml")).unwrap()).unwrap();
    for section in sections.root.elements() {
        let parent = match section.name.as_str() {
            "Alias" | "Category" | "Filter" => lab.find_or_create("OPNsense/Firewall"),
            "TrafficShaper" => lab.find_or_create("OPNsense"),
            _ => &mut lab.root,
        };
        let slot = parent
            .children
            .iter_mut()
            .find(|node| matches!(node, Node::Element(e) if e.name == section.name))
            .expect("the lab has each section");
        *slot = Node::Element(section.clone());
    }
    lab
}
