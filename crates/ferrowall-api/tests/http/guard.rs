//! The update guard: a page whose OPNsense files changed since the verified version reads
//! but doesn't write. The lab's guard watches the test tree (testdata/guard/root), verified
//! as it is, with Cron's API controller and the General page's script then changed and the
//! box on 26.7.11.

use std::path::{Path, PathBuf};

use ferrowall_api::guard::manifest::Manifest;
use ferrowall_api::guard::state::{record, Guard};
use serde_json::{json, Value};

use crate::lab::{lab_guarded, send, sign_in, Lab, ROOT_PASSWORD};

const MESSAGE_START: &str = "This page changed in OPNsense 26.7.11 since ferrowall ";

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn append(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap();
    std::fs::write(path, format!("{text}// changed\n")).unwrap();
}

fn guarded_lab() -> Lab {
    lab_guarded(|dir, _| {
        let tree = dir.join("guard");
        copy(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/guard/root"),
            &tree,
        );
        let verified: &'static [Manifest] =
            Box::leak(vec![record(&tree, "26.7.10p1")].into_boxed_slice());
        append(&tree.join("opnsense/mvc/app/controllers/OPNsense/Cron/Api/SettingsController.php"));
        append(&tree.join("www/system_general.php"));
        let version = tree.join("opnsense/version/core");
        std::fs::write(&version, "{\"product_version\": \"26.7.11\"}\n").unwrap();
        Guard::new(tree, version, verified)
    })
}

async fn call(lab: &Lab, method: &str, path: &str, body: &str) -> (u16, Value) {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        method,
        path,
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        body,
    )
    .await;
    (
        answer.status,
        serde_json::from_str(&answer.body).unwrap_or(Value::Null),
    )
}

fn config(lab: &Lab) -> String {
    std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap()
}

fn refused(answer: &(u16, Value)) -> bool {
    answer.0 == 500
        && answer.1["errorTitle"] == "ferrowall"
        && answer.1["errorMessage"]
            .as_str()
            .is_some_and(|message| message.starts_with(MESSAGE_START))
}

#[tokio::test]
async fn a_guarded_page_reads_but_doesnt_write() {
    let lab = guarded_lab();
    lab.configd.answer("cron restart", "OK\n");
    let before = config(&lab);
    let read = call(&lab, "GET", "/api/cron/settings/get", "").await;
    assert_eq!(read.0, 200, "{read:?}");
    assert!(read.1.get("job").is_some(), "{read:?}");
    let search = call(&lab, "POST", "/api/cron/settings/search_jobs", "{}").await;
    assert_eq!(search.0, 200, "{search:?}");
    assert!(search.1.get("rows").is_some(), "{search:?}");
    let service = call(&lab, "POST", "/api/cron/service/reconfigure", "{}").await;
    assert!(!refused(&service), "{service:?}");
    let set = call(&lab, "POST", "/api/cron/settings/set", r#"{"job":{}}"#).await;
    assert!(refused(&set), "{set:?}");
    let add = call(
        &lab,
        "POST",
        "/api/cron/settings/add_job",
        &json!({"job": {"enabled": "1", "minutes": "0", "hours": "1", "days": "*",
            "months": "*", "weekdays": "*", "who": "root", "command": "firmware changelog cron",
            "parameters": "", "description": "guarded"}})
        .to_string(),
    )
    .await;
    assert!(refused(&add), "{add:?}");
    assert_eq!(config(&lab), before);
    // The message names the verified version and this ferrowall.
    assert!(set.1["errorMessage"].as_str().unwrap().ends_with(
        "was verified against OPNsense 26.7.10p1. It is read-only in ferrowall: make the change in the OPNsense GUI."
    ));
}

#[tokio::test]
async fn an_unchanged_page_writes() {
    let lab = guarded_lab();
    let saved = call(
        &lab,
        "POST",
        "/api/core/tunables/set_item/84e7d743f1d5911964ac319a3a6dbd1d",
        r#"{"sysctl":{"tunable":"kern.coredump","value":"1","descr":""}}"#,
    )
    .await;
    assert_eq!(saved, (200, json!({"result": "saved"})));
}

#[tokio::test]
async fn a_guarded_legacy_page_refuses_its_save() {
    let lab = guarded_lab();
    let before = config(&lab);
    let sent = lab.configd.sent().len();
    let (status, answer) = crate::legacy::post(
        &lab,
        "/ferrowall/www/system_general.php",
        "root",
        ROOT_PASSWORD,
        &json!({"hostname": "guarded", "domain": "lab.internal"}),
        true,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(answer["result"], "failed", "{answer}");
    let errors = answer["input_errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{answer}");
    assert!(
        errors[0].as_str().unwrap().starts_with(MESSAGE_START),
        "{answer}"
    );
    assert_eq!(config(&lab), before);
    assert_eq!(lab.configd.sent().len(), sent);
}

#[tokio::test]
async fn the_shell_names_the_read_only_pages() {
    let lab = guarded_lab();
    let (status, facts) = call(&lab, "GET", "/ferrowall/shell", "").await;
    assert_eq!(status, 200);
    let guard = &facts["guard"];
    assert_eq!(guard["installed"], "26.7.11");
    assert_eq!(guard["verified"], json!(["26.7.10p1"]));
    let readonly: Vec<&str> = guard["readonly"]
        .as_array()
        .unwrap()
        .iter()
        .map(|url| url.as_str().unwrap())
        .collect();
    assert!(readonly.contains(&"/ui/cron"), "{readonly:?}");
    assert!(readonly.contains(&"/system_general.php"), "{readonly:?}");
    assert!(!readonly.contains(&"/ui/core/tunables"), "{readonly:?}");
    assert!(guard["message"]
        .as_str()
        .unwrap()
        .starts_with(MESSAGE_START));
}
