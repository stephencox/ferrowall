//! Firewall: Migration assistant (`Firewall/Api/MigrationController.php`), against the stock
//! API's sequence recorded on the throwaway VM (`firewall_migration_`) from rules_lab.xml:
//! the legacy rules' and outbound NAT rules' counts and CSV exports (from configd), and
//! each flush, after which the config's `filter` and `nat` sections are PHP's own.

use ferrowall_model::legacy_config::to_array;
use serde_json::{json, Value};

use crate::lab::{lab_with, replay_with_guests, with_rules_lab, Lab};

fn rules_lab() -> Lab {
    let lab = lab_with(&[]);
    with_rules_lab(&lab);
    lab
}

/// The recorded answer of a case.
fn recorded(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/http")
        .join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The config's `filter` and `nat` sections as `Config::toArray(listtags())` gives them,
/// uuids masked as the recorder masks them.
fn sections(lab: &Lab) -> Value {
    let doc = ferrowall_model::Config::open(&lab.dir.path().join("config.xml"))
        .unwrap()
        .document;
    let at = |name: &str| doc.root.child(name).map_or(Value::Null, to_array);
    let text = json!({ "filter": at("filter"), "nat": at("nat") }).to_string();
    let masked =
        regex::Regex::new("[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}")
            .unwrap()
            .replace_all(&text, "<uuid>")
            .into_owned();
    serde_json::from_str(&masked).unwrap()
}

#[tokio::test]
async fn the_migration_controller_answers_like_php_in_sequence() {
    let lab = rules_lab();
    let mut compared = Vec::new();
    let checked = replay_with_guests(
        &lab,
        |name| name.starts_with("firewall_migration_"),
        |name| {
            let php: Value =
                serde_json::from_str(recorded(name)["body"].as_str().unwrap()).unwrap();
            assert_eq!(sections(&lab), php, "{name}");
            compared.push(name.to_string());
        },
    )
    .await;
    assert_eq!(checked, 13);
    assert_eq!(compared.len(), 2);
}

#[tokio::test]
async fn the_migration_flush_removes_only_legacy_rules() {
    let lab = rules_lab();
    let before = sections(&lab);
    let flushes = |name: &str| {
        name.starts_with("firewall_migration_configd_rules")
            || name == "firewall_migration_flush"
            || name == "firewall_migration_flush_outbound"
            || name.starts_with("firewall_migration_after_")
    };
    replay_with_guests(&lab, flushes, |_| {}).await;
    let after = sections(&lab);
    // The legacy filter rules and outbound NAT rules are gone; the scrub rules, the port
    // forwards and the outbound mode stay, as PHP left them.
    assert!(before["filter"]["rule"].is_object() || before["filter"]["rule"].is_array());
    assert!(after["filter"]["rule"].is_null());
    assert_eq!(after["filter"]["scrub"], before["filter"]["scrub"]);
    assert!(after["nat"]["outbound"]["rule"].is_null());
    assert_eq!(
        after["nat"]["outbound"]["mode"],
        before["nat"]["outbound"]["mode"]
    );
    assert_eq!(after["nat"]["rule"], before["nat"]["rule"]);
}
