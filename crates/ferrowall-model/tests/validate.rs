//! Each case in `testdata/goldens/validate.cases.json` was validated by OPNsense's own
//! BaseModel through `tools/goldens/validate.php`; the results are in `validate.php.json`.
//! Here the same case runs through ferrowall and every recorded result must match.

mod common;

use common::{golden, lab_with, testdata, RecordedConfigd};
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::{Context, Document, InstalledModels, Model, ModelDefinition};
use serde_json::{json, Value};

/// OPNsense 26.7's German catalog, cut down to the msgids `gettext.php` recorded.
fn german() -> Catalog {
    Catalog::load(&testdata("locale/de_DE/LC_MESSAGES/OPNsense.mo")).unwrap()
}

/// The same flow as `validate.php`'s `record()`.
fn run(case: &Value, catalog: &Catalog) -> Value {
    let items = case["items"].as_str().unwrap();
    let model = format!(
        "<model><mount>//OPNsense/golden</mount><version>1.0.0</version><description>golden</description><items>{items}</items></model>"
    );
    let mut lab = lab_with(case.get("document"));
    let result = (|| {
        if let Some(config) = case["config"].as_str() {
            let section = Document::parse(&format!("<golden>{config}</golden>"))?.root;
            *lab.find_or_create("OPNsense/golden") = section;
        }
        let system = SystemFiles::at(&testdata("system"));
        let models = InstalledModels::new(testdata("models"));
        let ctx = Context {
            document: &lab,
            system: &system,
            backend: &RecordedConfigd,
            models: &models,
            catalog,
        };
        let definition = ModelDefinition::parse(r"OPNsense\Golden\Golden", &model, "golden")?;
        let mut model = Model::load(&definition, &ctx)?;
        for set in case["sets"].as_array().unwrap() {
            model.set_nodes(set)?;
        }
        let changed: serde_json::Map<String, Value> = model
            .flat_nodes()
            .into_iter()
            .map(|node| (node.state.reference.clone(), Value::Bool(node.is_changed())))
            .collect();
        let (source, target) = match case.get("validate") {
            Some(pair) => (pair[0].as_str(), pair[1].as_str().unwrap()),
            None => (None, ""),
        };
        let messages = |full| {
            model
                .perform_validation(&ctx, full)
                .into_iter()
                .map(|message| json!([message.field, message.message]))
                .collect::<Vec<_>>()
        };
        let validated = |full| {
            model
                .validate(&ctx, source, target, full)
                .into_iter()
                .map(|(field, message)| json!([field, message]))
                .collect::<Vec<_>>()
        };
        Ok::<Value, ferrowall_model::Error>(json!({
            "changed": changed,
            "messages": messages(false),
            "messages_full": messages(true),
            "validate": validated(false),
            "validate_full": validated(true),
        }))
    })();
    result.unwrap_or_else(|err| json!({ "error": err.to_string() }))
}

/// Runs every case whose name is `prefix` or starts with `prefix `, returning PHP's results
/// after checking ours match them.
fn assert_matches_php(prefix: &str) -> Vec<Value> {
    matches_php_in(prefix, "validate.php.json", Catalog::english())
}

/// As `assert_matches_php`, against `recording`, made in `catalog`'s language; for `""`,
/// every case but the known differences, which have tests of their own.
fn matches_php_in(prefix: &str, recording: &str, catalog: &Catalog) -> Vec<Value> {
    let cases = golden("validate.cases.json");
    let recorded = golden(recording);
    let mut checked = Vec::new();
    for (case, expected) in cases
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded.as_array().unwrap())
    {
        let name = case["name"].as_str().unwrap();
        let wanted = if prefix.is_empty() {
            !name.starts_with("Known difference")
        } else {
            name == prefix || name.starts_with(&format!("{prefix} "))
        };
        if !wanted {
            continue;
        }
        assert_eq!(expected["name"], case["name"]);
        let mut expected = expected.clone();
        expected.as_object_mut().unwrap().shift_remove("name");
        assert_eq!(
            serde_json::to_string_pretty(&run(case, catalog)).unwrap(),
            serde_json::to_string_pretty(&expected).unwrap(),
            "{name}"
        );
        checked.push(expected);
    }
    assert!(!checked.is_empty(), "no cases for {prefix}");
    checked
}

#[test]
fn every_validation_case_matches_php_in_german() {
    matches_php_in("", "validate.de_DE.php.json", &german());
}

