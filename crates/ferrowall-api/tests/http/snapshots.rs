//! System: Snapshots: `Core/Api/SnapshotsController.php`, against PHP's own controller run
//! on the throwaway VM with a Backend answering as `bectl.py` does
//! (testdata/snapshots/cases.json → golden.json): once as on its UFS disk, which has no
//! boot environments, and once over a ZFS listing in the script's own format. Each sequence
//! runs on one lab, as it ran in one PHP process, notes kept between steps.

use serde_json::{json, Value};

use base64::Engine;

use crate::lab::{lab_with, send, Lab};

fn testdata(name: &str) -> Value {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/snapshots")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn lab(answers: &str) -> Lab {
    let lab = lab_with(&[]);
    for (event, answer) in testdata("cases.json")["answers"][answers]
        .as_object()
        .unwrap()
    {
        lab.configd.answer(event, answer.as_str().unwrap());
    }
    lab
}

/// The notes in the lab's `snapshots` directory, by file name, as the golden lists them.
fn notes(lab: &Lab) -> Value {
    let dir = lab.dir.path().join("snapshots");
    let mut found: Vec<(String, String)> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| {
                    (
                        entry.file_name().to_string_lossy().into_owned(),
                        std::fs::read_to_string(entry.path()).unwrap(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    if found.is_empty() {
        return json!([]);
    }
    Value::Object(
        found
            .into_iter()
            .map(|(name, text)| (name, json!(text)))
            .collect(),
    )
}

/// Each golden step of `answers` in order, on one lab.
async fn replay(answers: &str, actions: Option<&[&str]>) -> usize {
    let lab = lab(answers);
    // As an API key client: the answers come unescaped, as the controller returns them.
    let key = base64::engine::general_purpose::STANDARD.encode(&lab.root_key);
    let mut checked = 0;
    let mut before = 0;
    for entry in testdata("golden.json").as_array().unwrap() {
        let case = &entry["case"];
        if case["answers"] != answers {
            continue;
        }
        let action = case["action"].as_str().unwrap();
        let mut snake = String::new();
        for c in action.strip_suffix("Action").unwrap().chars() {
            if c.is_ascii_uppercase() {
                snake.push('_');
            }
            snake.push(c.to_ascii_lowercase());
        }
        let mut path = format!("/api/core/snapshots/{snake}");
        for arg in case
            .get("args")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            path.push('/');
            path.push_str(arg.as_str().unwrap());
        }
        let method = case["method"].as_str().unwrap();
        let body = case
            .get("post")
            .map(Value::to_string)
            .unwrap_or_else(|| "{}".into());
        let mut headers = vec![("authorization", format!("Basic {key}"))];
        if method == "POST" {
            headers.push(("content-type", "application/json".into()));
        }
        let answer = send(
            &lab.router,
            method,
            &path,
            &headers,
            if method == "POST" { &body } else { "" },
        )
        .await;
        let sent = lab.configd.sent();
        let ours = &sent[before..];
        before = sent.len();
        if actions.is_some_and(|actions| !actions.contains(&action)) {
            continue;
        }
        let expected = &entry["answer"];
        let what = format!("{method} {path}");
        if let Some(message) = expected.get("__user") {
            assert_eq!(answer.status, 500, "{what}");
            assert_eq!(
                serde_json::from_str::<Value>(&answer.body).unwrap(),
                json!({"errorMessage": message, "errorTitle": expected["__title"], "errorLevel": "error"}),
                "{what}"
            );
        } else if let Some(text) = expected.as_str() {
            assert_eq!(answer.body, text, "{what}");
        } else {
            let ours: Value = serde_json::from_str(&answer.body).unwrap();
            if expected["uuid"] == "" && expected.get("name").is_some() {
                // A new snapshot's name is date('YmdHis'): now, not when the golden ran;
                // the rest as recorded.
                let name = ours["name"].as_str().unwrap();
                assert!(
                    name.len() == 14 && name.bytes().all(|b| b.is_ascii_digit()),
                    "{what}: {name}"
                );
                let mut same = expected.clone();
                same["name"] = ours["name"].clone();
                assert_eq!(&ours, &same, "{what}");
            } else {
                assert_eq!(&ours, expected, "{what}");
            }
        }
        assert_eq!(Value::from(ours.to_vec()), entry["sent"], "{what}");
        assert_eq!(notes(&lab), entry["notes"], "{what}");
        checked += 1;
    }
    checked
}

#[tokio::test]
async fn snapshots_answer_like_php_when_unsupported() {
    assert_eq!(replay("unsupported", None).await, 4);
}

#[tokio::test]
async fn snapshots_answer_like_php_when_supported() {
    assert_eq!(replay("supported", None).await, 26);
}

#[tokio::test]
async fn a_snapshot_name_php_refuses_is_refused() {
    // The set and add steps with bad, taken or unknown names, in their sequence.
    assert_eq!(
        replay("supported", Some(&["setAction", "addAction"])).await,
        14
    );
}

#[tokio::test]
async fn activate_needs_post() {
    assert_eq!(replay("supported", Some(&["activateAction"])).await, 3);
}
