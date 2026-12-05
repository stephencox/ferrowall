//! The DHCP labs the recorders use, for the tests that replay their recordings.

use ferrowall_model::{Document, Element, Node};

use crate::common::{lab_with, testdata};

/// The element of `parent` named as `section`, the one in place replaced by it or it added
/// last.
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

/// `lab.in.xml` with the sections of `file` (under `testdata/xml/`), as `dhcp_seed.sh
/// combine` makes it: `opt1` and `opt2` in `<interfaces>`, the rest in `<OPNsense>`.
fn lab_from(file: &str) -> Document {
    let mut lab = lab_with(None);
    let sections =
        Document::parse(&std::fs::read_to_string(testdata(&format!("xml/{file}"))).unwrap())
            .unwrap();
    for section in sections.root.elements() {
        let parent = if section.name.starts_with("opt") {
            "interfaces"
        } else {
            "OPNsense"
        };
        replace_or_push(lab.find_or_create(parent), section);
    }
    lab
}

/// The `dhcp` state's lab: Kea, the DHCP relay and radvd on opt1 and opt2.
pub fn dhcp_lab() -> Document {
    lab_from("dhcp_lab.xml")
}