macro_rules! validation_matches_php {
    ($($test:ident => $prefix:literal,)*) => {
        $(
            #[test]
            fn $test() {
                assert_matches_php($prefix);
            }
        )*
    };
}

validation_matches_php! {
    validation_matches_php_for_unique_constraint => "UniqueConstraint",
    validation_matches_php_for_compared_to_field_constraint => "ComparedToFieldConstraint",
    validation_matches_php_for_depend_constraint => "DependConstraint",
    validation_matches_php_for_set_constraint => "SetConstraint",
    validation_matches_php_for_set_if_constraint => "SetIfConstraint",
    validation_matches_php_for_single_select_constraint => "SingleSelectConstraint",
    validation_matches_php_for_all_or_none_constraint => "AllOrNoneConstraint",
    validation_matches_php_for_references => "Reference",
    validation_matches_php_for_validators => "Validators",
    validation_matches_php_for_message_order => "Messages",
    validation_matches_php_for_alias_content_field => "AliasContentField",
    validation_matches_php_for_alias_name_field => "AliasNameField",
    validation_matches_php_for_group_name_field => "GroupNameField",
    validation_matches_php_for_firewall_interface_field => "InterfaceField firewall",
}

#[test]
fn unchanged_invalid_values_do_not_block_a_save() {
    let [php] = &assert_matches_php("Unchanged invalid stored values do not block a save")[..]
    else {
        panic!("one case");
    };
    assert_eq!(php["messages"], json!([]));
    assert_ne!(php["messages_full"], json!([]));
}

#[test]
fn a_field_set_back_to_its_value_is_unchanged() {
    let [php] = &assert_matches_php("Unchanged after being set back to the stored value")[..]
    else {
        panic!("one case");
    };
    assert_eq!(php["changed"]["f"], json!(false));
    assert_eq!(php["messages"], json!([]));
}

#[test]
fn full_validation_checks_stored_values() {
    let [php] = &assert_matches_php("Unchanged duplicates show only in a full validation")[..]
    else {
        panic!("one case");
    };
    assert_eq!(php["messages"], json!([]));
    assert_eq!(php["messages_full"].as_array().unwrap().len(), 2);
}

/// PHP resolves a constraint `type` in another case only once that class has been loaded in
/// the same process, so whether `dependconstraint` works depends on what ran before it.
/// ferrowall resolves the exact class name only, as PHP does before the class is loaded.
#[test]
fn a_lower_case_constraint_type_is_not_resolved() {
    let cases = golden("validate.cases.json");
    let case = cases
        .as_array()
        .unwrap()
        .iter()
        .find(|case| {
            case["name"] == "Known difference: a lower case type after its class is loaded"
        })
        .unwrap();
    assert_eq!(
        run(case, Catalog::english())["messages"],
        json!([["x", "proper"]])
    );
}

// The NetFlow model's own `performValidation()` (`models/OPNsense/Diagnostics/Netflow.php`):
// a NAT (egress only) interface must also be a listening one.

/// The messages after setting `capture` on the lab's (empty) NetFlow settings.
fn netflow_messages(capture: serde_json::Value, full: bool) -> Vec<(String, String)> {
    let lab = lab_with(None);
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: &lab,
        system: &system,
        backend: &RecordedConfigd,
        models: &models,
        catalog: Catalog::english(),
    };
    let definition =
        ModelDefinition::load(&testdata("models"), ferrowall_model::netflow::CLASS).unwrap();
    let mut model = Model::load(&definition, &ctx).unwrap();
    model.set_nodes(&json!({ "capture": capture })).unwrap();
    model
        .perform_validation(&ctx, full)
        .into_iter()
        .filter(|message| message.field.starts_with("capture."))
        .map(|message| (message.field, message.message))
        .collect()
}

#[test]
fn egress_interfaces_must_be_listening() {
    assert_eq!(
        netflow_messages(json!({"interfaces": "", "egress_only": "lan"}), false),
        [(
            "capture.interfaces".to_string(),
            "WAN interfaces missing in listening interfaces: lan".to_string()
        )]
    );
    assert_eq!(
        netflow_messages(json!({"interfaces": "lan", "egress_only": "lan"}), false),
        []
    );
    // Nothing changed and not a full validation: the lists aren't read.
    assert_eq!(netflow_messages(json!({}), false), []);
}
