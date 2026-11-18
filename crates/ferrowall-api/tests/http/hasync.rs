//! System: High Availability: `Core/Api/HasyncController.php` over `OPNsense\Core\Hasync`, and
//! `HasyncStatusController.php`, which reads the peer through configd's `system ha exec` and
//! `system ha services_cached`. The throwaway VM has no peer: the recorded HTTP answers are
//! its own, and the peer's answers are configd's, recorded in testdata/ha.

use serde_json::{json, Value};

use crate::lab::{lab_with, replay, send, sign_in, Lab, ROOT_PASSWORD};

fn recorded(name: &str) -> String {
    std::fs::read_to_string(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("testdata/ha/{name}.json")),
    )
    .unwrap()
}

/// configd as it answered on the throwaway, with no peer set.
fn no_peer() -> Lab {
    let lab = lab_with(&[]);
    for (action, name) in [
        ("system ha exec version", "nopeer-version"),
        ("system ha services_cached", "nopeer-services_cached"),
        ("system ha exec services", "nopeer-services"),
        ("system ha exec exec_sync", "nopeer-exec_sync"),
        ("system ha exec reload_templates", "nopeer-reload_templates"),
        ("system ha exec 'restart' 'cron' ''", "nopeer-restart"),
        ("system ha exec 'restart' '' ''", "nopeer-restart_empty"),
        ("system ha exec 'start' 'cron' ''", "nopeer-start"),
        ("system ha exec 'stop' 'cron' ''", "nopeer-stop"),
        ("interface pfsync configure", "nopeer-pfsync"),
    ] {
        lab.configd.answer(action, &recorded(name));
    }
    lab
}

async fn call(lab: &Lab, method: &str, path: &str, body: &str) -> Value {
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
    serde_json::from_str(&answer.body).unwrap()
}

#[tokio::test]
async fn hasync_get_and_set_answer_like_php() {
    let lab = no_peer();
    let checked = replay(&lab, |name| name.starts_with("hasync_")).await;
    assert_eq!(checked, 12);
}

#[tokio::test]
async fn the_status_page_reads_the_remote_through_ha_exec() {
    let lab = no_peer();
    lab.configd
        .answer("system ha exec version", &recorded("peer-version"));
    lab.configd
        .answer("system ha services_cached", &recorded("peer-services"));
    let version = call(&lab, "GET", "/api/core/hasync_status/version", "").await;
    assert_eq!(version["response"]["firmware"]["_my_version"], "26.7");
    let services = call(
        &lab,
        "POST",
        "/api/core/hasync_status/services",
        r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":""}"#,
    )
    .await;
    assert_eq!(services["total"], 13);
    let first = &services["rows"][0];
    assert_eq!(first["name"], "configd");
    assert_eq!(first["uid"], "configd");
    assert_eq!(first["status"], true);
    // An unreachable peer: the script's own error, passed through.
    lab.configd
        .answer("system ha exec version", &recorded("unreachable-version"));
    assert_eq!(
        call(&lab, "GET", "/api/core/hasync_status/version", "").await,
        json!({"status": "error", "message": "fetch error. remote host down? (Connection timed out after 60038 milliseconds)"})
    );
}

#[tokio::test]
async fn restart_all_restarts_each_service_in_order() {
    let lab = no_peer();
    lab.configd
        .answer("system ha exec services", &recorded("peer-services"));
    let answer = call(&lab, "POST", "/api/core/hasync_status/restart_all", "{}").await;
    assert_eq!(answer, json!({"status": "ok", "count": 13}));
    let peer: Value = serde_json::from_str(&recorded("peer-services")).unwrap();
    let mut expected = vec![
        "system ha exec services".to_string(),
        "system ha exec exec_sync".to_string(),
        "system ha exec reload_templates".to_string(),
    ];
    for service in peer["response"].as_object().unwrap().values() {
        expected.push(format!(
            "system ha exec 'restart' '{}' '{}'",
            service["name"].as_str().unwrap(),
            service.get("id").and_then(Value::as_str).unwrap_or("")
        ));
    }
    assert_eq!(lab.configd.sent(), expected);
}

#[tokio::test]
async fn a_service_action_syncs_and_reloads_the_peer_first() {
    let lab = no_peer();
    lab.configd.answer(
        "system ha exec 'stop' 'dhcpd' '2'",
        &recorded("nopeer-stop"),
    );
    assert_eq!(
        call(&lab, "POST", "/api/core/hasync_status/stop/dhcpd/2", "{}").await,
        json!({"response": false, "status": "ok"})
    );
    assert_eq!(
        lab.configd.sent(),
        [
            "system ha exec exec_sync",
            "system ha exec reload_templates",
            "system ha exec 'stop' 'dhcpd' '2'"
        ]
    );
}
