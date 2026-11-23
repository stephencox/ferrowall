//! The IPsec lab the recorders use, for the tests that replay their recordings.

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

/// `lab.in.xml` with `ipsec_lab.xml`'s sections, as `ipsec_seed.sh combine` makes it: the CA
/// and certificate after the config's own, `<ipsec>` and `<virtualip>` in their places, the
/// LABIPSEC interface after the others, the loopbacks in OPNsense's Interfaces, and the
/// IPsec and Swanctl sections in their places.
pub fn ipsec_lab() -> Document {
    let mut lab = lab_with(None);
    let sections =
        Document::parse(&std::fs::read_to_string(testdata("xml/ipsec_lab.xml")).unwrap()).unwrap();
    for section in sections.root.elements() {
        match section.name.as_str() {
            "ca" | "cert" => lab.root.children.push(Node::Element(section.clone())),
            "ipsec" | "virtualip" => replace_or_push(&mut lab.root, section),
            name if name.starts_with("opt") => lab
                .find_or_create("interfaces")
                .children
                .push(Node::Element(section.clone())),
            "loopbacks" => {
                replace_or_push(lab.find_or_create("OPNsense/Interfaces"), section);
            }
            _ => replace_or_push(lab.find_or_create("OPNsense"), section),
        }
    }
    lab
}
