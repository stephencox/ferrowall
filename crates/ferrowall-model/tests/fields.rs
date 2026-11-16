//! Each case in `testdata/goldens/fields.cases.json` was run through OPNsense's own
//! BaseModel by `tools/goldens/fields.php`; the results are in `fields.php.json`. Here the
//! same case runs through ferrowall and every recorded result must match.

use std::cmp::Ordering;
use std::path::PathBuf;
use std::sync::LazyLock;

use ferrowall_model::fields::SystemFiles;
use ferrowall_model::{
    load_fields, strnatcasecmp, Backend, Context, Document, Element, Error, ModelDefinition, Node,
};
use regex::Regex;
use serde_json::{json, Value};

static UUID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}").unwrap()
});
static UNIQID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9a-f]{14}\.[0-9]{8}").unwrap());

fn testdata(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

fn golden(name: &str) -> Value {
    let path = testdata("goldens").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// configd's answers as the throwaway VM gave them (`record.sh configd`); any other action
/// fails, as configd would for an unknown one.
#[derive(Debug)]
struct RecordedConfigd;

impl Backend for RecordedConfigd {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        let file = testdata("configd").join(format!("{}.json", action.replace(' ', "_")));
        std::fs::read_to_string(&file)
            .map_err(|_| Error::Model(format!("configd: unknown action {action}")))
    }
}

/// The lab config with the case's root sections swapped in, as `install_document()` does.
fn lab_with(sections: Option<&Value>) -> Document {
    let mut lab =
        Document::parse(&std::fs::read_to_string(testdata("xml/lab.in.xml")).unwrap()).unwrap();
    let sections: Vec<Element> = sections
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|xml| Document::parse(xml.as_str().unwrap()).unwrap().root)
                .collect()
        })
        .unwrap_or_default();
    lab.root.children.retain(
        |node| !matches!(node, Node::Element(e) if sections.iter().any(|s| s.name == e.name)),
    );
    lab.root
        .children
        .extend(sections.into_iter().map(Node::Element));
    lab
}

fn mask(text: &str) -> String {
    UNIQID
        .replace_all(&UUID.replace_all(text, "<uuid>"), "<uniqid>")
        .into_owned()
}

fn masked(value: &Value) -> Value {
    serde_json::from_str(&mask(&value.to_string())).unwrap()
}

/// The same flow as `fields.php`'s `record()`.
fn run(case: &Value) -> Value {
    let items = case["items"].as_str().unwrap();
    let model = format!(
        "<model><mount>//OPNsense/golden</mount><version>1.0.0</version><description>golden</description><items>{items}</items></model>"
    );
    // The throwaway VM recorded these against its own config, which is the lab config.
    let lab = lab_with(case.get("document"));
    let system = SystemFiles::at(&testdata("system"));
    let ctx = Context {
        document: &lab,
        system: &system,
        backend: &RecordedConfigd,
    };
    let result = (|| {
        let definition = ModelDefinition::parse(r"OPNsense\Golden\Golden", &model, "golden")?;
        let section = match case["config"].as_str() {
            Some(config) => Some(Document::parse(&format!("<golden>{config}</golden>"))?.root),
            None => None,
        };
        let (mut root, _) = load_fields(&definition.items, section.as_ref(), &ctx)?;
        if let Some(set) = case.get("set") {
            root.set_nodes(set)?;
        }
        let changed: serde_json::Map<String, Value> = root
            .flat_nodes()
            .into_iter()
            .map(|node| (node.state.reference.clone(), Value::Bool(node.is_changed())))
            .collect();
        let messages = |full| {
            root.perform_validation(&ctx, full)
                .into_iter()
                .map(|message| json!([message.field, message.message]))
                .collect::<Vec<_>>()
        };
        let mut section = ferrowall_model::Element::new("golden");
        root.add_to_xml(&mut section);
        let mut result = json!({
            "nodes": root.get_nodes(&ctx),
            "changed": changed,
            "messages": messages(false),
            "messages_full": messages(true),
            "xml": Document { root: section }.to_xml(),
        });
        if let Some(sort) = case.get("sorted_by") {
            let fields: Vec<&str> = sort["fields"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f.as_str().unwrap())
                .collect();
            let array = root.find(sort["path"].as_str().unwrap()).unwrap();
            let descending = sort["descending"].as_bool().unwrap_or(false);
            let order: Vec<Value> = array
                .sorted_by(&fields, descending, &ctx)
                .into_iter()
                .map(|item| json!(item.attribute("uuid")))
                .collect();
            result["sorted"] = Value::Array(order);
        }
        Ok::<Value, ferrowall_model::Error>(result)
    })();
    match result {
        Ok(result) => masked(&result),
        Err(err) => json!({ "error": err.to_string() }),
    }
}

