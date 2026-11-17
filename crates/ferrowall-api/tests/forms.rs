//! Forms, against forms.php's recording of ControllerBase::getForm() and getFormGrid() on
//! OPNsense 26.7 for every installed form.

use std::path::PathBuf;

use ferrowall_api::forms::{form, form_grid};
use ferrowall_api::mvc::response::php_json_encode;
use serde_json::Value;

fn testdata(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(path)
}

fn recorded() -> Vec<(String, String, Value)> {
    let text = std::fs::read_to_string(testdata("goldens/forms.php.json")).unwrap();
    let recorded: serde_json::Map<String, Value> = serde_json::from_str(&text).unwrap();
    recorded
        .into_iter()
        .map(|(key, value)| {
            let (module, name) = key.rsplit_once('/').unwrap();
            (module.to_string(), name.to_string(), value)
        })
        .collect()
}

#[test]
fn every_installed_form_matches_php() {
    let app = testdata("app");
    let mut checked = 0;
    for (module, name, php) in recorded() {
        let ours =
            form(&app, &module, &name).unwrap_or_else(|err| panic!("{module}/{name}: {err}"));
        assert_eq!(
            php_json_encode(&ours, false),
            php["form"].as_str().unwrap(),
            "{module}/{name}"
        );
        checked += 1;
    }
    assert_eq!(checked, 114);
}

#[test]
fn form_grids_match_php() {
    let app = testdata("app");
    for (module, name, php) in recorded() {
        let ours = form_grid(&app, &module, &name, Some(&name), None).unwrap();
        assert_eq!(
            php_json_encode(&ours, false),
            php["grid"].as_str().unwrap(),
            "{module}/{name}"
        );
    }
}

#[test]
fn a_missing_form_is_an_error() {
    let err = form(&testdata("app"), "OPNsense/Core", "nosuchform").unwrap_err();
    assert!(err.to_string().contains("nosuchform.xml missing"), "{err}");
}
