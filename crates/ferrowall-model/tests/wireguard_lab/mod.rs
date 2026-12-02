//! The WireGuard lab the recorders use, for the tests that replay their recordings.

use ferrowall_model::{Document, Element, Node};

use crate::common::{lab_with, testdata};

/// The element of `parent` named `name`, the one in place replaced by `section` or
/// `section` added last.
fn replace_or_push(parent: &mut Element, section: &Element) {
    match parent
        .children
        .iter_mut()
        .find(|node| matches!(node, Node::Element(e) if e.name == section.name))
    {
        Some(slot) => *slot = Node::Element(section.clone()),
        None => parent.children.push(Node::Element(section.clone())),
    }
}

/// `lab.in.xml` with `wireguard_lab.xml`'s sections, as `wireguard_seed.sh combine` makes
/// it: OPNsense's `<wireguard>` in its place, and the WireGuard interface group in
/// `<interfaces>`.
pub fn wireguard_lab() -> Document {
    let mut lab = lab_with(None);
    let sections =
        Document::parse(&std::fs::read_to_string(testdata("xml/wireguard_lab.xml")).unwrap())
            .unwrap();
    for section in sections.root.elements() {
        let parent = if section.child("client").is_some() {
            "OPNsense"
        } else {
            "interfaces"
        };
        replace_or_push(lab.find_or_create(parent), section);
    }
    lab
}
