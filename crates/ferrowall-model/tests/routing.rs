//! `Routing/Gateways.php`'s gateways through ferrowall, against PHP's own
//! `gatewaysIndexedByName()` on the throwaway VM over the same fixture (a DHCP WAN whose
//! router Autoconf found, a VPN and a tunnel bound only to their interface, a disabled
//! gateway and one on an interface that is gone; `tools/goldens/gateways.php` over
//! testdata/routing/fixture.json, recorded in goldens/gateways.php.json).

mod common;

use common::{golden, lab_with, testdata, RecordedConfigd};
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::routing::{gateways_indexed_by_name, Included};
use ferrowall_model::{Context, Document, Element, InstalledModels, Node};
use serde_json::Value;

fn replace(parent: &mut Element, xml: &str) {
    let fresh = Document::parse(xml).unwrap().root;
    parent
        .children
        .retain(|node| !matches!(node, Node::Element(e) if e.name == fresh.name));
    parent.children.push(Node::Element(fresh));
}

#[test]
fn gateways_indexed_by_name_matches_php_with_a_dhcp_interface() {
    let fixture: Value =
        serde_json::from_str(&std::fs::read_to_string(testdata("routing/fixture.json")).unwrap())
            .unwrap();
    let golden = golden("gateways.php.json");
    let mut document = lab_with(None);
    replace(&mut document.root, fixture["interfaces"].as_str().unwrap());
    replace(
        document.root.child_mut("OPNsense").unwrap(),
        fixture["gateways"].as_str().unwrap(),
    );
    let dir = tempfile::tempdir().unwrap();
    for (file, content) in fixture["routers"].as_object().unwrap() {
        std::fs::write(
            dir.path().join(file),
            format!("{}\n", content.as_str().unwrap()),
        )
        .unwrap();
    }
    let system = SystemFiles::at(&testdata("system")).with_tmp_dir(dir.path());
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: &document,
        system: &system,
        backend: &RecordedConfigd,
        models: &models,
        catalog: ferrowall_model::gettext::Catalog::english(),
    };
    for run in golden.as_array().unwrap() {
        let flags: Vec<bool> = run["flags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|flag| flag.as_bool().unwrap())
            .collect();
        let included = Included {
            disabled: flags[0],
            localhost: flags[1],
            inactive: flags[2],
        };
        let ours = Value::Object(gateways_indexed_by_name(&ctx, included));
        let ours_text = serde_json::to_string_pretty(&ours).unwrap();
        let php_text = serde_json::to_string_pretty(&run["result"]).unwrap();
        assert_eq!(ours_text, php_text, "flags {flags:?}");
    }
}
