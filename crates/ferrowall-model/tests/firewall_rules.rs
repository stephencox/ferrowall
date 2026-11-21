//! The Filter and DNat models over the rules lab, against what OPNsense's own models did over
//! the same config (`tools/goldens/firewall_rules.php`): each rule's priority, the legacy
//! port forwards' load and save, where the Source NAT mode is saved, and every message their
//! own `performValidation()` gives (`firewall_rules.cases.json`).

mod common;

use common::{golden, lab_with, testdata, RecordedConfigd};
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::legacy_config::to_array;
use ferrowall_model::{Context, Document, InstalledModels, Model, ModelDefinition, Node};
use serde_json::{json, Value};

/// `lab.in.xml` with `rules_lab.xml`'s sections in their places, as `firewall_seed.sh
/// combine-rules` makes it for the recorders.
fn rules_lab() -> Document {
    let mut lab = lab_with(None);
    let sections =
        Document::parse(&std::fs::read_to_string(testdata("xml/rules_lab.xml")).unwrap()).unwrap();
    for section in sections.root.elements() {
        let parent = match section.name.as_str() {
            "Alias" | "Category" | "Filter" => lab.find_or_create("OPNsense/Firewall"),
            "TrafficShaper" => lab.find_or_create("OPNsense"),
            _ => &mut lab.root,
        };
        let slot = parent
            .children
            .iter_mut()
            .find(|node| matches!(node, Node::Element(e) if e.name == section.name))
            .expect("the lab has each section");
        *slot = Node::Element(section.clone());
    }
    lab
}

/// The lab with its `<nat>` replaced by `legacy_forwards.xml`'s, as `install_nat()` does.
fn with_legacy_forwards(mut lab: Document) -> Document {
    let nat =
        Document::parse(&std::fs::read_to_string(testdata("xml/legacy_forwards.xml")).unwrap())
            .unwrap()
            .root;
    lab.root
        .children
        .retain(|node| !matches!(node, Node::Element(e) if e.name == "nat"));
    lab.root.children.push(Node::Element(nat));
    lab
}

fn load(document: &Document, class: &str) -> Model {
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = context(document, &system, &models);
    let definition = ModelDefinition::load(&testdata("models"), class).unwrap();
    Model::load(&definition, &ctx).unwrap()
}

fn context<'a>(
    document: &'a Document,
    system: &'a SystemFiles,
    models: &'a InstalledModels,
) -> Context<'a> {
    Context {
        document,
        system,
        backend: &RecordedConfigd,
        models,
        catalog: Catalog::english(),
    }
}

/// Every uuid not in `known` as `{new1}`, `{new2}`... in order of appearance, as
/// `mask_new()` does.
fn mask_new(value: &Value, known: &[&str]) -> Value {
    let pattern =
        regex::Regex::new("[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}")
            .unwrap();
    let mut found: Vec<String> = Vec::new();
    let original = value.to_string();
    let text = pattern.replace_all(&original, |caps: &regex::Captures| {
        let uuid = caps[0].to_string();
        if known.contains(&uuid.as_str()) {
            return uuid;
        }
        let at = match found.iter().position(|seen| *seen == uuid) {
            Some(at) => at,
            None => {
                found.push(uuid);
                found.len() - 1
            }
        };
        format!("{{new{}}}", at + 1)
    });
    serde_json::from_str(&text).unwrap()
}

#[test]
fn rule_priorities_match_php() {
    let lab = rules_lab();
    let model = load(&lab, r"OPNsense\Firewall\Filter");
    let mut found = Vec::new();
    for path in ["rules.rule", "snatrules.rule", "npt.rule", "onetoone.rule"] {
        for (uuid, rule) in model.fields().find(path).unwrap().items() {
            let value = |tag: &str| rule.child(tag).unwrap().value().to_string();
            found.push(json!([
                path,
                uuid,
                value("sort_order"),
                value("prio_group")
            ]));
        }
    }
    assert_eq!(
        Value::Array(found),
        golden("firewall_rules.json")["priorities"]
    );
}

#[test]
fn legacy_port_forwards_load_and_save_as_php_does() {
    let mut lab = with_legacy_forwards(rules_lab());
    let recorded = &golden("firewall_rules.json")["legacy_forwards"];
    let known = ["cccccccc-cccc-4ccc-8ccc-cccccccccccc"];
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let snapshot = lab.clone();
    let ctx = context(&snapshot, &system, &models);
    let definition = ModelDefinition::load(&testdata("models"), r"OPNsense\Firewall\DNat").unwrap();
    let model = Model::load(&definition, &ctx).unwrap();
    assert_eq!(mask_new(&model.get_nodes(&ctx), &known), recorded["nodes"]);
    model
        .serialize_to_config(&mut lab, &ctx, false, true)
        .unwrap();
    let nat = to_array(lab.root.child("nat").unwrap());
    assert_eq!(mask_new(&nat, &known), recorded["nat"]);
}

