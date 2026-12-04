//! Interfaces: Assignments (`Interfaces/Api/AssignmentController.php`), against the stock
//! API's sequence recorded on the throwaway VM (`interfaces_assignment_`): vtnet1 and vtnet2
//! assigned, the second deleted and the first relinked to vtnet2, applied; LAN (a bridge
//! member) and a locked interface refused; an interface whose device is gone listed and kept.
//! And the apply's config change for an interface with rules (legacy.sh
//! `assignment_delete_with_rules`).

use serde_json::{json, Value};

use crate::interfaces::assign;
use crate::lab::{lab_with, replay_with_guests, send, sign_in, Lab, ROOT_PASSWORD};
use crate::legacy::{changes, config, recordings};

/// The lab, configd answering the apply and the filter reload as on the VM.
fn assignment_lab() -> Lab {
    let lab = lab_with(&[]);
    lab.configd.answer("interface apply", "OK");
    lab.configd.answer("filter reload skip_alias", "OK");
    lab
}

fn guest(lab: &Lab, name: &str) {
    assert_eq!(name, "interfaces_assignment_missing_setup");
    assign(lab, "opt9", "vtnet9", "GONE");
}

/// The cases of the sequence up to `last`, in order.
fn until(last: &'static str) -> impl Fn(&str) -> bool {
    let cases: Vec<String> = serde_json::from_str::<Vec<Value>>(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/http/cases.json"),
        )
        .unwrap(),
    )
    .unwrap()
    .into_iter()
    .filter_map(|case| case["name"].as_str().map(String::from))
    .filter(|name| name.starts_with("interfaces_assignment_"))
    .collect();
    let end = cases.iter().position(|name| name == last).unwrap();
    let wanted: Vec<String> = cases[..=end].to_vec();
    move |name| wanted.iter().any(|found| found == name)
}

/// Each assigned interface's device, by key.
fn devices(lab: &Lab) -> Vec<(String, String)> {
    let doc = ferrowall_model::Config::open(&lab.dir.path().join("config.xml"))
        .unwrap()
        .document;
    doc.root
        .child("interfaces")
        .unwrap()
        .elements()
        .map(|node| {
            let device = node.child("if").map(|e| e.text()).unwrap_or_default();
            (node.name.clone(), device)
        })
        .collect()
}

fn todo(lab: &Lab) -> Value {
    std::fs::read_to_string(lab.dir.path().join("tmp/interfaces.todo"))
        .map_or(Value::Null, |text| serde_json::from_str(&text).unwrap())
}

#[tokio::test]
async fn the_assignment_controller_answers_like_php_in_sequence() {
    let lab = assignment_lab();
    let checked = replay_with_guests(
        &lab,
        |name| name.starts_with("interfaces_assignment_"),
        |name| guest(&lab, name),
    )
    .await;
    assert_eq!(checked, 26);
}

/// New interfaces are the first free `optN`, from 1, and the add answers it as the uuid.
#[tokio::test]
async fn a_new_interface_takes_the_next_free_opt_number() {
    let lab = assignment_lab();
    assign(&lab, "opt2", "vtnet9", "TAKEN");
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let mut answers = Vec::new();
    for (descr, device) in [("LABOPT", "vtnet1"), ("LABTWO", "vtnet2")] {
        let answer = send(
            &lab.router,
            "POST",
            "/api/interfaces/assignment/add_item",
            &[
                ("cookie", format!("ferrowall_session={session}")),
                ("x-csrftoken", token.clone()),
                ("content-type", "application/json".into()),
            ],
            &json!({"interface": {"descr": descr, "lock": "0", "if": device}}).to_string(),
        )
        .await;
        answers.push(answer.body);
    }
    assert_eq!(
        answers,
        [
            r#"{"result":"saved","uuid":"opt1"}"#,
            r#"{"result":"saved","uuid":"opt3"}"#
        ]
    );
    let keys: Vec<String> = devices(&lab).into_iter().map(|(key, _)| key).collect();
    assert_eq!(keys, ["lan", "lo0", "opt2", "opt1", "opt3"]);
}

