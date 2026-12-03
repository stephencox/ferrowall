//! Cron's own actions beyond the model controller's: `ServiceController::reconfigureAction()`,
//! and `SettingsController`'s `setJob` and `delJob` for jobs another service registered.

use serde_json::{json, Value};

use crate::lab::{lab_with, send, sign_in, Lab, ROOT_PASSWORD};

const OTHER: &str = "0e3a1c5e-9d47-4a8e-8f21-6c1b7e9a4d10";

/// The lab with a job registered by the firmware plugin (`origin` other than `cron`).
fn lab() -> Lab {
    let lab = lab_with(&[]);
    let path = lab.dir.path().join("config.xml");
    let config = std::fs::read_to_string(&path).unwrap();
    let job = format!(
        "<jobs><job uuid=\"{OTHER}\"><origin>Firmware</origin><enabled>1</enabled><minutes>0</minutes><hours>1</hours><days>*</days><months>*</months><weekdays>*</weekdays><who>root</who><command>firmware poll</command><parameters/><description>registered</description></job></jobs>"
    );
    std::fs::write(&path, config.replacen("<jobs/>", &job, 1)).unwrap();
    lab
}

async fn post(lab: &Lab, path: &str, body: &str) -> (u16, Value) {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        path,
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        body,
    )
    .await;
    (answer.status, serde_json::from_str(&answer.body).unwrap())
}

#[tokio::test]
async fn cron_reconfigure_sends_cron_restart() {
    let lab = lab();
    let (status, answer) = post(&lab, "/api/cron/service/reconfigure", "{}").await;
    assert_eq!((status, answer), (200, json!({"status": "ok"})));
    assert!(lab.configd.sent().contains(&"cron restart".to_string()));
}

#[tokio::test]
async fn cron_reconfigure_needs_post() {
    let lab = lab();
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        "/api/cron/service/reconfigure",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    assert_eq!(answer.body, r#"{"status":"failed"}"#);
    assert!(!lab.configd.sent().contains(&"cron restart".to_string()));
}

#[tokio::test]
async fn a_registered_job_whose_action_exists_cannot_be_deleted() {
    let lab = lab();
    lab.configd.answer("configd lookup 'firmware poll'", "OK\n");
    let (status, answer) = post(&lab, &format!("/api/cron/settings/del_job/{OTHER}"), "{}").await;
    assert_eq!(status, 500);
    assert_eq!(
        answer,
        json!({"errorMessage": "Cannot delete this automatically registered cron job.", "errorTitle": "", "errorLevel": "error"})
    );
    let config = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    assert!(config.contains(OTHER));
}

#[tokio::test]
async fn a_registered_job_whose_action_is_gone_may_be_deleted() {
    let lab = lab();
    lab.configd.answer("configd lookup 'firmware poll'", "\n");
    let (status, answer) = post(&lab, &format!("/api/cron/settings/del_job/{OTHER}"), "{}").await;
    assert_eq!((status, answer), (200, json!({"result": "deleted"})));
    let config = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    // The revision's description names the URI, uuid included; the job itself is gone.
    let cron = &config[config.find("<cron ").unwrap()..config.find("</cron>").unwrap()];
    assert!(!cron.contains(OTHER), "{cron}");
}

#[tokio::test]
async fn a_job_from_another_service_keeps_its_command() {
    let lab = lab();
    let body = json!({"job": {"enabled": "1", "minutes": "0", "hours": "1", "days": "*", "months": "*",
        "weekdays": "*", "who": "root", "command": "system remote backup", "parameters": "x",
        "description": "registered"}});
    let (status, answer) = post(
        &lab,
        &format!("/api/cron/settings/set_job/{OTHER}"),
        &body.to_string(),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(answer["result"], "failed");
    assert_eq!(
        answer["validations"]["job.command"],
        "This item has been created by another service, command and parameter may not be changed."
    );
    assert_eq!(
        answer["validations"]["job.parameters"],
        "This item has been created by another service, command and parameter may not be changed. (was: )"
    );
}
