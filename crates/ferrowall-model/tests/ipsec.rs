//! The IPsec models over the IPsec lab, against what OPNsense's own models did over the same
//! config (`tools/goldens/ipsec_rules.php`): Swanctl's nodes and content, and every message
//! its `performValidation()` gives (`ipsec_rules.cases.json`).

mod common;

mod ipsec_lab;

use common::{golden, testdata};
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::ipsec::{IPSEC, SWANCTL};
use ferrowall_model::{
    Backend, Context, Document, Error, Field, InstalledModels, Model, ModelDefinition,
};
use ipsec_lab::ipsec_lab;
use serde_json::{json, Value};

/// configd as the recorder's guest answered over the lab: the legacy VTIs from the facts,
/// every other action from `record.sh configd`'s recordings.
#[derive(Debug)]
struct LabConfigd;

impl Backend for LabConfigd {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        // The IPsec helper's key step: each key as `ipsec_rules.php keys` recorded it.
        if let Some(rest) = action.strip_prefix("ferrowall ipsec 'key' '") {
            let input: Value = serde_json::from_str(
                &std::fs::read_to_string(rest.trim_end_matches('\'')).unwrap(),
            )
            .unwrap();
            let recorded = golden("ipsec_keys.json");
            let keys: Vec<Value> = input["keys"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    let key = format!(
                        "{}|{}",
                        item["type"].as_str().unwrap(),
                        item["key"].as_str().unwrap()
                    );
                    recorded[&key].clone()
                })
                .collect();
            return Ok(json!({ "keys": keys }).to_string());
        }
        if action == "ipsec list legacy_vti" {
            return Ok(golden("ipsec_rules.json")["legacy_vti"]
                .as_str()
                .unwrap()
                .to_string());
        }
        common::RecordedConfigd.configd_run(action)
    }
}

fn with_model<T>(lab: &Document, class: &str, run: impl FnOnce(Model, &Context) -> T) -> T {
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: lab,
        system: &system,
        backend: &LabConfigd,
        models: &models,
        catalog: Catalog::english(),
    };
    let definition = ModelDefinition::load(&testdata("models"), class).unwrap();
    let model = Model::load(&definition, &ctx).unwrap();
    run(model, &ctx)
}

/// The uuid of `path`'s item whose description (a key pair's name) is `label`.
fn uuid_of(model: &Model, path: &str, label: &str) -> String {
    let own = |node: &Field| {
        node.child("description")
            .or_else(|| node.child("name"))
            .map(|field| field.value().to_string())
            .unwrap_or_default()
    };
    model
        .get_node_by_reference(path)
        .unwrap()
        .items()
        .find(|(_, node)| own(node) == label)
        .map(|(uuid, _)| uuid.to_string())
        .unwrap()
}

/// Where `actual` first differs from `expected`, as a JSON pointer with both values.
fn first_difference(actual: &Value, expected: &Value, path: &str) -> Option<String> {
    match (actual, expected) {
        (Value::Object(a), Value::Object(e)) => {
            let (keys_a, keys_e): (Vec<_>, Vec<_>) = (a.keys().collect(), e.keys().collect());
            if keys_a != keys_e {
                return Some(format!("{path}: keys {keys_a:?} != {keys_e:?}"));
            }
            a.iter()
                .find_map(|(key, value)| first_difference(value, &e[key], &format!("{path}/{key}")))
        }
        (Value::Array(a), Value::Array(e)) if a.len() == e.len() => a
            .iter()
            .zip(e)
            .enumerate()
            .find_map(|(index, (a, e))| first_difference(a, e, &format!("{path}/{index}"))),
        _ if actual == expected => None,
        _ => Some(format!("{path}: {actual} != {expected}")),
    }
}

#[test]
fn swanctl_loads_the_lab_as_php_does() {
    let recorded = golden("ipsec_rules.json");
    with_model(&ipsec_lab(), SWANCTL, |model, ctx| {
        for (name, actual) in [
            ("nodes", model.get_nodes(ctx)),
            ("content", model.get_node_content(ctx)),
        ] {
            let difference = first_difference(&actual, &recorded[name], "");
            assert!(
                difference.is_none(),
                "{name}{}",
                difference.unwrap_or_default()
            );
        }
    });
}

/// The cases `keep` picks, each against its recording; how many ran.
fn validation_matches_php(keep: impl Fn(&Value) -> bool) -> usize {
    let cases: Vec<Value> = serde_json::from_str(
        &std::fs::read_to_string(testdata("goldens/ipsec_rules.cases.json")).unwrap(),
    )
    .unwrap();
    let recorded = golden("ipsec_rules.validate.json");
    let mut checked = 0;
    for (case, expected) in cases.iter().zip(recorded.as_array().unwrap()) {
        if !keep(case) {
            continue;
        }
        let class = if case["model"] == "ipsec" {
            IPSEC
        } else {
            SWANCTL
        };
        let path = case["path"].as_str().unwrap();
        let actual = with_model(&ipsec_lab(), class, |mut model, ctx| {
            let (uuid, mask) = match case["item"].as_str() {
                Some(label) => (uuid_of(&model, path, label), false),
                None => {
                    let item = model
                        .get_node_by_reference_mut(path)
                        .unwrap()
                        .add(None)
                        .unwrap();
                    (item.attribute("uuid").unwrap().to_string(), true)
                }
            };
            let reference = format!("{path}.{uuid}");
            model
                .get_node_by_reference_mut(&reference)
                .unwrap()
                .set_nodes(&case["set"])
                .unwrap();
            let full = case["full"].as_bool().unwrap_or(false);
            let validation = model.perform_validation(ctx, full);
            // performValidation() stores what it parsed of each changed key pair.
            model.derive(ctx, full);
            let messages: Vec<Value> = validation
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
            let node = model.get_node_by_reference(&reference).unwrap();
            let read: serde_json::Map<String, Value> = case["read"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|name| {
                    let name = name.as_str().unwrap();
                    (name.to_string(), json!(node.child(name).unwrap().value()))
                })
                .collect();
            // json_encode() writes an empty array as a list.
            let read = if read.is_empty() {
                json!([])
            } else {
                Value::Object(read)
            };
            json!({"name": case["name"], "messages": messages, "read": read})
        });
        assert_eq!(actual, *expected, "{}", case["name"]);
        checked += 1;
    }
    checked
}

#[test]
fn swanctl_validation_matches_php() {
    assert_eq!(validation_matches_php(|case| case["model"] != "ipsec"), 23);
}

/// Review Focus 1: key pairs that don't parse or don't match, their stored size and
/// fingerprint, and the pre-shared keys' own checks.
#[test]
fn ipsec_key_pairs_match_php() {
    assert_eq!(validation_matches_php(|case| case["model"] == "ipsec"), 15);
}
