//! System: Diagnostics: Services: `Core/Api/ServiceController.php`, against the PHP golden
//! (see diagnostics.rs).

use crate::diagnostics::check;

#[tokio::test]
async fn service_search_lists_services_as_php() {
    assert_eq!(check(&["searchAction"]).await, 2);
}

#[tokio::test]
async fn service_actions_send_phps_configd_commands() {
    assert_eq!(
        check(&["startAction", "stopAction", "restartAction"]).await,
        4
    );
}

/// strpos($status, 'is running'): a stopped service's "is not running" isn't.
#[tokio::test]
async fn a_stopped_service_is_not_running() {
    use crate::lab::{lab_with, send, sign_in, ROOT_PASSWORD};
    let lab = lab_with(&[]);
    lab.configd.answer(
        "service list",
        r#"[{"name":"ntpd","description":"Ntpd","status":"ntpd is not running."},
            {"name":"cron","description":"Cron","status":"cron is running as pid 7.","id":"1","nocheck":true}]"#,
    );
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        "/api/core/service/search",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        r#"{"current":1,"rowCount":-1,"sort":{}}"#,
    )
    .await;
    let found: serde_json::Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(
        found["rows"],
        serde_json::json!([
            {"id": "ntpd", "locked": 0, "running": 0, "description": "Ntpd", "name": "ntpd"},
            {"id": "cron/1", "locked": 1, "running": 1, "description": "Cron", "name": "cron"}
        ])
    );
}
