//! Every core model of OPNsense 26.7 through ferrowall, against what its own PHP class did
//! with the same config (`tools/goldens/models.php`, recorded in `models.php.json`).

mod common;
mod masking;

use common::{golden, lab_with, testdata, RecordedConfigd};
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::{Context, Document, InstalledModels, Model, ModelDefinition, Mount};
use masking::{canonical, masked};
use serde_json::{json, Map, Value};

/// The section(s) the model's mount selects in `document`, formatted.
fn sections(document: &Document, mount: &Mount) -> Value {
    let path = match mount {
        Mount::Rooted(mount) | Mount::Descendant(mount) => mount.clone(),
        Mount::LegacyMapper(mount) => mount.trim_end_matches('+').to_string(),
        Mount::Volatile => return Value::Null,
    };
    let formatted = document
        .find(&path)
        .into_iter()
        .map(|section| json!(canonical_element(section)))
        .collect();
    Value::Array(formatted)
}

fn canonical_element(element: &ferrowall_model::Element) -> String {
    masking::mask(
        &Document {
            root: element.clone(),
        }
        .to_xml(),
    )
}

fn messages(model: &Model, ctx: &Context, full: bool) -> Value {
    model
        .perform_validation(ctx, full)
        .into_iter()
        .map(|message| json!([message.field, message.message]))
        .collect()
}

/// The reference of the model's first array, depth first, as `models.php` finds it.
fn first_array(field: &ferrowall_model::Field) -> Option<String> {
    field.items().find_map(|(_, child)| {
        if child.is_array() {
            Some(child.state.reference.clone())
        } else if child.is_container() {
            first_array(child)
        } else {
            None
        }
    })
}

/// The same flow as `models.php`.
fn run(class: &str) -> Value {
    let mut document = lab_with(None);
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let mut result = Map::new();
    result.insert("class".into(), json!(class));
    let definition = ModelDefinition::load(&testdata("models"), class).unwrap();
    let outcome = (|| {
        let snapshot = document.clone();
        let ctx = Context {
            document: &snapshot,
            system: &system,
            backend: &RecordedConfigd,
            models: &models,
            catalog: ferrowall_model::gettext::Catalog::english(),
        };
        let model = Model::load(&definition, &ctx)?;
        result.insert("nodes".into(), model.get_nodes(&ctx));
        result.insert("content".into(), model.get_node_content(&ctx));
        result.insert("xml".into(), json!(canonical_element(&model.to_xml(0.0))));
        result.insert("volatile".into(), json!(model.is_volatile()));
        result.insert("messages_full".into(), messages(&model, &ctx, true));
        if model.is_volatile() {
            return Ok(());
        }
        model.serialize_to_config(&mut document, &ctx, false, true)?;
        result.insert("section".into(), sections(&document, &definition.mount));
        let Some(array) = first_array(model.fields()) else {
            return Ok(());
        };
        result.insert("array".into(), json!(array));
        let saved = document.clone();
        let ctx = Context {
            document: &saved,
            ..ctx
        };
        let mut model = Model::load(&definition, &ctx)?;
        model.get_node_by_reference_mut(&array).unwrap().add(None)?;
        result.insert("added_messages".into(), messages(&model, &ctx, false));
        model.serialize_to_config(&mut document, &ctx, false, true)?;
        result.insert(
            "added_section".into(),
            sections(&document, &definition.mount),
        );
        Ok::<(), ferrowall_model::Error>(())
    })();
    if let Err(err) = outcome {
        return json!({ "class": class, "error": err.to_string() });
    }
    masked(&Value::Object(result))
}

/// What PHP recorded, with its XML formatted by our writer.
fn expected(mut recorded: Value) -> Value {
    if let Some(xml) = recorded.get("xml").and_then(Value::as_str) {
        recorded["xml"] = json!(canonical(xml));
    }
    for key in ["section", "added_section"] {
        if let Some(Value::Array(parts)) = recorded.get(key) {
            let formatted: Vec<Value> = parts
                .iter()
                .map(|part| json!(canonical(part.as_str().unwrap())))
                .collect();
            recorded[key] = Value::Array(formatted);
        }
    }
    recorded
}

