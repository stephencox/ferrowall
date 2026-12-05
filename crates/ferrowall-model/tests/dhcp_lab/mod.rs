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

/// `lab` with the sections of `file` (under `testdata/xml/`), as `dhcp_seed.sh combine` puts
/// them in: `opt1` and `opt2` in `<interfaces>`, `<dnsmasq>` at the root, the rest in
/// `<OPNsense>`.
fn add_sections(lab: &mut Document, file: &str) {
    let sections =
        Document::parse(&std::fs::read_to_string(testdata(&format!("xml/{file}"))).unwrap())
            .unwrap();
    for section in sections.root.elements() {
        if section.name == "dnsmasq" {
            replace_or_push(&mut lab.root, section);
            continue;
        }
        let parent = if section.name.starts_with("opt") {
            "interfaces"
        } else {
            "OPNsense"
        };
        replace_or_push(lab.find_or_create(parent), section);
    }
}

/// The recorder's lab (`dhcp_seed.sh combine`): lab.in.xml with the DHCP lab's sections
/// (Kea, the DHCP relay and radvd on opt1 and opt2) and the Dnsmasq lab's.
pub fn dhcp_lab() -> Document {
    let mut lab = lab_with(None);
    add_sections(&mut lab, "dhcp_lab.xml");
    add_sections(&mut lab, "dnsmasq_lab.xml");
    lab
}
