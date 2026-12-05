//! The DHCP models over the DHCP lab, against what OPNsense's own models did over the same
//! config (`tools/goldens/dhcp_rules.php`): each model's nodes and content, and per case
//! (`dhcp_rules.cases.json`) every message its `performValidation()` gives.

mod common;
mod dhcp_lab;
mod difference;

use common::{golden, testdata, RecordedConfigd};
use dhcp_lab::dhcp_lab;
use difference::first_difference;
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::{
    Backend, Context, Document, Error, InstalledModels, Model, ModelDefinition, Node,
};
use serde_json::{json, Value};

/// configd as the lab's box answered: `service list` as recorded with the facts.
#[derive(Debug)]
struct LabConfigd {
    service_list: String,
}

impl Backend for LabConfigd {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        if action == "service list" {
            return Ok(self.service_list.clone());
        }
        RecordedConfigd.configd_run(action)
    }
}

fn facts() -> Value {
    golden("dhcp_rules.json")
}

fn with_model<T>(lab: &Document, class: &str, run: impl FnOnce(Model, &Context) -> T) -> T {
    let backend = LabConfigd {
        service_list: facts()["service_list"].as_str().unwrap().to_string(),
    };
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: lab,
        system: &system,
        backend: &backend,
        models: &models,
        catalog: Catalog::english(),
    };
    let definition = ModelDefinition::load(&testdata("models"), class).unwrap();
    let model = Model::load(&definition, &ctx).unwrap();
    run(model, &ctx)
}

/// The models `facts` loaded, each against the recording (those PHP loads that ferrowall
/// ports so far).
fn loads_as_php_does(classes: &[&str]) {
    let lab = dhcp_lab();
    let recorded = facts();
    for class in classes {
        with_model(&lab, class, |model, ctx| {
            for (part, actual) in [
                ("nodes", model.get_nodes(ctx)),
                ("content", model.get_node_content(ctx)),
            ] {
                let difference = first_difference(&actual, &recorded[*class][part], "");
                assert!(
                    difference.is_none(),
                    "{class} {part}{}",
                    difference.unwrap_or_default()
                );
            }
        });
    }
}

#[test]
fn the_relay_radvd_and_kea_agents_load_the_lab_as_php_does() {
    loads_as_php_does(&[
        r"OPNsense\Radvd\Radvd",
        r"OPNsense\DHCRelay\DHCRelay",
        r"OPNsense\Kea\KeaCtrlAgent",
        r"OPNsense\Kea\KeaDdns",
    ]);
}

/// The case's `virtualip` in place of the lab's own.
fn with_virtualip(lab: &mut Document, xml: &str) {
    let section = Document::parse(xml).unwrap().root;
    lab.root
        .children
        .retain(|node| !matches!(node, Node::Element(e) if e.name == "virtualip"));
    lab.root.children.push(Node::Element(section));
}

/// One case of `dhcp_rules.cases.json`, as `validate_case()` runs it.
fn run_case(case: &Value) -> Value {
    let mut lab = dhcp_lab();
    if let Some(xml) = case["virtualip"].as_str() {
        with_virtualip(&mut lab, xml);
    }
    let class = case["model"].as_str().unwrap();
    with_model(&lab, class, |mut model, ctx| {
        let mut mask = None;
        if let Some(values) = case.get("set_model") {
            model.set_nodes(values).unwrap();
        } else {
            let reference = if let Some(path) = case["add"].as_str() {
                let item = model
                    .get_node_by_reference_mut(path)
                    .unwrap()
                    .add(None)
                    .unwrap();
                let uuid = item.attribute("uuid").unwrap().to_string();
                mask = Some(uuid.clone());
                format!("{path}.{uuid}")
            } else {
                let path = case["item"].as_str().unwrap();
                let (field, wanted) = (case["match"].as_str().unwrap(), &case["value"]);
                let uuid = model
                    .get_node_by_reference(path)
                    .unwrap()
                    .items()
                    .find(|(_, item)| {
                        item.child(field)
                            .is_some_and(|f| json!(f.value()) == *wanted)
                    })
                    .map(|(uuid, _)| uuid.to_string())
                    .unwrap();
                format!("{path}.{uuid}")
            };
            model
                .get_node_by_reference_mut(&reference)
                .unwrap()
                .set_nodes(&case["set"])
                .unwrap();
            model.reflect(&reference);
        }
        let full = case["full"].as_bool().unwrap_or(false);
        let messages: Vec<Value> = model
            .perform_validation(ctx, full)
            .into_iter()
            .map(|message| {
                let field = match &mask {
                    Some(uuid) => message.field.replace(uuid, "{new}"),
                    None => message.field,
                };
                json!([field, message.message])
            })
            .collect();
        json!({"name": case["name"], "messages": messages})
    })
}

/// The recorded cases whose model is one of `classes`; how many ran.
fn validation_matches_php(classes: &[&str]) -> usize {
    let cases = golden("dhcp_rules.cases.json");
    let recorded = golden("dhcp_rules.validate.json");
    let mut checked = 0;
    for (case, expected) in cases
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded.as_array().unwrap())
    {
        if !classes.contains(&case["model"].as_str().unwrap()) {
            continue;
        }
        assert_eq!(run_case(case), *expected, "{}", case["name"]);
        checked += 1;
    }
    checked
}

#[test]
fn radvd_and_dhcrelay_validation_matches_php() {
    assert_eq!(
        validation_matches_php(&[r"OPNsense\Radvd\Radvd", r"OPNsense\DHCRelay\DHCRelay"]),
        17
    );
}
