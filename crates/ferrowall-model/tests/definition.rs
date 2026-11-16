use std::fs;
use std::path::PathBuf;

use ferrowall_model::{ModelDefinition, Mount, OptionData};

fn models_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/models")
}

fn write_model(xml: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let module = dir.path().join("OPNsense/Example");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("Example.xml"), xml).unwrap();
    let path = dir.path().to_path_buf();
    (dir, path)
}

#[test]
fn field_classes_resolve_like_get_field_object() {
    let alias = ModelDefinition::load(&models_dir(), r"OPNsense\Firewall\Alias").unwrap();
    let aliases = &alias.items[1];
    assert_eq!(aliases.name, "aliases");
    assert_eq!(aliases.class, r"OPNsense\Base\FieldTypes\ContainerField");
    let alias_item = &aliases.children()[0];
    assert_eq!(alias_item.class, r"OPNsense\Firewall\FieldTypes\AliasField");
    let enabled = alias_item
        .children()
        .into_iter()
        .find(|node| node.name == "enabled")
        .unwrap();
    assert_eq!(enabled.class, r"OPNsense\Base\FieldTypes\BooleanField");

    let (_dir, dir) = write_model(
        r"<model><mount>//x</mount><items><a type='\OPNsense\Other\FieldTypes\Special'/></items></model>",
    );
    let example = ModelDefinition::load(&dir, r"OPNsense\Example\Example").unwrap();
    assert_eq!(example.items[0].class, r"OPNsense\Other\FieldTypes\Special");
}

#[test]
fn mounts_parse_into_their_four_kinds() {
    let load = |class: &str| ModelDefinition::load(&models_dir(), class).unwrap().mount;
    assert_eq!(
        load(r"OPNsense\Cron\Cron"),
        Mount::Descendant("//OPNsense/cron".into())
    );
    assert_eq!(load(r"OPNsense\Auth\Priv"), Mount::Volatile);
    assert_eq!(
        load(r"OPNsense\Auth\User"),
        Mount::LegacyMapper("/system/user+".into())
    );
    assert_eq!(
        load(r"OPNsense\Interfaces\Vlan"),
        Mount::Rooted("/vlans".into())
    );
}

#[test]
fn option_values_keep_order_and_value_attributes() {
    let ca = ModelDefinition::load(&models_dir(), r"OPNsense\Trust\Ca").unwrap();
    let key_type = ca.items[0]
        .children()
        .into_iter()
        .find(|node| node.name == "key_type")
        .unwrap();
    let (_, options) = key_type
        .setters()
        .into_iter()
        .find(|(name, _)| name == "OptionValues")
        .unwrap();
    let OptionData::Map(entries) = options else {
        panic!("OptionValues is a list");
    };
    assert_eq!(
        entries[0],
        ("512".into(), OptionData::Text("RSA-512".into()))
    );
    assert_eq!(entries[1].0, "1024");
}

#[test]
fn leaf_setters_are_text_and_nested_setters_are_maps() {
    let cron = ModelDefinition::load(&models_dir(), r"OPNsense\Cron\Cron").unwrap();
    let origin = &cron.items[0].children()[0].children()[0];
    assert_eq!(origin.name, "origin");
    assert_eq!(
        origin.setters()[..2],
        [
            ("Required".into(), OptionData::Text("Y".into())),
            ("Default".into(), OptionData::Text("cron".into())),
        ]
    );
}

#[test]
fn description_whitespace_collapses() {
    let (_dir, dir) = write_model(
        "<model><mount>//x</mount><version>1.0.0</version><description>\n   Two\n\tlines  </description><items/></model>",
    );
    let example = ModelDefinition::load(&dir, r"OPNsense\Example\Example").unwrap();
    assert_eq!(example.description.as_deref(), Some("Two lines"));
    assert_eq!(example.version.as_deref(), Some("1.0.0"));
    assert_eq!(example.class, r"OPNsense\Example\Example");
}

#[test]
fn volatile_nodes_are_marked() {
    let (_dir, dir) = write_model(
        "<model><mount>//x</mount><items><a type='TextField' volatile='true'/><b type='TextField'/></items></model>",
    );
    let example = ModelDefinition::load(&dir, r"OPNsense\Example\Example").unwrap();
    assert!(example.items[0].volatile);
    assert!(!example.items[1].volatile);
}

#[test]
fn broken_model_files_fail_like_get_model_xml() {
    let (_dir, dir) = write_model("<form><mount>//x</mount></form>");
    let err = ModelDefinition::load(&dir, r"OPNsense\Example\Example").unwrap_err();
    assert!(
        err.to_string()
            .ends_with("Example.xml seems to be of wrong type"),
        "{err}"
    );

    let (_dir, dir) = write_model("<model><items/></model>");
    let err = ModelDefinition::load(&dir, r"OPNsense\Example\Example").unwrap_err();
    assert!(
        err.to_string()
            .ends_with("Example.xml missing mount definition"),
        "{err}"
    );

    let err = ModelDefinition::load(&dir, r"OPNsense\Example\Missing").unwrap_err();
    assert!(err.to_string().ends_with("Missing.xml missing"), "{err}");
}

#[test]
fn all_59_core_models_parse() {
    let classes = ModelDefinition::all(&models_dir());
    assert_eq!(classes.len(), 59);
    assert!(classes.contains(&r"OPNsense\Cron\Cron".to_string()));
    for class in classes {
        let definition = ModelDefinition::load(&models_dir(), &class).unwrap();
        assert!(!definition.items.is_empty(), "{class}");
    }
}