fn recorded() -> Vec<Value> {
    golden("models.php.json").as_array().unwrap().clone()
}

/// Models that load, but whose own class code (a `performValidation()` that changes the
/// model, or a constructor) isn't ported yet, until their area plan ports it: what it does.
const UNPORTED_RULES: &[(&str, &str)] = &[];

/// Models whose fields aren't all ported: they fail to load with PHP's own error for the
/// first missing class, until their area plan ports it. A model that relates to one of
/// these fails the same way.
const UNPORTED: &[(&str, &str)] = &[];

#[test]
fn models_with_unported_fields_name_the_class() {
    let mut failing: Vec<(String, String)> = Vec::new();
    for record in recorded() {
        let class = record["class"].as_str().unwrap();
        if let Some(error) = run(class).get("error").and_then(Value::as_str) {
            failing.push((class.to_string(), error.to_string()));
        }
    }
    let expected: Vec<(String, String)> = UNPORTED
        .iter()
        .map(|(class, error)| (class.to_string(), error.to_string()))
        .collect();
    assert_eq!(failing, expected, "{failing:#?}");
}

#[test]
fn model_matches_php_for_every_loadable_core_model() {
    let mut checked = 0;
    let mut differences = Vec::new();
    for record in recorded() {
        let class = record["class"].as_str().unwrap().to_string();
        if UNPORTED
            .iter()
            .chain(UNPORTED_RULES)
            .any(|(unported, _)| *unported == class)
        {
            continue;
        }
        let actual = run(&class);
        let expected = expected(record);
        for key in expected.as_object().unwrap().keys() {
            let (actual, expected) = (
                serde_json::to_string_pretty(&actual[key]).unwrap(),
                serde_json::to_string_pretty(&expected[key]).unwrap(),
            );
            if actual != expected {
                differences.push(format!(
                    "{class}: {key}\n--- ferrowall\n{actual}\n--- PHP\n{expected}"
                ));
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 62 - UNPORTED.len() - UNPORTED_RULES.len());
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}

/// A model of one array `rules.rule` (with a required `name`) and one text field, mounted at
/// `mount`, loaded from `config`.
fn small_model(mount: &str, config: &str) -> (Model, Document) {
    let definition = ModelDefinition::parse(
        r"OPNsense\Golden\Golden",
        &format!(
            "<model><mount>{mount}</mount><version>1.2.3</version><description>Small</description><items>\
             <rules><rule type='ArrayField'><name type='TextField'><Required>Y</Required></name></rule></rules>\
             <note type='TextField' volatile='true'/></items></model>"
        ),
        "small",
    )
    .unwrap();
    let document = Document::parse(config).unwrap();
    let model = with_context(&document, |ctx| Model::load(&definition, ctx)).unwrap();
    (model, document)
}

fn with_context<T>(document: &Document, run: impl FnOnce(&Context) -> T) -> T {
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document,
        system: &system,
        backend: &RecordedConfigd,
        models: &models,
        catalog: ferrowall_model::gettext::Catalog::english(),
    };
    run(&ctx)
}

fn saved(model: &Model, mut document: Document) -> String {
    let saved = with_context(&document.clone(), |ctx| {
        model.serialize_to_config(&mut document, ctx, false, true)
    });
    assert!(saved.unwrap());
    masking::mask(&document.to_xml())
}

#[test]
fn array_items_without_uuid_get_one_and_keep_it() {
    let (model, document) =
        small_model("//OPNsense/small", "<opnsense><OPNsense><small><rules><rule><name>x</name></rule></rules></small></OPNsense></opnsense>");
    assert!(model.missing_uuids());
    let written = saved(&model, document);
    assert!(written.contains(r#"<rule uuid="<uuid>">"#), "{written}");
}

#[test]
fn empty_legacy_tags_are_skipped() {
    let (model, _) = small_model(
        "//OPNsense/small",
        "<opnsense><OPNsense><small><rules><rule/><rule uuid='u1'><name>x</name></rule></rules></small></OPNsense></opnsense>",
    );
    let rules = model.get_node_by_reference("rules.rule").unwrap();
    let uuids: Vec<&str> = rules.items().map(|(uuid, _)| uuid).collect();
    assert_eq!(uuids, ["u1"]);
}

#[test]
fn an_empty_array_writes_no_virtual_item() {
    let (model, document) = small_model("//OPNsense/small", "<opnsense/>");
    let written = saved(&model, document);
    assert!(written.contains("<rules/>"), "{written}");
    assert!(
        !written.contains("<rule ") && !written.contains("<rule>"),
        "{written}"
    );
}

#[test]
fn serialize_keeps_the_stored_model_version() {
    let (model, document) = small_model(
        "//OPNsense/small",
        "<opnsense><OPNsense><small version='1.0.0'/></OPNsense></opnsense>",
    );
    let written = saved(&model, document);
    assert!(
        written.contains(r#"<small version="1.0.0" persisted_at="<now>" description="Small">"#),
        "{written}"
    );

    // A section that wasn't there yet is written as version 0.0.0, for the migrations to
    // bring up to date.
    let (model, document) = small_model("//OPNsense/small", "<opnsense/>");
    assert!(saved(&model, document).contains(r#"<small version="0.0.0""#));
}

#[test]
fn volatile_fields_and_models_never_reach_the_document() {
    let (mut model, document) = small_model("//OPNsense/small", "<opnsense/>");
    model
        .set_nodes(&json!({ "note": "kept in memory" }))
        .unwrap();
    assert!(!saved(&model, document).contains("kept in memory"));

    let (model, mut document) = small_model(":memory:", "<opnsense><other/></opnsense>");
    let before = document.to_xml();
    let saved = with_context(&document.clone(), |ctx| {
        model.serialize_to_config(&mut document, ctx, false, true)
    });
    assert!(!saved.unwrap());
    assert_eq!(document.to_xml(), before);
}

#[test]
fn legacy_mapper_merge_keeps_positions() {
    // /system/user+ style: the stored users are rewritten in place, among the elements
    // around them, and a new one goes at the end of <system>.
    let definition = ModelDefinition::parse(
        r"OPNsense\Golden\Users",
        "<model><mount>/system/user+</mount><items><user type='ArrayField'><name type='TextField'/></user></items></model>",
        "users",
    )
    .unwrap();
    let mut document = Document::parse(
        "<opnsense><system><hostname>fw</hostname><user uuid='a'><name>alice</name></user>\
         <group>x</group><user uuid='b'><name>bob</name></user><domain>lab</domain></system></opnsense>",
    )
    .unwrap();
    let snapshot = document.clone();
    with_context(&snapshot, |ctx| {
        let mut model = Model::load(&definition, ctx).unwrap();
        model
            .set_nodes(&json!({ "user": { "a": { "name": "ALICE" } } }))
            .unwrap();
        model
            .get_node_by_reference_mut("user")
            .unwrap()
            .add(Some("c"))
            .unwrap();
        model
            .serialize_to_config(&mut document, ctx, false, true)
            .unwrap();
    });
    let system: Vec<String> = document
        .root
        .child("system")
        .unwrap()
        .elements()
        .map(|element| {
            format!(
                "{}:{}",
                element.name,
                element.child("name").map(|n| n.text()).unwrap_or_default()
            )
        })
        .collect();
    assert_eq!(
        system,
        [
            "hostname:",
            "user:ALICE",
            "group:",
            "user:bob",
            "domain:",
            "user:"
        ]
    );
}

#[test]
fn validation_messages_become_the_exception_text() {
    let (mut model, mut document) = small_model("//OPNsense/small", "<opnsense/>");
    model
        .get_node_by_reference_mut("rules.rule")
        .unwrap()
        .add(Some("u1"))
        .unwrap();
    let err = with_context(&document.clone(), |ctx| {
        model.serialize_to_config(&mut document, ctx, false, false)
    })
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "[OPNsense\\Golden\\Golden:rules.rule.u1.name] A value is required.{}\n"
    );
}

#[test]
fn set_nodes_rejects_a_list_for_a_value_and_a_value_for_a_list() {
    let (mut model, _) = small_model("//OPNsense/small", "<opnsense/>");
    let err = model.set_nodes(&json!({ "rules": "x" })).unwrap_err();
    assert_eq!(
        err.to_string(),
        "Invalid input type for rules: expected a list"
    );
    let err = model.set_nodes(&json!({ "note": ["x"] })).unwrap_err();
    assert_eq!(
        err.to_string(),
        "Invalid input type for note: expected a single value"
    );
}

/// serializeToConfig() sends each validation failure to syslog (ident `config`, LOG_LOCAL2,
/// error) before throwing, and logs nothing when validation is disabled.
#[test]
fn failed_validation_on_save_is_logged_like_php() {
    use std::os::unix::net::UnixDatagram;
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("log");
    let receiver = UnixDatagram::bind(&socket).unwrap();
    receiver
        .set_read_timeout(Some(std::time::Duration::from_millis(500)))
        .unwrap();
    ferrowall_model::syslog::send_this_thread_to(Some(socket));
    let (mut model, mut document) = small_model("//OPNsense/small", "<opnsense/>");
    model
        .get_node_by_reference_mut("rules.rule")
        .unwrap()
        .add(Some("u1"))
        .unwrap();
    let failed = with_context(&document.clone(), |ctx| {
        model.serialize_to_config(&mut document, ctx, false, false)
    });
    assert!(failed.is_err());
    let mut buffer = [0u8; 1024];
    let length = receiver.recv(&mut buffer).unwrap();
    let line = String::from_utf8_lossy(&buffer[..length]).into_owned();
    assert!(line.starts_with("<147>1 "), "{line}");
    assert!(line.contains(" config "), "{line}");
    assert!(
        line.ends_with(" - - [OPNsense\\Golden\\Golden:rules.rule.u1.name] A value is required.{}"),
        "{line}"
    );
    let quiet = with_context(&document.clone(), |ctx| {
        model.serialize_to_config(&mut document, ctx, false, true)
    });
    assert!(quiet.unwrap());
    assert!(
        receiver.recv(&mut buffer).is_err(),
        "nothing is logged with validation disabled"
    );
    ferrowall_model::syslog::send_this_thread_to(None);
}

/// The first item of `array` added to `class` loaded from `config`, by the field `field`.
fn added(class: &str, config: &str, array: &str, field: &str) -> String {
    let definition = ModelDefinition::load(&testdata("models"), class).unwrap();
    let document = Document::parse(config).unwrap();
    with_context(&document, |ctx| {
        let mut model = Model::load(&definition, ctx).unwrap();
        let item = model
            .get_node_by_reference_mut(array)
            .unwrap()
            .add(None)
            .unwrap();
        item.child(field).unwrap().value().to_string()
    })
}

#[test]
fn a_new_uid_and_gid_are_the_next_free_from_2000() {
    let users = "<opnsense><system>\
        <user uuid='a3f0b2c1-0000-4000-8000-000000000001'><uid>0</uid><name>root</name></user>\
        <user uuid='a3f0b2c1-0000-4000-8000-000000000002'><uid>2000</uid><name>a</name></user>\
        <user uuid='a3f0b2c1-0000-4000-8000-000000000003'><uid>2002</uid><name>b</name></user>\
        </system></opnsense>";
    assert_eq!(added(r"OPNsense\Auth\User", users, "user", "uid"), "2001");
    let groups = "<opnsense><system>\
        <group uuid='b3f0b2c1-0000-4000-8000-000000000001'><gid>1999</gid><name>admins</name></group>\
        <group uuid='b3f0b2c1-0000-4000-8000-000000000002'><gid>2000</gid><name>x</name></group>\
        </system></opnsense>";
    assert_eq!(
        added(r"OPNsense\Auth\Group", groups, "group", "gid"),
        "2001"
    );
}

/// A legacy gateway group stores each gateway as `name|tier`: tier 1 loads into `item`, the
/// others into `item2`..`item5`, as GatewayGroupItemField's `setValue()` sets its siblings.
#[test]
fn a_legacy_gateway_group_loads_its_tiers() {
    let mut document = lab_with(None);
    let group = Document::parse(
        "<gateway_group><name>Pair</name><item>WAN_GW|1</item><item>BACKUP_GW|2</item>\
         <item>THIRD_GW|2</item><item>FOURTH_GW|4</item><trigger>down</trigger></gateway_group>",
    )
    .unwrap()
    .root;
    let gateways = document.root.child_mut("gateways");
    match gateways {
        Some(gateways) => gateways
            .children
            .push(ferrowall_model::Node::Element(group)),
        None => {
            let mut gateways = ferrowall_model::Element::new("gateways");
            gateways
                .children
                .push(ferrowall_model::Node::Element(group));
            document
                .root
                .children
                .push(ferrowall_model::Node::Element(gateways));
        }
    }
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let definition =
        ModelDefinition::load(&testdata("models"), r"OPNsense\Routing\GatewayGroups").unwrap();
    let ctx = Context {
        document: &document,
        system: &system,
        backend: &RecordedConfigd,
        models: &models,
        catalog: ferrowall_model::gettext::Catalog::english(),
    };
    let model = Model::load(&definition, &ctx).unwrap();
    let content = model.get_node_content(&ctx);
    let item = content["gateway_group"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap();
    assert_eq!(item["item"], "WAN_GW");
    assert_eq!(item["item2"], "BACKUP_GW,THIRD_GW");
    assert_eq!(item["item3"], "");
    assert_eq!(item["item4"], "FOURTH_GW");
}

/// A model over the lab with `section` (a root section's XML) swapped in.
fn lab_model(section: &str, class: &str, change: Option<&Value>) -> (Model, Document) {
    let document = lab_with(Some(&json!([section])));
    let model = with_ctx(&document, |ctx| {
        let definition = ModelDefinition::load(&testdata("models"), class).unwrap();
        let mut model = Model::load(&definition, ctx).unwrap();
        if let Some(change) = change {
            model.set_nodes(change).unwrap();
        }
        model
    });
    (model, document)
}

/// `Tap::__construct()`: each item's device named `tap0<deviceId>` (volatile, never stored).
#[test]
fn each_tap_is_named_after_its_device_id() {
    let section = r#"<OPNsense><Interfaces><taps version="1.0.0">
<tap uuid="b6e1c0de-0000-4000-8000-000000000001"><deviceId>1</deviceId><description>one</description></tap>
<tap uuid="b6e1c0de-0000-4000-8000-000000000002"><deviceId>12</deviceId><description>twelve</description></tap>
</taps></Interfaces></OPNsense>"#;
    let (model, document) = lab_model(section, r"OPNsense\Interfaces\Tap", None);
    let content = with_ctx(&document, |ctx| model.get_node_content(ctx));
    let names: Vec<&str> = content["tap"]
        .as_object()
        .unwrap()
        .values()
        .map(|item| item["deviceName"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["tap01", "tap012"]);
}

const FIRST_CLONE: &str = "5a1e0000-0000-4000-8000-000000000001";
const SECOND_CLONE: &str = "5a1e0000-0000-4000-8000-000000000002";

fn wlan_clone(uuid: &str, radio: &str, common: &str) -> String {
    format!(
        "<clone uuid=\"{uuid}\"><if>{radio}</if><mode>bss</mode><cloneif>{radio}_wlan1</cloneif><use_common>{common}</use_common></clone>"
    )
}

/// `Wlan::performValidation()`'s messages over the given clones, after `change`.
fn wlan_messages(clones: &str, change: Option<Value>, full: bool) -> Vec<(String, String)> {
    let section = format!(r#"<wireless version="1.0.0">{clones}</wireless>"#);
    let (model, document) = lab_model(&section, r"OPNsense\Interfaces\Wlan", change.as_ref());
    with_ctx(&document, |ctx| model.perform_validation(ctx, full))
        .into_iter()
        .map(|message| (message.field, message.message))
        .collect()
}

/// Exactly one clone of each radio carries the common settings.
#[test]
fn a_radio_needs_exactly_one_clone_with_the_common_settings() {
    let common = "Exactly one device should be marked as used for common settings.";
    let field = |uuid: &str| (format!("clone.{uuid}.use_common"), common.to_string());
    let two = wlan_clone(FIRST_CLONE, "wtap0", "1") + &wlan_clone(SECOND_CLONE, "wtap0", "1");
    let found = wlan_messages(&two, None, true);
    assert!(found.contains(&field(FIRST_CLONE)), "{found:?}");
    assert!(found.contains(&field(SECOND_CLONE)), "{found:?}");
    let none = wlan_clone(FIRST_CLONE, "wtap0", "0");
    assert!(wlan_messages(&none, None, true).contains(&field(FIRST_CLONE)));
    let one = wlan_clone(FIRST_CLONE, "wtap0", "1") + &wlan_clone(SECOND_CLONE, "wtap0", "0");
    assert!(!wlan_messages(&one, None, true)
        .iter()
        .any(|(_, text)| text == common));
}

/// A stored clone keeps its radio.
#[test]
fn a_clone_keeps_its_radio() {
    let stored = wlan_clone(FIRST_CLONE, "wtap0", "1");
    let moved = wlan_messages(
        &stored,
        Some(json!({"clone": {FIRST_CLONE: {"if": "wtap1"}}})),
        false,
    );
    let refused = (
        format!("clone.{FIRST_CLONE}.if"),
        "Changing interface binding is not allowed".to_string(),
    );
    assert!(moved.contains(&refused), "{moved:?}");
}

/// Runs `body` with a context over `document`.
fn with_ctx<T>(document: &Document, body: impl FnOnce(&Context) -> T) -> T {
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document,
        system: &system,
        backend: &RecordedConfigd,
        models: &models,
        catalog: ferrowall_model::gettext::Catalog::english(),
    };
    body(&ctx)
}

/// `Core/InitialSetup.php`'s field at `path` once loaded over `config`.
fn initial_setup_value(config: &str, path: &str) -> String {
    let doc = Document::parse(config).unwrap();
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: &doc,
        system: &system,
        backend: &RecordedConfigd,
        models: &models,
        catalog: ferrowall_model::gettext::Catalog::english(),
    };
    let definition =
        ModelDefinition::load(&testdata("models"), r"OPNsense\Core\InitialSetup").unwrap();
    let model = Model::load(&definition, &ctx).unwrap();
    model
        .get_node_by_reference(path)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

/// System: Configuration: Wizard's model: 26.7.11's init() reads system.dnsallowoverride (a
/// missing one is '0'), where before the field kept its default.
#[test]
fn the_wizards_dns_override_is_the_configs_as_a_flag() {
    let with = "<opnsense><system><hostname>h</hostname><dnsallowoverride>1</dnsallowoverride></system></opnsense>";
    let without = "<opnsense><system><hostname>h</hostname></system></opnsense>";
    assert_eq!(initial_setup_value(with, "dnsallowoverride"), "1");
    assert_eq!(initial_setup_value(without, "dnsallowoverride"), "0");
}
