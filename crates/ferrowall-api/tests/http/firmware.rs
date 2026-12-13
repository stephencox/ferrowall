//! System: Firmware: `Core/Api/FirmwareController.php`. The reads and actions against PHP's
//! own controller run on the throwaway VM with a Backend answering from the guest's own
//! answers after a check for updates, or a case's own (testdata/firmware/cases.json →
//! golden.json); the settings' get and set against the stock GUI's answers (testdata/http).

use base64::Engine;
use serde_json::{json, Value};

use crate::lab::{lab_with, send, Lab};

fn testdata(name: &str) -> Value {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/firmware")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A lab answering as the guest answered, then as the case answers, and anything else PHP
/// sent empty, as the stub Backend answered it; a detached action's answer is configd's
/// answer to `&<action>`.
fn lab(entry: &Value) -> Lab {
    let case = &entry["case"];
    let lab = lab_with(&[]);
    for event in entry["sent"].as_array().unwrap() {
        lab.configd.answer(event.as_str().unwrap(), "");
    }
    if let Some(plugins) = case.get("plugins").and_then(Value::as_str) {
        // The plugins the config lists, as the case set them.
        let path = &lab.state.config_path;
        let text = std::fs::read_to_string(path).unwrap();
        let text = text.replacen("<plugins/>", &format!("<plugins>{plugins}</plugins>"), 1);
        std::fs::write(path, text).unwrap();
    }
    let cases = testdata("cases.json");
    let answers = cases["answers"].as_object().unwrap().iter();
    let own = case
        .get("answers")
        .and_then(Value::as_object)
        .into_iter()
        .flatten();
    for (event, answer) in answers.chain(own) {
        let answer = answer.as_str().unwrap();
        lab.configd.answer(event, answer);
        lab.configd.answer(&format!("&{event}"), answer);
    }
    lab
}

fn snake(action: &str) -> String {
    let mut snake = String::new();
    for c in action.strip_suffix("Action").unwrap().chars() {
        if c.is_ascii_uppercase() {
            snake.push('_');
        }
        snake.push(c.to_ascii_lowercase());
    }
    snake
}

/// Each golden case whose name `pick` accepts, each on its own lab: its answer and what
/// configd was sent.
async fn replay(pick: impl Fn(&str) -> bool) -> usize {
    let mut checked = 0;
    for entry in testdata("golden.json").as_array().unwrap() {
        let case = &entry["case"];
        if !pick(case["name"].as_str().unwrap()) {
            continue;
        }
        let lab = lab(entry);
        // As an API key client: the answers come unescaped, as the controller returns them.
        let key = base64::engine::general_purpose::STANDARD.encode(&lab.root_key);
        let mut path = format!(
            "/api/core/firmware/{}",
            snake(case["action"].as_str().unwrap())
        );
        for arg in case
            .get("args")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            path.push('/');
            // Raw, as PHP routes on REQUEST_URI: the arguments use only characters a path allows.
            path.push_str(arg.as_str().unwrap());
        }
        let method = case["method"].as_str().unwrap();
        let mut headers = vec![("authorization", format!("Basic {key}"))];
        if method == "POST" {
            headers.push(("content-type", "application/json".into()));
        }
        let before = lab.configd.sent().len();
        let answer = send(
            &lab.router,
            method,
            &path,
            &headers,
            if method == "POST" { "{}" } else { "" },
        )
        .await;
        let what = format!("{} {method} {path}", case["name"]);
        assert_eq!(answer.status, 200, "{what}: {}", answer.body);
        let ours: Value = serde_json::from_str(&answer.body).unwrap();
        assert_eq!(ours, entry["answer"], "{what}");
        let mut sent = lab.configd.sent()[before..].to_vec();
        let mut expected: Vec<String> = serde_json::from_value(entry["sent"].clone()).unwrap();
        if case["action"] == "infoAction" {
            // Its five reads are asked together, so in any order.
            sent.sort();
            expected.sort();
        }
        assert_eq!(sent, expected, "{what}");
        checked += 1;
    }
    checked
}

const READS: [&str; 11] = [
    "status_",
    "info_",
    "changelog",
    "log_",
    "license",
    "details",
    "running",
    "upgradestatus_",
    "options",
    "sync",
    "resync",
];

#[tokio::test]
async fn firmware_reads_answer_like_php() {
    let reads =
        |name: &str| READS.iter().any(|prefix| name.starts_with(prefix)) && !name.ends_with("_get");
    assert_eq!(replay(reads).await, 38);
}

