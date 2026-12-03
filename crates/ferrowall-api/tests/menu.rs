//! The menu API, against menu.php's recording of OPNsense 26.7's Core\Api\MenuController on
//! the lab config, and on one with what the Interfaces and Firewall collectors read.

use std::net::IpAddr;
use std::path::{Path, PathBuf};

use ferrowall_api::acl::Acl;
use ferrowall_api::core::menu::{search_items, tree, Viewer};
use ferrowall_api::menu::MenuSystem;
use ferrowall_api::mvc::response::php_json_encode;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::Document;
use serde_json::Value;

fn testdata(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(path)
}

fn golden(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(testdata("goldens").join(name)).unwrap()).unwrap()
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The recorded MVC tree, with the two collectors' Menu.php present (as empty files: only
/// their presence counts), and a www directory holding what the VM's held.
fn installed(dir: &Path) -> (PathBuf, PathBuf) {
    let app = dir.join("app");
    copy_tree(&testdata("app"), &app);
    for module in ["Interfaces", "Firewall"] {
        std::fs::write(
            app.join(format!("models/OPNsense/{module}/Menu/Menu.php")),
            "",
        )
        .unwrap();
    }
    let www = dir.join("www");
    std::fs::create_dir_all(&www).unwrap();
    for (page, present) in golden("menu.php.json")["www"].as_object().unwrap() {
        if present == &Value::Bool(true) {
            std::fs::write(www.join(page), "").unwrap();
        }
    }
    (app, www)
}

fn lab() -> Document {
    let lab = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ferrowall-model/testdata/xml/lab.in.xml");
    let mut doc = Document::parse(&std::fs::read_to_string(lab).unwrap()).unwrap();
    let system = doc.root.child_mut("system").unwrap();
    for (index, user) in golden("menu.cases.json")["users"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let node = system.append_element("user");
        node.append_element("name")
            .set_text(user["name"].as_str().unwrap());
        node.append_element("uid")
            .set_text(&(4100 + index).to_string());
        node.append_element("scope").set_text("user");
        node.append_element("priv")
            .set_text(user["priv"].as_str().unwrap());
    }
    doc
}

/// The lab config with menu.php's additions for the collectors.
fn with_collector_inputs() -> Document {
    let mut doc = lab();
    let interfaces = doc.root.child_mut("interfaces").unwrap();
    for (name, fields) in [
        (
            "opt9",
            vec![("descr", "Extra"), ("if", "vtnet9"), ("enable", "1")],
        ),
        (
            "opt10",
            vec![
                ("descr", "Virtual"),
                ("if", "gif0"),
                ("virtual", "1"),
                ("enable", "1"),
            ],
        ),
        ("opt11", vec![("if", "wlan0"), ("wireless", "")]),
    ] {
        let node = interfaces.append_element(name);
        for (field, value) in fields {
            node.append_element(field).set_text(value);
        }
    }
    if doc.root.child("ifgroups").is_none() {
        doc.root.append_element("ifgroups");
    }
    let group = doc
        .root
        .child_mut("ifgroups")
        .unwrap()
        .append_element("ifgroupentry");
    group.append_element("ifname").set_text("grp1");
    group.append_element("members").set_text("lan opt9");
    group.append_element("sequence").set_text("5");
    doc.root
        .child_mut("filter")
        .unwrap()
        .append_element("rule")
        .append_element("descr")
        .set_text("legacy");
    let nat = doc.root.child_mut("nat").unwrap();
    if nat.child("outbound").is_none() {
        nat.append_element("outbound");
    }
    nat.child_mut("outbound")
        .unwrap()
        .append_element("rule")
        .append_element("descr")
        .set_text("legacy");
    doc
}

fn query(map: &Value) -> String {
    map.as_object()
        .unwrap()
        .iter()
        .map(|(key, value)| {
            let value: String = value
                .as_str()
                .unwrap()
                .bytes()
                .map(|byte| {
                    if byte.is_ascii_alphanumeric() {
                        (byte as char).to_string()
                    } else {
                        format!("%{byte:02X}")
                    }
                })
                .collect();
            format!("{key}={value}")
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn assert_menu_matches_php(config: &str, action: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (app, www) = installed(dir.path());
    let doc = if config == "lab" {
        lab()
    } else {
        with_collector_inputs()
    };
    let acl = Acl::load(&app);
    let system = MenuSystem::load(&app, &www, &doc, "");
    let cases = golden("menu.cases.json");
    let recorded = golden("menu.php.json");
    let mut checked = 0;
    for (call, expected) in cases["calls"]
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded[config].as_array().unwrap())
    {
        if call["action"] != action {
            continue;
        }
        let viewer = Viewer {
            user: call["user"].as_str().unwrap(),
            remote: "127.0.0.1".parse::<IpAddr>().unwrap(),
            should_change_password: false,
            catalog: Catalog::english(),
        };
        let query = query(&call["query"]);
        let ours = match action {
            "tree" => tree(&system, &acl, &doc, viewer, &query),
            _ => search_items(&system, &acl, &doc, viewer, &query),
        };
        assert_eq!(
            php_json_encode(&ours, false),
            expected.as_str().unwrap(),
            "{config} {action} as {} ?{query}",
            viewer.user
        );
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn menu_tree_matches_php_for_the_lab() {
    assert_menu_matches_php("lab", "tree");
}

#[test]
fn menu_search_matches_php_for_the_lab() {
    assert_menu_matches_php("lab", "search");
}

#[test]
fn the_collectors_follow_the_config() {
    assert_menu_matches_php("collectors", "tree");
    assert_menu_matches_php("collectors", "search");
}

#[test]
fn an_unknown_menu_php_is_skipped_and_logged() {
    let dir = tempfile::tempdir().unwrap();
    let (app, www) = installed(dir.path());
    let plugin = app.join("models/Vendor/Plugin/Menu");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(
        plugin.join("Menu.xml"),
        "<menu><Services><Plugin url=\"/ui/plugin\"/></Services></menu>",
    )
    .unwrap();
    std::fs::write(plugin.join("Menu.php"), "").unwrap();
    let system = MenuSystem::load(&app, &www, &lab(), "");
    assert_eq!(system.skipped, vec![r"Vendor\Plugin\Menu\Menu".to_string()]);
    // Its Menu.xml items are still there, as PHP keeps them.
    let services = system
        .items("", Catalog::english())
        .into_iter()
        .find(|entry| entry.text("Id") == "Services")
        .unwrap();
    assert!(services
        .children
        .iter()
        .any(|entry| entry.text("Id") == "Plugin"));
}
