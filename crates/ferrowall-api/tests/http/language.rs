//! The language, as `ControllerRoot::setLang()` chooses it, and what it translates: the
//! menu against the stock GUI's answer to the user `deutsch` (German as their own language,
//! as tools/goldens/http_setup.php adds them on the throwaway VM).

use ferrowall_api::base::controller_root::language;
use ferrowall_model::Document;
use serde_json::Value;

use crate::lab::{basic, lab_with, recording, send, sign_in, Lab, LIMITED_PASSWORD};

fn lab() -> Lab {
    lab_with(&[])
}

fn document(system: &str) -> Document {
    Document::parse(&format!("<opnsense><system>{system}</system></opnsense>")).unwrap()
}

#[test]
fn the_users_language_overrides_the_systems() {
    let doc = document(
        "<language>fr_FR</language>\
         <user><name>deutsch</name><language>de_DE</language></user>\
         <user><name>plain</name><language/></user>",
    );
    assert_eq!(language(&doc, Some("deutsch")), "de_DE");
    assert_eq!(language(&doc, Some("plain")), "fr_FR");
    assert_eq!(language(&doc, Some("nobody")), "fr_FR");
    assert_eq!(language(&doc, None), "fr_FR");
    assert_eq!(language(&document(""), Some("plain")), "en_US");
}

#[test]
fn a_language_outside_its_alphabet_is_english() {
    let lab = lab();
    for bad in [
        "../../../etc/x",
        "de_DE/../x",
        "",
        "de-DE",
        "de_DE.UTF-8",
        "abcdefghijklmnopq",
    ] {
        let catalog = lab.state.catalog(bad);
        assert_eq!(catalog.gettext("System"), "System", "{bad:?}");
        assert_eq!(catalog.entries().count(), 0, "{bad:?}");
    }
    assert_eq!(
        lab.state.catalog("de_DE").gettext("A value is required."),
        "Ein Wert ist erforderlich."
    );
}

#[test]
fn a_missing_catalog_is_english() {
    let lab = lab();
    let catalog = lab.state.catalog("xx_XX");
    assert_eq!(catalog.entries().count(), 0);
    assert_eq!(catalog.gettext("Lobby"), "Lobby");
}

#[tokio::test]
async fn the_menu_tree_matches_php_in_german() {
    let lab = lab();
    let (session, _) = sign_in(&lab.router, "deutsch", LIMITED_PASSWORD).await;
    let ours = send(
        &lab.router,
        "GET",
        "/api/core/menu/tree",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    let php = recording("deutsch_menu_tree");
    assert_eq!(ours.status, 200);
    assert_eq!(ours.body, php["body"].as_str().unwrap());
    assert!(ours.body.contains("\"VisibleName\":\"Abmelden\""));
}

/// An API key call never reaches `setLang()` (`ApiControllerBase` returns before it), so a
/// fresh PHP worker answers it untranslated: English, though both the system and the key's
/// owner chose German (checked on the throwaway, 26.7.10). A worker that served a German
/// page first answers in German instead (upstream-php-bugs #73); ferrowall keeps no such
/// state.
#[tokio::test]
async fn an_api_key_call_is_never_translated() {
    let lab = lab();
    let config = lab.dir.path().join("config.xml");
    let mut doc = Document::parse(&std::fs::read_to_string(&config).unwrap()).unwrap();
    let root = doc
        .root
        .child_mut("system")
        .unwrap()
        .elements_mut()
        .find(|node| {
            node.name == "user" && node.child("name").map(|n| n.text()).as_deref() == Some("root")
        })
        .unwrap();
    root.append_element("language").set_text("de_DE");
    let system = doc.root.child_mut("system").unwrap();
    match system.child_mut("language") {
        Some(language) => language.set_text("de_DE"),
        None => system.append_element("language").set_text("de_DE"),
    }
    std::fs::write(&config, doc.to_xml()).unwrap();
    let english = send(
        &lab.router,
        "GET",
        "/api/core/menu/search?q=rule",
        &[("authorization", basic(&lab.root_key))],
        "",
    )
    .await;
    let php = recording("api_key_menu_search");
    assert_eq!(english.body, php["body"].as_str().unwrap());
    let names: Value = serde_json::from_str(&english.body).unwrap();
    assert!(names
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["VisibleName"] == "Rules"));
}
