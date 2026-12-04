//! The model controller, replaying the stock GUI's recorded answers of OPNsense's own Cron
//! settings controller (an ApiMutableModelControllerBase over OPNsense\Cron\Cron, as
//! `cron::settings` twins it) in the order they were recorded, the last ones to a user who reads German, and its save path.

use std::time::Duration;

use serde_json::json;

use crate::lab::{basic, lab_with, replay, send, sign_in, Lab, ROOT_PASSWORD};

fn lab() -> Lab {
    lab_with(&[])
}

#[tokio::test]
async fn the_cron_controller_answers_like_php_in_sequence() {
    let lab = lab();
    let checked = replay(&lab, |name| name.starts_with("cron_")).await;
    assert_eq!(checked, 22);
}

/// A cron job added through the API, as root with a session or with root's API key.
async fn add_a_job(lab: &Lab, headers: Vec<(&str, String)>) -> crate::lab::Answer {
    let mut headers = headers;
    headers.push(("content-type", "application/json".into()));
    let job = json!({ "job": { "enabled": "1", "minutes": "0", "hours": "1", "days": "*", "months": "*", "weekdays": "*",
        "who": "root", "command": "firmware poll", "parameters": "", "description": "locked" } });
    send(
        &lab.router,
        "POST",
        "/api/cron/settings/add_job",
        &headers,
        &job.to_string(),
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn set_waits_for_a_held_config_lock() {
    let lab = lab();
    let key = vec![("authorization", basic(&lab.root_key))];
    let path = lab.state.config_path.clone();
    // Another writer holds the lock and changes the file meanwhile, as the PHP GUI would.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    file.lock().unwrap();
    let other = std::fs::read_to_string(&path)
        .unwrap()
        .replace("</opnsense>", "  <written_meanwhile/>\n</opnsense>");
    std::fs::write(&path, other).unwrap();
    let router = lab.router.clone();
    let request = tokio::spawn(async move {
        let lab_router = router;
        let mut headers = key;
        headers.push(("content-type", "application/json".into()));
        let job = json!({ "job": { "enabled": "1", "minutes": "0", "hours": "1", "days": "*", "months": "*", "weekdays": "*",
            "who": "root", "command": "firmware poll", "parameters": "", "description": "locked" } });
        send(
            &lab_router,
            "POST",
            "/api/cron/settings/add_job",
            &headers,
            &job.to_string(),
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        !request.is_finished(),
        "the save went ahead while another writer held the lock"
    );
    file.unlock().unwrap();
    let answer = request.await.unwrap();
    assert_eq!(answer.status, 200, "{}", answer.body);
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(
        saved.contains("<written_meanwhile/>"),
        "the other writer's change was lost"
    );
    assert!(saved.contains("<description>locked</description>"));
}

#[tokio::test]
async fn saves_carry_the_audit_description() {
    let lab = lab();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = add_a_job(
        &lab,
        vec![
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
        ],
    )
    .await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    let saved = std::fs::read_to_string(&lab.state.config_path).unwrap();
    assert!(saved.contains("<username>root@127.0.0.1</username>\n    <description>/api/cron/settings/add_job made changes</description>"), "{saved}");
    let answer = add_a_job(&lab, vec![("authorization", basic(&lab.root_key))]).await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    let saved = std::fs::read_to_string(&lab.state.config_path).unwrap();
    let key = lab.root_key.split(':').next().unwrap();
    assert!(saved.contains(&format!("<username>root@127.0.0.1</username>\n    <user_apitoken>{key}</user_apitoken>\n    <description>")), "{saved}");
}

#[tokio::test]
async fn with_no_server_the_providers_are_an_empty_list() {
    // json_encode([]) on a box with no OpenVPN server.
    let lab = lab();
    assert_eq!(replay(&lab, |name| name.starts_with("vpn_none_")).await, 1);
}
