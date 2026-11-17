//! Forms, against forms.php's recording of ControllerBase::getForm() and getFormGrid() on
//! OPNsense 26.7 for every installed form.

use std::path::PathBuf;

use ferrowall_api::forms::{form, form_grid};
use ferrowall_api::mvc::response::php_json_encode;
use ferrowall_model::gettext::Catalog;
use serde_json::Value;

fn testdata(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(path)
}

fn german() -> Catalog {
    Catalog::load(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../ferrowall-model/testdata/locale/de_DE/LC_MESSAGES/OPNsense.mo"),
    )
    .unwrap()
}

fn recorded(recording: &str) -> Vec<(String, String, Value)> {
    let text = std::fs::read_to_string(testdata(&format!("goldens/{recording}"))).unwrap();
    let recorded: serde_json::Map<String, Value> = serde_json::from_str(&text).unwrap();
    recorded
        .into_iter()
        .map(|(key, value)| {
            let (module, name) = key.rsplit_once('/').unwrap();
            (module.to_string(), name.to_string(), value)
        })
        .collect()
}

/// Every installed form and its grid, as `forms.php` recorded them in `catalog`'s language.
fn forms_match(recording: &str, catalog: &Catalog) {
    let app = testdata("app");
    let mut checked = 0;
    for (module, name, php) in recorded(recording) {
        let ours = form(&app, &module, &name, catalog)
            .unwrap_or_else(|err| panic!("{module}/{name}: {err}"));
        assert_eq!(
            php_json_encode(&ours, false),
            php["form"].as_str().unwrap(),
            "{module}/{name}"
        );
        let grid = form_grid(&app, &module, &name, Some(&name), None, catalog).unwrap();
        assert_eq!(
            php_json_encode(&grid, false),
            php["grid"].as_str().unwrap(),
            "{module}/{name} grid"
        );
        checked += 1;
    }
    assert_eq!(checked, 114);
}

#[test]
fn every_installed_form_matches_php() {
    forms_match("forms.php.json", Catalog::english());
}

#[test]
fn forms_match_php_in_german() {
    forms_match("forms.de_DE.php.json", &german());
}

#[test]
fn a_missing_form_is_an_error() {
    let err = form(
        &testdata("app"),
        "OPNsense/Core",
        "nosuchform",
        Catalog::english(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("nosuchform.xml missing"), "{err}");
}