/// Review Focus 2: a relink and a delete wait for the apply in `/var/lib/php/tmp/interfaces.todo`
/// (26.7.10: a changed interface with its settings as `pending`); config.xml keeps the
/// device and the deleted interface as they were, the description saved at once.
#[tokio::test]
async fn a_relink_waits_for_apply() {
    let lab = assignment_lab();
    replay_with_guests(&lab, until("interfaces_assignment_search_relinked"), |_| {}).await;
    assert!(devices(&lab).contains(&("opt1".into(), "vtnet1".into())));
    assert!(devices(&lab).contains(&("opt2".into(), "vtnet2".into())));
    assert!(config(&lab).contains("<descr>LABOPT_relinked</descr>"));
    let pending = todo(&lab);
    assert_eq!(pending["opt2"]["pending_action"], "delete");
    assert_eq!(pending["opt1"]["pending_action"], "relink");
    assert_eq!(
        pending["opt1"]["pending"],
        json!({"descr": "LABOPT_relinked", "if": "vtnet2", "enable": "1", "spoofmac": ""})
    );
    // The apply carries both out, and the todo goes.
    replay_with_guests(
        &lab,
        |name| name == "interfaces_assignment_reconfigure",
        |_| {},
    )
    .await;
    let after = devices(&lab);
    assert!(after.contains(&("opt1".into(), "vtnet2".into())));
    assert!(!after.iter().any(|(key, _)| key == "opt2"));
    assert_eq!(todo(&lab), Value::Null);
}

/// The apply reloads the filter detached (`configdRun(…, true)`), answering at once rather
/// than waiting for the whole ruleset (found by the final review).
#[tokio::test]
async fn the_apply_reloads_the_filter_detached() {
    let lab = assignment_lab();
    replay_with_guests(&lab, until("interfaces_assignment_search_relinked"), |_| {}).await;
    replay_with_guests(
        &lab,
        |name| name == "interfaces_assignment_reconfigure",
        |_| {},
    )
    .await;
    let sent = lab.configd.sent();
    assert!(
        sent.contains(&"&filter reload skip_alias".to_string()),
        "{sent:?}"
    );
    assert!(
        !sent.contains(&"filter reload skip_alias".to_string()),
        "{sent:?}"
    );
}

/// Review Focus 2: when `interface apply` doesn't answer OK, nothing changes.
#[tokio::test]
async fn a_failed_apply_changes_nothing() {
    let lab = assignment_lab();
    replay_with_guests(&lab, until("interfaces_assignment_search_relinked"), |_| {}).await;
    let (before, pending) = (config(&lab), todo(&lab));
    lab.configd.answer("interface apply", "Execute error");
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        "/api/interfaces/assignment/reconfigure",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        "{}",
    )
    .await;
    assert_eq!(answer.body, r#"{"status":"failed"}"#);
    assert_eq!((config(&lab), todo(&lab)), (before, pending));
}

/// Review Focus 1: LAN (a bridge member) and a locked interface stay.
#[tokio::test]
async fn an_interface_in_use_or_locked_is_not_deleted() {
    let lab = assignment_lab();
    replay_with_guests(&lab, until("interfaces_assignment_del_locked"), |_| {}).await;
    let keys: Vec<String> = devices(&lab).into_iter().map(|(key, _)| key).collect();
    assert!(keys.contains(&"lan".to_string()) && keys.contains(&"opt1".to_string()));
    assert_eq!(todo(&lab), Value::Null);
}

/// Review Focus 5: an interface whose device is gone is listed, and saving another leaves it.
#[tokio::test]
async fn an_assigned_device_missing_from_the_system_still_lists() {
    let lab = assignment_lab();
    replay_with_guests(
        &lab,
        |name| name.starts_with("interfaces_assignment_"),
        |name| guest(&lab, name),
    )
    .await;
    assert!(devices(&lab).contains(&("opt9".into(), "vtnet9".into())));
}

/// The apply of a deleted interface removes the rules on it alone and takes it off the
/// others, as the stock reconfigure did on the VM.
#[tokio::test]
async fn deleting_an_interface_removes_its_rules_as_php_does() {
    let (name, case) = recordings("assignment_delete_with_rules")
        .into_iter()
        .next()
        .unwrap();
    let lab = crate::legacy::lab(&case);
    lab.configd.answer("interface apply", "OK");
    lab.configd.answer("filter reload skip_alias", "OK");
    let before = config(&lab);
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    for call in case["before"].as_array().unwrap() {
        let api = call["api"].as_str().unwrap();
        send(
            &lab.router,
            "POST",
            api,
            &headers,
            &call["body"].to_string(),
        )
        .await;
    }
    let answer = send(
        &lab.router,
        "POST",
        case["api"].as_str().unwrap(),
        &headers,
        &case["body"].to_string(),
    )
    .await;
    assert_eq!(
        serde_json::from_str::<Value>(&answer.body).unwrap(),
        case["answer"],
        "{name}"
    );
    let ours = timeless(changes(&before, &config(&lab)));
    assert_eq!(ours, timeless(case["changes"].clone()), "{name}");
}

/// The changes without each section's `persisted_at`.
fn timeless(mut changes: Value) -> Value {
    fn walk(value: &mut Value) {
        match value {
            Value::Object(map) => {
                if let Some(Value::Object(attrs)) = map.get_mut("attrs") {
                    attrs.shift_remove("persisted_at");
                }
                map.values_mut().for_each(walk);
            }
            Value::Array(items) => items.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut changes);
    changes
}
