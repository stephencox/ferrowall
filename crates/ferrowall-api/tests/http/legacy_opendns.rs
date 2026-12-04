//! Services: OpenDNS (`www/services_opendns.php`) against the stock page's saves and refusals
//! recorded on the throwaway VM over the OpenDNS lab account (tools/goldens/legacy.sh,
//! `opendns_`; the lab password masked): the account and switches saved, the system's DNS
//! servers set as the page sets them (OpenDNS's own, emptied, or untouched in standalone
//! mode), and the page's messages in its order. Test/Update is never recorded (it reaches
//! OpenDNS); it is checked here against a fake configd.

use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::lab::ROOT_PASSWORD;
use crate::legacy::{changes, config, form, lab, post, recordings, testdata};

const PAGE: &str = "/ferrowall/www/services_opendns.php";

fn saved(case: &Value) -> bool {
    case["savemsg"].is_string()
}

#[tokio::test]
async fn opendns_saves_like_php() {
    let mut checked = 0;
    for (name, case) in recordings("opendns_") {
        if !saved(&case) {
            continue;
        }
        let lab = lab(&case);
        let before = config(&lab);
        for earlier in case["before_posted"].as_array().into_iter().flatten() {
            let (_, answer) = post(&lab, PAGE, "root", ROOT_PASSWORD, &form(earlier), true).await;
            assert_eq!(answer["result"], "saved", "{name}: before");
        }
        let (status, answer) = post(
            &lab,
            PAGE,
            "root",
            ROOT_PASSWORD,
            &form(&case["posted"]),
            true,
        )
        .await;
        assert_eq!(status, 200, "{name}");
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(answer["savemsg"], case["savemsg"], "{name}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 5);
}

#[tokio::test]
async fn opendns_messages_are_phps_in_order() {
    let mut checked = 0;
    for (name, case) in recordings("opendns_") {
        if saved(&case) {
            continue;
        }
        let lab = lab(&case);
        let before = config(&lab);
        let (_, answer) = post(
            &lab,
            PAGE,
            "root",
            ROOT_PASSWORD,
            &form(&case["posted"]),
            true,
        )
        .await;
        assert_eq!(answer["result"], "failed", "{name}");
        assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        assert_eq!(config(&lab), before, "{name}: nothing written");
        checked += 1;
    }
    assert_eq!(checked, 3);
}

/// Every file under `dir`, read as text where it can be.
fn texts(dir: &std::path::Path) -> Vec<(std::path::PathBuf, String)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(texts(&path));
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            found.push((path, text));
        }
    }
    found
}

/// Review Focus 5: Test/Update sends the form's account through the port's helper alone,
/// its password in a 0600 input file (never a configd argument), removed after; the
/// answer's lines come back; nothing is saved, nothing else runs, and the password is in
/// no file the server keeps (its logs included).
#[tokio::test]
async fn the_opendns_test_keeps_its_password_out_of_configd_and_logs() {
    const SECRET: &str = "test-only-opendns-secret";
    let case = testdata("opendns_unchanged.json");
    let lab = lab(&case);
    let before = config(&lab);
    let seen: Arc<Mutex<Vec<(u32, Value)>>> = Arc::default();
    let inputs = Arc::clone(&seen);
    lab.configd.handle(move |action| {
        let path = action.strip_prefix("ferrowall opendns 'register' '")?;
        let path = path.strip_suffix('\'')?;
        let mode = std::fs::metadata(path).ok()?.permissions().mode() & 0o777;
        let input: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        inputs.lock().unwrap().push((mode, input));
        Some(r#"{"result":"good 192.0.2.1\r\nbadauth\r\n"}"#.into())
    });
    let sent_before = lab.configd.sent().len();
    let body = json!({
        "enable": "yes", "username": "lab-opendns", "password": SECRET,
        "host": "lab-net", "test": "Test/Update",
    });
    let (status, answer) = post(&lab, PAGE, "root", ROOT_PASSWORD, &body, true).await;
    assert_eq!(status, 200);
    assert_eq!(answer["result"], "tested", "{answer}");
    assert_eq!(answer["input_errors"], json!([]));
    assert_eq!(
        answer["test_results"],
        json!(["good 192.0.2.1", "badauth", ""])
    );
    let sent: Vec<String> = lab.configd.sent().into_iter().skip(sent_before).collect();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(
        sent[0].starts_with("ferrowall opendns 'register' '"),
        "{sent:?}"
    );
    assert!(!sent[0].contains(SECRET));
    let inputs = seen.lock().unwrap().clone();
    assert_eq!(inputs.len(), 1);
    assert_eq!(inputs[0].0, 0o600);
    assert_eq!(
        inputs[0].1,
        json!({"username": "lab-opendns", "password": SECRET, "host": "lab-net"})
    );
    assert_eq!(config(&lab), before, "nothing saved");
    for (path, text) in texts(lab.dir.path()) {
        assert!(
            !text.contains(SECRET),
            "{} holds the password",
            path.display()
        );
    }
}

/// Test/Update runs on a form PHP refuses too, and shows both.
#[tokio::test]
async fn the_opendns_test_runs_with_input_errors() {
    let case = testdata("opendns_unchanged.json");
    let lab = lab(&case);
    lab.configd.handle(|action| {
        action
            .starts_with("ferrowall opendns 'register'")
            .then(|| r#"{"result":false}"#.into())
    });
    let body =
        json!({"enable": "yes", "username": "", "password": "", "host": "", "test": "Test/Update"});
    let (_, answer) = post(&lab, PAGE, "root", ROOT_PASSWORD, &body, true).await;
    assert_eq!(answer["result"], "tested");
    assert_eq!(
        answer["input_errors"],
        testdata("opendns_enable_empty.json")["input_errors"]
    );
    assert_eq!(answer["test_results"], json!([""]));
}