/// PHP's `asXML()` and our writer differ in how they escape, so both are compared after
/// being read and written by the same formatter.
fn normalise(mut expected: Value) -> Value {
    if let Some(xml) = expected.get("xml").and_then(Value::as_str) {
        // fields.php put its placeholders in before the XML was read, where `<uniqid>`
        // would be a tag, so they are swapped for plain tokens while it is formatted.
        let tokens = xml
            .replace("<uuid>", "__uuid__")
            .replace("<uniqid>", "__uniqid__");
        let canonical = Document::parse(&tokens)
            .unwrap()
            .to_xml()
            .replace("__uuid__", "<uuid>")
            .replace("__uniqid__", "<uniqid>");
        expected["xml"] = Value::String(canonical);
    }
    expected.as_object_mut().unwrap().shift_remove("name");
    expected
}

fn assert_matches_php(prefix: &str) {
    let cases = golden("fields.cases.json");
    let recorded = golden("fields.php.json");
    let mut checked = 0;
    for (case, expected) in cases
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded.as_array().unwrap())
    {
        let name = case["name"].as_str().unwrap();
        if name != prefix && !name.starts_with(&format!("{prefix} ")) {
            continue;
        }
        assert_eq!(expected["name"], case["name"]);
        let expected = normalise(expected.clone());
        let actual = run(case);
        assert_eq!(
            serde_json::to_string_pretty(&actual).unwrap(),
            serde_json::to_string_pretty(&expected).unwrap(),
            "{name}"
        );
        checked += 1;
    }
    assert!(checked > 0, "no cases for {prefix}");
}

macro_rules! field_matches_php {
    ($($test:ident => $prefix:literal,)*) => {
        $(
            #[test]
            fn $test() {
                assert_matches_php($prefix);
            }
        )*
    };
}

field_matches_php! {
    field_matches_php_for_text_field => "TextField",
    field_matches_php_for_strict_text_field => "StrictTextField",
    field_matches_php_for_description_field => "DescriptionField",
    field_matches_php_for_update_only_text_field => "UpdateOnlyTextField",
    field_matches_php_for_base64_field => "Base64Field",
    field_matches_php_for_boolean_field => "BooleanField",
    field_matches_php_for_integer_field => "IntegerField",
    field_matches_php_for_numeric_field => "NumericField",
    field_matches_php_for_email_field => "EmailField",
    field_matches_php_for_url_field => "UrlField",
    field_matches_php_for_json_field => "JsonField",
    field_matches_php_for_unique_id_field => "UniqueIdField",
    field_matches_php_for_auto_number_field => "AutoNumberField",
    field_matches_php_for_array_field => "ArrayField",
    field_matches_php_for_container_field => "ContainerField",
    field_matches_php_for_option_field => "OptionField",
    field_matches_php_for_csv_list_field => "CSVListField",
    field_matches_php_for_hostname_field => "HostnameField",
    field_matches_php_for_mac_address_field => "MacAddressField",
    field_matches_php_for_network_field => "NetworkField",
    field_matches_php_for_ip_port_field => "IPPortField",
    field_matches_php_for_port_field => "PortField",
    field_matches_php_for_protocol_field => "ProtocolField",
    field_matches_php_for_country_field => "CountryField",
    field_matches_php_for_interface_field => "InterfaceField",
    field_matches_php_for_certificate_field => "CertificateField",
    field_matches_php_for_auth_group_field => "AuthGroupField",
    field_matches_php_for_authentication_server_field => "AuthenticationServerField",
    field_matches_php_for_network_alias_field => "NetworkAliasField",
    field_matches_php_for_virtual_ip_field => "VirtualIPField",
    field_matches_php_for_legacy_link_field => "LegacyLinkField",
    field_matches_php_for_configd_actions_field => "ConfigdActionsField",
    field_matches_php_for_json_key_value_store_field => "JsonKeyValueStoreField",
    set_nodes_errors_match_php => "setNodes",
    unknown_setters_are_ignored_like_php => "unknown setters are ignored",
}

#[test]
fn strnatcasecmp_matches_php() {
    let pairs = golden("strnatcasecmp.cases.json");
    let recorded = golden("strnatcasecmp.php.json");
    for (pair, expected) in pairs
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded.as_array().unwrap())
    {
        let (a, b) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
        let expected = match expected.as_i64().unwrap() {
            -1 => Ordering::Less,
            0 => Ordering::Equal,
            _ => Ordering::Greater,
        };
        assert_eq!(strnatcasecmp(a, b), expected, "strnatcasecmp({a:?}, {b:?})");
    }
}

#[derive(Debug)]
struct ConfigdDown;

impl Backend for ConfigdDown {
    fn configd_run(&self, _action: &str) -> Result<String, Error> {
        Err(Error::Model("configd: connection refused".into()))
    }
}

#[test]
fn configd_failure_is_an_error_not_an_empty_list() {
    let lab = lab_with(None);
    let system = SystemFiles::at(&testdata("system"));
    let ctx = Context {
        document: &lab,
        system: &system,
        backend: &ConfigdDown,
    };
    let model = "<model><mount>//OPNsense/golden</mount><items>\
        <f type=\"JsonKeyValueStoreField\"><ConfigdPopulateAct>system list shells</ConfigdPopulateAct></f>\
        </items></model>";
    let definition = ModelDefinition::parse(r"OPNsense\Golden\Golden", model, "golden").unwrap();
    let err = load_fields(&definition.items, None, &ctx).unwrap_err();
    assert_eq!(err.to_string(), "configd: connection refused");
}