/// `info`'s five reads are asked together.
#[tokio::test]
async fn the_information_asks_its_five_reads_together() {
    let golden = testdata("golden.json");
    let entry = golden
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["case"]["name"] == "info_recorded")
        .unwrap();
    let lab = lab(entry);
    let key = base64::engine::general_purpose::STANDARD.encode(&lab.root_key);
    let answer = crate::lab::together(
        &lab,
        send(
            &lab.router,
            "GET",
            "/api/core/firmware/info",
            &[("authorization", format!("Basic {key}"))],
            "",
        ),
    )
    .await;
    assert_eq!(
        serde_json::from_str::<Value>(&answer.body).unwrap(),
        entry["answer"]
    );
}

#[tokio::test]
async fn each_action_sends_phps_configd_command() {
    let actions = [
        "check",
        "reboot",
        "poweroff",
        "update",
        "upgrade",
        "cleanup",
        "connection",
        "health",
        "audit",
        "reinstall",
        "install",
        "remove",
        "lock",
        "unlock",
        "lock_empty",
    ];
    assert_eq!(replay(|name| actions.contains(&name)).await, 15);
}

#[tokio::test]
async fn actions_need_post() {
    assert_eq!(replay(|name| name.ends_with("_get")).await, 18);
}

fn recorded(name: &str) -> Value {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/http")
        .join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The recorded case `name` sent to the lab as root, its body compared as JSON.
async fn same_as_recorded(lab: &Lab, name: &str) {
    let cases: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/http/cases.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let case = cases
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == name)
        .unwrap();
    let key = base64::engine::general_purpose::STANDARD.encode(&lab.root_key);
    let method = case["method"].as_str().unwrap();
    let mut headers = vec![("authorization", format!("Basic {key}"))];
    if method == "POST" {
        headers.push(("content-type", "application/json".into()));
    }
    let answer = send(
        &lab.router,
        method,
        case["path"].as_str().unwrap(),
        &headers,
        case.get("body").and_then(Value::as_str).unwrap_or(""),
    )
    .await;
    let expected = recorded(name);
    assert_eq!(answer.status, expected["status"], "{name}");
    assert_eq!(
        serde_json::from_str::<Value>(&answer.body).unwrap(),
        serde_json::from_str::<Value>(expected["body"].as_str().unwrap()).unwrap(),
        "{name}"
    );
}

#[tokio::test]
async fn settings_save_validates_like_php() {
    let lab = lab_with(&[]);
    for name in [
        "firmware_get",
        "firmware_set_get",
        "firmware_set",
        "firmware_get_after",
        "firmware_set_bad_bool",
    ] {
        same_as_recorded(&lab, name).await;
    }
    // Refused saves write nothing and reload nothing.
    assert!(!lab
        .configd
        .sent()
        .iter()
        .any(|sent| sent.starts_with("firmware")));
    same_as_recorded(&lab, "firmware_set_reset").await;
    let sent = lab.configd.sent();
    let ours: Vec<&String> = sent
        .iter()
        .filter(|sent| sent.starts_with("firmware"))
        .collect();
    assert_eq!(ours, ["firmware flush", "firmware reload"]);
}

/// The settings as posted, `plugins` dropped: a mirror with a space is refused by its
/// StrictTextField (26.7.10 no longer strips it), one without is saved.
#[tokio::test]
async fn settings_save_refuses_spaces_and_drops_plugins() {
    let lab = lab_with(&[]);
    let key = base64::engine::general_purpose::STANDARD.encode(&lab.root_key);
    let save = |mirror: &str| {
        json!({"firmware": {
            "mirror": mirror,
            "flavour": "libressl",
            "plugins": "os-acme-client",
            "type": "",
            "subscription": "",
            "reboot": "1",
            "aux": "0",
        }})
        .to_string()
    };
    let headers = [
        ("authorization", format!("Basic {key}")),
        ("content-type", "application/json".into()),
    ];
    let refused = send(
        &lab.router,
        "POST",
        "/api/core/firmware/set",
        &headers,
        &save("https://mirror.example.org/opn sense"),
    )
    .await;
    assert_eq!(
        refused.body,
        r#"{"status":"failure","status_msg":["Text may not contain spaces or tabs."]}"#
    );
    let saved = send(
        &lab.router,
        "POST",
        "/api/core/firmware/set",
        &headers,
        &save("https://mirror.example.org/opnsense"),
    )
    .await;
    assert_eq!(saved.body, r#"{"status":"ok"}"#);
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    assert!(config.contains("<mirror>https://mirror.example.org/opnsense</mirror>"));
    assert!(config.contains("<flavour>libressl</flavour>"));
    assert!(!config.contains("os-acme-client"));
}
