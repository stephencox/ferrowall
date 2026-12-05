//! The IDS model over the IDS lab, against what OPNsense's own model did over the same
//! config and installed rules (`tools/goldens/ids_rules.php`): its nodes and content with
//! configd's rule metadata (PolicyContentField), the adjustments with their rule info
//! (PolicyRulesField after queryRuleInfo()), the rule overrides per sid and default, the
//! file nodes, and per case (`ids_rules.cases.json`) every message and the adjustments
//! after it.
mod common;
mod difference;

use common::{golden, lab_with, testdata};
use difference::first_difference;
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::{
    Backend, Context, Document, Error, InstalledModels, Model, ModelDefinition, Node,
};
use serde_json::{json, Value};

const CLASS: &str = ferrowall_model::ids::CLASS;

fn facts() -> Value {
    golden("ids_rules.json")
}

/// configd as the lab's box answered: its rule lists as recorded with the facts.
#[derive(Debug)]
struct LabConfigd;

impl Backend for LabConfigd {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        let key = match action {
            "ids list rulemetadata" => "list_rulemetadata",
            "ids list rules" => "list_rules",
            other => return common::RecordedConfigd.configd_run(other),
        };
        Ok(facts()[key].as_str().unwrap().to_string())
    }
}

/// lab.in.xml with ids_lab.xml's opt1 and `<IDS>`, as record.sh installs them.
fn ids_lab() -> Document {
    let mut lab = lab_with(None);
    let file =
        Document::parse(&std::fs::read_to_string(testdata("xml/ids_lab.xml")).unwrap()).unwrap();
    for (parent, tag) in [("interfaces", "opt1"), ("OPNsense", "IDS")] {
        let section = file
            .root
            .child(parent)
            .and_then(|found| found.child(tag))
            .unwrap()
            .clone();
        let target = lab.find_or_create(parent);
        match target
            .children
            .iter_mut()
            .find(|node| matches!(node, Node::Element(e) if e.name == tag))
        {
            Some(slot) => *slot = Node::Element(section),
            None => target.children.push(Node::Element(section)),
        }
    }
    lab
}

fn with_model<T>(lab: &Document, run: impl FnOnce(Model, &Context) -> T) -> T {
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: lab,
        system: &system,
        backend: &LabConfigd,
        models: &models,
        catalog: Catalog::english(),
    };
    let definition = ModelDefinition::load(&testdata("models"), CLASS).unwrap();
    let model = Model::load(&definition, &ctx).unwrap();
    run(model, &ctx)
}

fn same(actual: &Value, expected: &Value, what: &str) {
    let difference = first_difference(actual, expected, "");
    assert!(
        difference.is_none(),
        "{what}{}",
        difference.unwrap_or_default()
    );
}

#[test]
fn ids_loads_the_lab_as_php_does() {
    let lab = ids_lab();
    let recorded = facts();
    with_model(&lab, |model, ctx| {
        same(&model.get_nodes(ctx), &recorded["nodes"], "nodes");
        same(
            &model.get_node_content(ctx),
            &recorded["content"],
            "content",
        );
    });
}

#[test]
fn policy_rules_get_their_rule_info_when_asked() {
    let lab = ids_lab();
    with_model(&lab, |mut model, ctx| {
        ferrowall_model::ids::query_rule_info(&mut model, ctx).unwrap();
        let rules = model.get_node_by_reference("rules").unwrap().get_nodes(ctx);
        same(&rules, &facts()["rules_with_info"], "rules");
    });
}

#[test]
fn ids_overrides_match_php() {
    let lab = ids_lab();
    let recorded = facts();
    with_model(&lab, |mut model, ctx| {
        let mut checked = 0;
        for entry in recorded["overrides"].as_array().unwrap() {
            let (kind, sid, default) = (
                entry[0].as_str().unwrap(),
                entry[1].as_str().unwrap(),
                entry[2].as_str().unwrap(),
            );
            let actual = match kind {
                "status" => ferrowall_model::ids::rule_status(&model, sid, json!(default)),
                "action" => ferrowall_model::ids::rule_action(&model, ctx, sid, default, false),
                _ => ferrowall_model::ids::rule_action(&model, ctx, sid, default, true),
            };
            assert_eq!(actual, entry[3], "{kind} {sid} {default}");
            checked += 1;
        }
        assert_eq!(checked, 45);
        let known = ferrowall_model::ids::file_node(&mut model, "emerging-scan.rules").unwrap();
        let unknown = ferrowall_model::ids::file_node(&mut model, "lab-new.rules").unwrap();
        let describe = |reference: &str, uuid: Option<&str>| {
            let node = model.get_node_by_reference(reference).unwrap();
            json!([
                node.child("filename").unwrap().value(),
                node.child("enabled").unwrap().value(),
                uuid.map_or_else(|| node.attribute("uuid").unwrap().to_string(), String::from),
            ])
        };
        assert_eq!(
            json!([describe(&known, None), describe(&unknown, Some("{new}"))]),
            recorded["file_nodes"]
        );
        let files = model
            .get_node_by_reference("files.file")
            .unwrap()
            .items()
            .count();
        assert_eq!(json!(files), recorded["files_after"]);
    });
}

fn uuid_pattern() -> regex::Regex {
    regex::Regex::new("[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}")
        .unwrap()
}

fn run_case(case: &Value) -> Value {
    let lab = ids_lab();
    with_model(&lab, |mut model, ctx| {
        let mut masks: Vec<(String, String)> = Vec::new();
        if let Some(values) = case.get("set_model") {
            model.set_nodes(values).unwrap();
        } else if let Some(path) = case["add"].as_str() {
            let item = model
                .get_node_by_reference_mut(path)
                .unwrap()
                .add(None)
                .unwrap();
            item.set_nodes(&case["set"]).unwrap();
            masks.push((item.attribute("uuid").unwrap().to_string(), "{new}".into()));
        }
        for step in case["overrides"].as_array().into_iter().flatten() {
            let sid = step[1].as_str().unwrap();
            match step[0].as_str().unwrap() {
                "enable" => ferrowall_model::ids::enable_rule(&mut model, sid).unwrap(),
                "disable" => ferrowall_model::ids::disable_rule(&mut model, sid).unwrap(),
                _ => ferrowall_model::ids::set_action(&mut model, sid, step[2].as_str().unwrap())
                    .unwrap(),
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
                // An override's new rule has a random uuid.
                let field = uuid_pattern().replace_all(&field, "<uuid>").into_owned();
                json!([field, message.message])
            })
            .collect();
        let rules: Vec<Value> = model
            .get_node_by_reference("rules.rule")
            .unwrap()
            .items()
            .map(|(_, rule)| {
                json!([
                    rule.child("sid").unwrap().value(),
                    rule.child("enabled").unwrap().value(),
                    rule.child("action").unwrap().value()
                ])
            })
            .collect();
        json!({"name": case["name"], "messages": messages, "rules": rules})
    })
}

#[test]
fn ids_validation_matches_php() {
    let cases = golden("ids_rules.cases.json");
    let recorded = golden("ids_rules.validate.json");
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
    assert_eq!(checked, 13);
}
