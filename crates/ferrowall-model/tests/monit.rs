//! The Monit model over the Monit lab, against what OPNsense's own model did over the same
//! config (`tools/goldens/monit_rules.php`): its nodes and content, and per case
//! (`monit_rules.cases.json`) every message its `performValidation()` gives and every test's
//! type after it (PHP's pass sets a test's type from its condition; ferrowall's `derive()`).
mod common;
mod difference;

use common::{golden, lab_with, testdata, RecordedConfigd};
use difference::first_difference;
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::{Context, Document, InstalledModels, Model, ModelDefinition, Node};
use serde_json::{json, Value};

const CLASS: &str = ferrowall_model::monit::CLASS;

/// lab.in.xml with monit_lab.xml's `<monit>` in its `<OPNsense>`, as record.sh installs it.
fn monit_lab() -> Document {
    let mut lab = lab_with(None);
    let file =
        Document::parse(&std::fs::read_to_string(testdata("xml/monit_lab.xml")).unwrap()).unwrap();
    let monit = file
        .root
        .child("OPNsense")
        .and_then(|section| section.child("monit"))
        .unwrap()
        .clone();
    let parent = lab.find_or_create("OPNsense");
    match parent
        .children
        .iter_mut()
        .find(|node| matches!(node, Node::Element(e) if e.name == "monit"))
    {
        Some(slot) => *slot = Node::Element(monit),
        None => parent.children.push(Node::Element(monit)),
    }
    lab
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

#[test]
fn monit_loads_the_lab_as_php_does() {
    let lab = monit_lab();
    let recorded = golden("monit_rules.json");
    with_model(&lab, |model, ctx| {
        for (part, actual) in [
            ("nodes", model.get_nodes(ctx)),
            ("content", model.get_node_content(ctx)),
        ] {
            let difference = first_difference(&actual, &recorded[part], "");
            assert!(
                difference.is_none(),
                "{part}{}",
                difference.unwrap_or_default()
            );
        }
    });
}

/// One step of a case, as `apply_step()` runs it: the new item's uuid when it adds one.
fn apply_step(model: &mut Model, step: &Value) -> Option<String> {
    if let Some(path) = step["section"].as_str() {
        model
            .get_node_by_reference_mut(path)
            .unwrap()
            .set_nodes(&step["set"])
            .unwrap();
        return None;
    }
    let (reference, added) = if let Some(path) = step["add"].as_str() {
        let item = model
            .get_node_by_reference_mut(path)
            .unwrap()
            .add(None)
            .unwrap();
        let uuid = item.attribute("uuid").unwrap().to_string();
        (format!("{path}.{uuid}"), Some(uuid))
    } else {
        let path = step["item"].as_str()?;
        let (field, wanted) = (step["match"].as_str().unwrap(), &step["value"]);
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
        (format!("{path}.{uuid}"), None)
    };
    model
        .get_node_by_reference_mut(&reference)
        .unwrap()
        .set_nodes(&step["set"])
        .unwrap();
    added
}

/// One case, as `validate_case()` runs it: the messages, then the tests' types once the
/// model is saved (`derive()`, as PHP's pass leaves them).
fn run_case(case: &Value) -> Value {
    let lab = monit_lab();
    with_model(&lab, |mut model, ctx| {
        let steps = match case.get("steps") {
            Some(Value::Array(steps)) => steps.clone(),
            _ => vec![case.clone()],
        };
        let mut masks: Vec<(String, String)> = Vec::new();
        for step in &steps {
            if let Some(uuid) = apply_step(&mut model, step) {
                let mask = match masks.len() {
                    0 => "{new}".to_string(),
                    n => format!("{{new{n}}}"),
                };
                masks.push((uuid, mask));
            }
        }
        let full = case["full"].as_bool().unwrap_or(false);
        let messages: Vec<Value> = model
            .perform_validation(ctx, full)
            .into_iter()
            .map(|message| {
                let field = masks.iter().fold(message.field, |field, (uuid, mask)| {
                    field.replace(uuid, mask)
                });
                json!([field, message.message])
            })
            .collect();
        model.derive(ctx, full);
        let types: Vec<Value> = model
            .get_node_by_reference("test")
            .unwrap()
            .items()
            .map(|(_, test)| {
                json!([
                    test.child("name").unwrap().value(),
                    test.child("type").unwrap().value()
                ])
            })
            .collect();
        json!({"name": case["name"], "messages": messages, "types": types})
    })
}

#[test]
fn monit_validation_and_test_types_match_php() {
    let cases = golden("monit_rules.cases.json");
    let recorded = golden("monit_rules.validate.json");
    let mut checked = 0;
    for (case, expected) in cases
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded.as_array().unwrap())
    {
        assert_eq!(run_case(case), *expected, "{}", case["name"]);
        checked += 1;
    }
    assert_eq!(checked, 27);
}
