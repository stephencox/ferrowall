//! The OpenVPN lab the recorders use, for the tests that replay their recordings.

use ferrowall_model::{Document, Node};

use crate::common::{lab_with, testdata};

/// `lab.in.xml` with `openvpn_lab.xml`'s sections, as `openvpn_seed.sh combine` makes it:
/// the CAs and certificates after the config's own, the user after its users, and the
/// OpenVPN and OpenVPNExport sections in their places.
pub fn openvpn_lab() -> Document {
    let mut lab = lab_with(None);
    let sections =
        Document::parse(&std::fs::read_to_string(testdata("xml/openvpn_lab.xml")).unwrap())
            .unwrap();
    for section in sections.root.elements() {
        match section.name.as_str() {
            "ca" | "cert" => lab.root.children.push(Node::Element(section.clone())),
            "user" => lab
                .find_or_create("system")
                .children
                .push(Node::Element(section.clone())),
            _ => {
                let parent = lab.find_or_create("OPNsense");
                let slot = parent
                    .children
                    .iter_mut()
                    .find(|node| matches!(node, Node::Element(e) if e.name == section.name))
                    .expect("the lab has each section");
                *slot = Node::Element(section.clone());
            }
        }
    }
    lab
}
