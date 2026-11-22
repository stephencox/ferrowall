//! The OpenVPN model over the OpenVPN lab, against what OPNsense's own model did over the
//! same config (`tools/goldens/openvpn_rules.php`): every message its `performValidation()`
//! gives (`openvpn_rules.cases.json`), the vpnid a new or changed instance ends up with, and
//! `getInstanceById()`.

mod common;

mod openvpn_lab;

use common::{golden, testdata, RecordedConfigd};
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::openvpn::{instance_by_id, CLASS};
use ferrowall_model::{Context, Document, Element, InstalledModels, Model, ModelDefinition, Node};
use openvpn_lab::openvpn_lab;
use serde_json::{json, Value};

/// `openvpn_rules.php`'s LEGACY.
const LEGACY: &str = concat!(
    "<openvpn><openvpn-server><vpnid>7</vpnid><description>legacy server</description>",
    "<local_port>1194</local_port><protocol>UDP4</protocol><mode>server_tls_user</mode>",
    "<dev_mode>tun</dev_mode><caref>6b10000000c01</caref><certref>6b10000000e01</certref>",
    "<interface>lan</interface><disable>1</disable></openvpn-server>",
    "<openvpn-client><vpnid>8</vpnid><description>legacy client</description></openvpn-client></openvpn>"
);

/// The config's `<openvpn>` replaced by `xml`'s, as `install_legacy()` does.
fn install_legacy(lab: &mut Document, xml: &str) {
    let section = Document::parse(xml).unwrap().root;
    lab.root
        .children
        .retain(|node| !matches!(node, Node::Element(e) if e.name == "openvpn"));
    lab.root.children.push(Node::Element(section));
}

/// Each top-level `<ca>` and `<cert>` with one of `refids`, taken out.
fn remove_refids(lab: &mut Document, refids: &[Value]) {
    lab.root.children.retain(|node| {
        let Node::Element(element) = node else {
            return true;
        };
        let refid = element
            .child("refid")
            .map(Element::text)
            .unwrap_or_default();
        !(matches!(element.name.as_str(), "ca" | "cert") && refids.iter().any(|r| *r == refid))
    });
}

fn with_model<T>(lab: &Document, run: impl FnOnce(Model, &Context) -> T) -> T {
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: lab,
        system: &system,
        backend: &RecordedConfigd,
        models: &models,
        catalog: Catalog::english(),
    };
    let definition = ModelDefinition::load(&testdata("models"), CLASS).unwrap();
    let model = Model::load(&definition, &ctx).unwrap();
    run(model, &ctx)
}

/// Each instance's uuid by its description.
fn uuid_of(model: &Model, description: &str) -> String {
    model
        .get_node_by_reference("Instances.Instance")
        .unwrap()
        .items()
        .find(|(_, node)| node.child("description").unwrap().value() == description)
        .map(|(uuid, _)| uuid.to_string())
        .unwrap()
}

/// The cases `keep` picks, each against its recording; how many ran.
fn validation_matches_php(keep: impl Fn(&Value) -> bool) -> usize {
    let cases: Vec<Value> = serde_json::from_str(
        &std::fs::read_to_string(testdata("goldens/openvpn_rules.cases.json")).unwrap(),
    )
    .unwrap();
    let recorded = golden("openvpn_rules.validate.json");
    let mut checked = 0;
    for (case, expected) in cases.iter().zip(recorded.as_array().unwrap()) {
        if !keep(case) {
            continue;
        }
        let mut lab = openvpn_lab();
        if let Some(refids) = case["remove"].as_array() {
            remove_refids(&mut lab, refids);
        }
        if let Some(legacy) = case["legacy"].as_str() {
            install_legacy(&mut lab, legacy);
        }
        let actual = with_model(&lab, |mut model, ctx| {
            let (uuid, mask) = match case["instance"].as_str() {
                Some(description) => (uuid_of(&model, description), false),
                None => {
                    let item = model
                        .get_node_by_reference_mut("Instances.Instance")
                        .unwrap()
                        .add(None)
                        .unwrap();
                    (item.attribute("uuid").unwrap().to_string(), true)
                }
            };
            let node = model
                .get_node_by_reference_mut(&format!("Instances.Instance.{uuid}"))
                .unwrap();
            node.set_nodes(&case["set"]).unwrap();
            let vpnid = node.child("vpnid").unwrap().value().to_string();
            let full = case["full"].as_bool().unwrap_or(false);
            let messages: Vec<Value> = model
                .perform_validation(ctx, full)
                .into_iter()
                .map(|message| {
                    let field = if mask {
                        message.field.replace(&uuid, "{new}")
                    } else {
                        message.field
                    };
                    json!([field, message.message])
                })
                .collect();
            json!({"name": case["name"], "messages": messages, "vpnid": vpnid})
        });
        assert_eq!(actual, *expected, "{}", case["name"]);
        checked += 1;
    }
    checked
}

#[test]
fn openvpn_validation_matches_php() {
    assert_eq!(
        validation_matches_php(|case| case.get("remove").is_none()),
        52
    );
}

/// Review Focus 2: a certificate whose CA, or which itself, is gone from Trust.
#[test]
fn a_missing_ca_is_reported_as_php_reports_it() {
    assert_eq!(
        validation_matches_php(|case| case.get("remove").is_some()),
        3
    );
}

#[test]
fn openvpn_helpers_match_php() {
    let mut lab = openvpn_lab();
    install_legacy(&mut lab, LEGACY);
    let recorded = golden("openvpn_rules.json");
    let calls = recorded["instance_by_id"].as_array().unwrap();
    assert_eq!(calls.len(), 13);
    with_model(&lab, |model, ctx| {
        let (server, client, tap) = (
            uuid_of(&model, "lab_server"),
            uuid_of(&model, "lab_client"),
            uuid_of(&model, "lab_tap"),
        );
        for call in calls {
            let id = call[0].as_str().unwrap();
            assert!(
                [server.as_str(), client.as_str(), tap.as_str()].contains(&id) || id.len() < 8,
                "{id}"
            );
            let found = instance_by_id(&model, ctx, id, call[1].as_str());
            assert_eq!(json!(found), call[2], "{call}");
        }
    });
}
