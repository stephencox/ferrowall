//! Trust: the helper's path (`ferrowall trust <step> <input>`), and Authorities
//! (`Trust/Api/CaController.php`).

use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::lab::lab_with;

/// `ferrowall trust '<step>' '<path>'`: the step and the input file's path.
fn trust_call(action: &str) -> Option<(String, String)> {
    let rest = action.strip_prefix("ferrowall trust '")?;
    let (step, rest) = rest.split_once("' '")?;
    Some((step.to_string(), rest.strip_suffix('\'')?.to_string()))
}

/// One helper call as the fake configd saw it: the action, the step, the input file's
/// content, its mode and its directory's mode.
type Seen = (String, String, String, u32, u32);

#[tokio::test]
async fn trust_input_never_reaches_configd_and_is_removed() {
    let lab = lab_with(&[]);
    let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
    let record = Arc::clone(&seen);
    lab.configd.handle(move |action| {
        let (step, path) = trust_call(action)?;
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let mode = |at: &std::path::Path| {
            std::fs::metadata(at)
                .map(|found| found.permissions().mode() & 0o777)
                .unwrap_or(0)
        };
        let path_ = std::path::Path::new(&path);
        record.lock().unwrap().push((
            action.to_string(),
            step.clone(),
            content,
            mode(path_),
            mode(path_.parent().unwrap()),
        ));
        Some(
            if step == "create" {
                r#"{"crt":"CRT","prv":"PRV"}"#
            } else {
                "Execute error"
            }
            .to_string(),
        )
    });
    let key = "-----BEGIN PRIVATE KEY-----\nMIIlabonly\n-----END PRIVATE KEY-----\n";
    let state = Arc::clone(&lab.state);
    let (created, failed) = tokio::task::spawn_blocking(move || {
        (
            ferrowall_api::trust::helper::trust(&state, "create", &json!({"prv": key})),
            ferrowall_api::trust::helper::trust(
                &state,
                "sign",
                &json!({"prv": key, "passphrase": "pw-lab"}),
            ),
        )
    })
    .await
    .unwrap();
    assert_eq!(created.unwrap()["crt"], "CRT");
    assert!(failed.is_err(), "configd's Execute error is an error");
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    for (action, step, content, file_mode, dir_mode) in &seen {
        let (_, path) = trust_call(action).unwrap();
        assert_eq!(action, &format!("ferrowall trust '{step}' '{path}'"));
        assert!(
            !action.contains("PRIVATE") && !action.contains("pw-lab"),
            "{action}"
        );
        assert!(
            content.contains("MIIlabonly"),
            "the key went in the file: {content}"
        );
        assert_eq!((*file_mode, *dir_mode), (0o600, 0o700), "{path}");
        assert!(!std::path::Path::new(&path).exists(), "{path} removed");
    }
    assert!(lab
        .configd
        .sent()
        .iter()
        .all(|sent| !sent.contains("PRIVATE") && !sent.contains("pw-lab")));
}

#[tokio::test]
async fn the_ca_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    let asked = crate::trust_ca_fixture::install(&lab);
    let checked = crate::lab::replay_masked(
        &lab,
        |name| name.starts_with("trust_ca_"),
        crate::trust_ca_fixture::mask_keys,
    )
    .await;
    assert_eq!(checked, 29);
    // Each internal CA was made by the helper, never with a key in its arguments.
    let creates: Vec<Value> = asked
        .lock()
        .unwrap()
        .iter()
        .filter(|(step, _)| step == "create")
        .map(|(_, input)| input.clone())
        .collect();
    assert_eq!(creates.len(), 3);
    assert_eq!(creates[1]["x509_extensions"], "v3_ca");
    assert_eq!(creates[1]["caref"], "6b1000000aaa1");
    assert_eq!(
        creates[1]["extns"]["authorityInfoAccess"],
        "OCSP;URI:http://ocsp.lab.internal/"
    );
    assert_eq!(creates[2]["x509_extensions"], "ocsp");
    let sent = lab.configd.sent();
    let configured = sent
        .iter()
        .filter(|sent| sent.contains("system trust configure"))
        .count();
    assert!(configured >= 7, "{sent:#?}");
}

/// A CA other CAs name as their issuer is refused (26.7.11, `CA in use`, each issuer named),
/// alone and in a bulk delete, and stays listed: the recordings' `del_bulk_in_use`,
/// `del_root_in_use` and `search_after_root`, which the sequence replays against ferrowall.
#[tokio::test]
async fn a_ca_in_use_is_refused_as_php_refuses_it() {
    for name in ["trust_ca_del_bulk_in_use", "trust_ca_del_root_in_use"] {
        let recorded = crate::lab::recording(name);
        assert_eq!(recorded["status"], 500, "{name}");
        let body: Value = serde_json::from_str(recorded["body"].as_str().unwrap()).unwrap();
        assert_eq!(body["errorTitle"], "CA in use", "{name}");
        assert!(
            body["errorMessage"]
                .as_str()
                .unwrap()
                .contains("Lab Intermediate CA {ca}"),
            "{name}"
        );
    }
    let after: Value = serde_json::from_str(
        crate::lab::recording("trust_ca_search_after_root")["body"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let refids: Vec<&str> = after["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["refid"].as_str().unwrap())
        .collect();
    assert!(
        refids.contains(&"6b1000000aaa1"),
        "the root is still listed"
    );
}