#[test]
fn the_source_nat_mode_is_saved_where_php_saves_it() {
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let definition =
        ModelDefinition::load(&testdata("models"), r"OPNsense\Firewall\Filter").unwrap();
    let mut found = Vec::new();
    for case in golden("firewall_rules.json")["snat_modes"]
        .as_array()
        .unwrap()
    {
        let mut lab = rules_lab();
        let outbound = lab.find_or_create("nat/outbound");
        outbound
            .children
            .retain(|node| !matches!(node, Node::Element(e) if e.name == "mode"));
        if let Some(stored) = case["stored"].as_str() {
            outbound.append_element("mode").set_text(stored);
        }
        let snapshot = lab.clone();
        let ctx = context(&snapshot, &system, &models);
        let mut model = Model::load(&definition, &ctx).unwrap();
        let loaded = model
            .fields()
            .find("general.snat_mode")
            .unwrap()
            .value()
            .to_string();
        let set = case["set"].as_str().unwrap();
        model
            .set_nodes(&json!({"general": {"snat_mode": set}}))
            .unwrap();
        model
            .serialize_to_config(&mut lab, &ctx, false, true)
            .unwrap();
        let saved = lab
            .root
            .child("nat")
            .and_then(|nat| nat.child("outbound"))
            .and_then(|outbound| outbound.child("mode"))
            .map(ferrowall_model::Element::text);
        found.push(json!({"stored": case["stored"], "loaded": loaded, "set": set, "saved": saved}));
    }
    assert_eq!(
        Value::Array(found),
        golden("firewall_rules.json")["snat_modes"]
    );
}

/// Each validation case of `class`: a new item at its path given its values, then the
/// changed fields' messages, the new uuid written `{new}`.
fn validation_matches_php(class: &str) -> usize {
    let lab = rules_lab();
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = context(&lab, &system, &models);
    let cases: Vec<Value> = serde_json::from_str(
        &std::fs::read_to_string(testdata("goldens/firewall_rules.cases.json")).unwrap(),
    )
    .unwrap();
    let recorded = golden("firewall_rules.validate.json");
    let short = class.rsplit('\\').next().unwrap();
    let definition = ModelDefinition::load(&testdata("models"), class).unwrap();
    let loaded = Model::load(&definition, &ctx).unwrap();
    let mut checked = 0;
    for (case, expected) in cases.iter().zip(recorded.as_array().unwrap()) {
        if case["model"] != short {
            continue;
        }
        let mut model = loaded.clone();
        let item = model
            .get_node_by_reference_mut(case["path"].as_str().unwrap())
            .unwrap()
            .add(None)
            .unwrap();
        let uuid = item.attribute("uuid").unwrap().to_string();
        item.set_nodes(&case["set"]).unwrap();
        let messages: Vec<Value> = model
            .perform_validation(&ctx, false)
            .into_iter()
            .map(|message| json!([message.field.replace(&uuid, "{new}"), message.message]))
            .collect();
        assert_eq!(
            json!({"name": case["name"], "messages": messages}),
            *expected,
            "{}",
            case["name"]
        );
        checked += 1;
    }
    checked
}

#[test]
fn filter_validation_matches_php() {
    assert_eq!(validation_matches_php(r"OPNsense\Firewall\Filter"), 46);
}

#[test]
fn dnat_validation_matches_php() {
    assert_eq!(validation_matches_php(r"OPNsense\Firewall\DNat"), 5);
}

#[test]
fn the_anti_lockout_rows_follow_the_web_gui_and_ssh() {
    let recorded = golden("firewall_rules.json");
    let cases = recorded["anti_lockout"].as_array().unwrap();
    let mut found = Vec::new();
    for case in cases {
        let name = case[0].as_str().unwrap();
        let mut lab = rules_lab();
        let webgui = lab.find_or_create("system/webgui");
        let remove = |element: &mut ferrowall_model::Element, name: &str| {
            element
                .children
                .retain(|node| !matches!(node, Node::Element(e) if e.name == name));
        };
        match name {
            "lab" => {}
            "https, redirect on" => {
                remove(webgui, "protocol");
                remove(webgui, "port");
                webgui.append_element("protocol").set_text("https");
            }
            "https on a port, no redirect" => {
                remove(webgui, "protocol");
                remove(webgui, "port");
                webgui.append_element("protocol").set_text("https");
                webgui.append_element("port").set_text("4443");
                webgui.append_element("disablehttpredirect").set_text("1");
            }
            "ssh on its own port" => {
                lab.find_or_create("system/ssh")
                    .append_element("port")
                    .set_text("2222");
            }
            "ssh off" => remove(lab.find_or_create("system/ssh"), "enabled"),
            "noantilockout" => {
                webgui.append_element("noantilockout").set_text("1");
            }
            "no lan, opt2 and wan" => {
                let interfaces = lab.find_or_create("interfaces");
                remove(interfaces, "lan");
                interfaces
                    .append_element("wan")
                    .append_element("if")
                    .set_text("vtnet1");
                interfaces
                    .append_element("opt2")
                    .append_element("if")
                    .set_text("vtnet2");
            }
            "only lo0" => remove(lab.find_or_create("interfaces"), "lan"),
            other => panic!("no such case {other}"),
        }
        let answer = match ferrowall_model::firewall::util::anti_lockout(&lab) {
            Some((interface, ports)) => json!({ interface: ports }),
            None => json!([]),
        };
        found.push(json!([name, answer]));
    }
    assert_eq!(Value::Array(found), recorded["anti_lockout"]);
}

#[test]
fn a_model_load_reads_each_related_model_once() {
    // Every filter rule relates to the aliases (overload), the categories and the shaper
    // (twice): loaded once per rule, a few hundred rules took seconds to load.
    let lab = rules_lab();
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = context(&lab, &system, &models);
    let definition =
        ModelDefinition::load(&testdata("models"), r"OPNsense\Firewall\Filter").unwrap();
    Model::load(&definition, &ctx).unwrap();
    let rules = lab.find("//OPNsense/Firewall/Filter/rules/rule").len();
    assert!(rules >= 10, "{rules}");
    // Alias, Category and TrafficShaper, each with what they relate to in turn.
    assert!(models.load_count() <= 6, "{} loads", models.load_count());
}
