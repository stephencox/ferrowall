//! The model controller, replaying the stock GUI's recorded answers of OPNsense's own Cron
//! settings controller (an ApiMutableModelControllerBase over OPNsense\Cron\Cron) in the
//! order they were recorded, the last ones to a user who reads German, and its save path.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use ferrowall_api::base::api_mutable_model_controller_base::ModelController;
use ferrowall_api::mvc::router::{Call, Reply};
use regex::Regex;
use serde_json::{json, Value};

use crate::lab::{basic, lab_with, recording, send, sign_in, Lab, LIMITED_PASSWORD, ROOT_PASSWORD};

const CRON: ModelController = ModelController {
    class: r"OPNsense\Cron\Cron",
    name: "job",
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}

// The actions of controllers/OPNsense/Cron/Api/SettingsController.php that are the base's.
fn get(call: Call) -> Action {
    Box::pin(CRON.get(call))
}
fn set(call: Call) -> Action {
    Box::pin(CRON.set(call))
}
fn get_job(call: Call) -> Action {
    let uuid = param(&call, 0);
    Box::pin(CRON.get_base(call, "job", "jobs.job", uuid))
}
fn add_job(call: Call) -> Action {
    Box::pin(CRON.add_base(call, "job", "jobs.job"))
}
fn toggle_job(call: Call) -> Action {
    let (uuids, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
    Box::pin(CRON.toggle_base(call, "jobs.job", uuids, enabled))
}
fn search_jobs(call: Call) -> Action {
    Box::pin(CRON.search_base(call, "jobs.job", None, Some("description")))
}
/// delJobAction() for a job of origin `cron`, which is all the recording deletes.
fn del_job(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    Box::pin(CRON.del_base(call, "jobs.job", uuid))
}

fn lab() -> Lab {
    lab_with(&[
        ("cron", "settings", "get", get),
        ("cron", "settings", "set", set),
        ("cron", "settings", "get_job", get_job),
        ("cron", "settings", "add_job", add_job),
        ("cron", "settings", "toggle_job", toggle_job),
        ("cron", "settings", "search_jobs", search_jobs),
        ("cron", "settings", "del_job", del_job),
    ])
}

fn mask(text: &str) -> String {
    Regex::new("[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}")
        .unwrap()
        .replace_all(text, "<uuid>")
        .into_owned()
}

#[tokio::test]
async fn the_cron_controller_answers_like_php_in_sequence() {
    let lab = lab();
    let (root, root_token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let (readonly, readonly_token) = sign_in(&lab.router, "readonly", LIMITED_PASSWORD).await;
    let (deutsch, deutsch_token) = sign_in(&lab.router, "deutsch", LIMITED_PASSWORD).await;
    let cases: Vec<Value> = serde_json::from_str(
        &std::fs::read_to_string(crate::lab::testdata("http/cases.json")).unwrap(),
    )
    .unwrap();
    let mut made: Vec<String> = Vec::new();
    let mut checked = 0;
    for case in cases.iter().filter(|case| {
        let name = case["name"].as_str().unwrap();
        name.starts_with("cron_") || name.starts_with("deutsch_cron_")
    }) {
        let name = case["name"].as_str().unwrap();
        let php = recording(name);
        let (session, token) = match case["client"].as_str() {
            Some("readonly") => (&readonly, &readonly_token),
            Some("deutsch") => (&deutsch, &deutsch_token),
            _ => (&root, &root_token),
        };
        let mut headers = vec![
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token.clone()),
        ];
        let method = case["method"].as_str().unwrap();
        let body = case["body"].as_str().unwrap_or("{}");
        let sends_body = case.get("body").is_some() || method == "POST";
        if sends_body {
            headers.push(("content-type", "application/json".into()));
        }
        let mut path = case["path"].as_str().unwrap().to_string();
        for (index, uuid) in made.iter().enumerate() {
            path = path.replace(&format!("{{uuid{index}}}"), uuid);
        }
        let ours = send(
            &lab.router,
            method,
            &path,
            &headers,
            if sends_body { body } else { "" },
        )
        .await;
        if let Ok(Value::Object(answer)) = serde_json::from_str::<Value>(&ours.body) {
            if let Some(Value::String(uuid)) = answer.get("uuid") {
                made.push(uuid.clone());
            }
        }
        assert_eq!(json!(ours.status), php["status"], "{name}: status");
        assert_eq!(
            ours.content_type.as_deref(),
            php["content_type"].as_str(),
            "{name}: content type"
        );
        assert_eq!(
            mask(&ours.body),
            php["body"].as_str().unwrap(),
            "{name}: body"
        );
        checked += 1;
    }
    assert_eq!(checked, 21);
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
