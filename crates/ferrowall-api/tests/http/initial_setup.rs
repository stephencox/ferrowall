//! System: Configuration: Wizard (`Core/Api/InitialSetupController.php`), against the stock
//! API's answers and config changes recorded on the throwaway VM (tools/goldens/legacy.sh,
//! `wizard_`): the same answers, from the same config.

use serde_json::Value;

use crate::lab::{send, sign_in, Lab, ROOT_PASSWORD};
use crate::legacy::{changes, config, lab, recordings};

async fn call(lab: &Lab, path: &str, body: &Value) -> (u16, Value) {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        path,
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("content-type", "application/json".to_string()),
            ("x-csrftoken", token),
        ],
        &body.to_string(),
    )
    .await;
    (
        answer.status,
        serde_json::from_str(&answer.body).unwrap_or(Value::Null),
    )
}

/// The changes with each section's `persisted_at` (the save's time) left out, and the uuid
/// of an item the save added (random on each side) as `<new>`.
fn timeless(mut changes: Value, before: &str) -> Value {
    fn walk(value: &mut Value, before: &str) {
        match value {
            Value::Object(map) => {
                if let Some(Value::Object(attrs)) = map.get_mut("attrs") {
                    attrs.shift_remove("persisted_at");
                    if let Some(Value::String(uuid)) = attrs.get_mut("uuid") {
                        if !before.contains(uuid.as_str()) {
                            *uuid = "<new>".into();
                        }
                    }
                }
                map.values_mut().for_each(|value| walk(value, before));
            }
            Value::Array(items) => items.iter_mut().for_each(|value| walk(value, before)),
            _ => {}
        }
    }
    walk(&mut changes, before);
    changes
}

fn wizard_cases(prefix: &str) -> Vec<(String, Value)> {
    recordings(prefix)
}

#[tokio::test]
async fn configure_writes_what_php_writes() {
    let mut checked = 0;
    for (name, case) in wizard_cases("wizard_") {
        if !case["api"].as_str().unwrap().ends_with("/configure") {
            continue;
        }
        let lab = lab(&case);
        let before = config(&lab);
        let (status, answer) = call(&lab, case["api"].as_str().unwrap(), &case["body"]).await;
        assert_eq!(serde_json::json!(status), case["status"], "{name}");
        assert_eq!(answer.to_string(), case["answer"].to_string(), "{name}");
        let (ours, php) = (
            timeless(changes(&before, &config(&lab)), &before),
            timeless(case["changes"].clone(), &before),
        );
        if ours != php {
            let (ours, php) = (
                serde_json::to_string_pretty(&ours).unwrap(),
                serde_json::to_string_pretty(&php).unwrap(),
            );
            let first = ours
                .lines()
                .zip(php.lines())
                .position(|(a, b)| a != b)
                .unwrap_or(0);
            let around = |text: &str| {
                text.lines()
                    .skip(first.saturating_sub(6))
                    .take(14)
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            panic!(
                "{name}: changes differ at line {first}\n--- ferrowall\n{}\n--- PHP\n{}",
                around(&ours),
                around(&php)
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 5);
}

/// The wizard's own checks after the fields', in PHP's order.
#[tokio::test]
async fn the_wizard_validates_like_php() {
    let (name, case) = wizard_cases("wizard_invalid").remove(0);
    let lab = lab(&case);
    let before = config(&lab);
    let (_, answer) = call(&lab, case["api"].as_str().unwrap(), &case["body"]).await;
    assert_eq!(answer.to_string(), case["answer"].to_string(), "{name}");
    assert_eq!(config(&lab), before, "nothing written");
    assert!(lab
        .configd
        .sent()
        .iter()
        .all(|sent| !sent.contains("service reload")));
}

/// Abort drops the first-boot trigger, and with none there leaves the config as it was.
#[tokio::test]
async fn abort_leaves_the_config_as_it_was() {
    for (name, case) in wizard_cases("wizard_abort") {
        let lab = lab(&case);
        let before = config(&lab);
        let (_, answer) = call(&lab, case["api"].as_str().unwrap(), &Value::Null).await;
        assert_eq!(answer.to_string(), case["answer"].to_string(), "{name}");
        assert_eq!(
            timeless(changes(&before, &config(&lab)), &before),
            timeless(case["changes"].clone(), &before),
            "{name}"
        );
        if case["changes"].as_object().unwrap().is_empty() {
            assert_eq!(config(&lab), before, "{name}: not even saved");
        }
    }
}

/// A password given sets root's, hashed as User::generatePasswordHash() hashes it.
#[tokio::test]
async fn a_wizard_password_becomes_roots() {
    let (_, case) = wizard_cases("wizard_wan_off").remove(0);
    let lab = lab(&case);
    let mut body = case["body"].clone();
    body["wizard"]["password"] = serde_json::json!("wizard-pass-1");
    body["wizard"]["password_confirm"] = serde_json::json!("wizard-pass-1");
    let (_, answer) = call(&lab, case["api"].as_str().unwrap(), &body).await;
    assert_eq!(answer["status"], "done", "{answer}");
    let (session, _) = sign_in(&lab.router, "root", "wizard-pass-1").await;
    assert!(!session.is_empty(), "root signs in with the new password");
    assert!(lab
        .configd
        .sent()
        .contains(&"&service reload delay".to_string()));
}

/// The wizard as the stock API answers it: filled from the config by `init()`, a refused
/// `set` with the wizard's own messages, and `configure` refused without a POST.
#[tokio::test]
async fn the_wizard_answers_like_php() {
    let lab = crate::lab::lab_with(&[]);
    let checked = crate::lab::replay(&lab, |name| name.starts_with("initial_setup_")).await;
    assert_eq!(checked, 5);
}

/// The wizard's lists (languages and time zones) and the tunables' system values and
/// defaults are asked together.
#[tokio::test]
async fn the_wizards_lists_and_the_tunables_are_asked_together() {
    let lab = crate::lab::lab_with(&[]);
    crate::lab::replay_together(&lab, "initial_setup_get", str::to_string).await;
    assert_eq!(lab.configd.most_at_once(), 4);
}
