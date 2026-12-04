//! VPN: OpenVPN: Client Export (`OpenVPN/Api/ExportController.php`), against the stock API's
//! sequence recorded on the throwaway VM (`openvpn_export_`) from the OpenVPN lab: providers,
//! accounts, templates, the presets' validation and store, and downloads of each template
//! (their content as http.sh records it: a text file's keys masked, an archive's members).
//! The fake configd answers the Trust helper's `parse` and the OpenVPN helper's
//! `certificates` as the real helpers did on that VM (trust/openvpn.json), and each `export`
//! with the file PHP answered.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::lab::{
    lab_with, recording, replay, send, sign_in, with_openvpn_lab, Lab, ROOT_PASSWORD,
};

const SERVER: &str = "1045a0a2-1d84-4a58-a4be-97be7479ce9f";

fn recorded(name: &str) -> Value {
    serde_json::from_str(recording(name)["body"].as_str().unwrap()).unwrap()
}

fn helpers_recorded() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/trust/openvpn.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// `ferrowall <helper> '<step>' '<path>'`.
fn helper_call(action: &str, helper: &str) -> Option<(String, String)> {
    let rest = action.strip_prefix(&format!("ferrowall {helper} '"))?;
    let (step, rest) = rest.split_once("' '")?;
    Some((step.to_string(), rest.strip_suffix('\'')?.to_string()))
}

/// The lab with both helpers faked: `exports` are the files the export step answers in
/// turn (a provider that isn't one of the three answers `{}`). Every export input is kept.
fn export_lab(exports: Vec<Value>) -> (Lab, Arc<Mutex<Vec<Value>>>) {
    let lab = lab_with(&[]);
    with_openvpn_lab(&lab);
    let recorded = helpers_recorded();
    let config = lab.dir.path().join("config.xml");
    let inputs: Arc<Mutex<Vec<Value>>> = Arc::default();
    let seen = Arc::clone(&inputs);
    let queue = Arc::new(Mutex::new(VecDeque::from(exports)));
    lab.configd.handle(move |action| {
        if let Some((step, path)) = helper_call(action, "trust") {
            assert_eq!(step, "parse");
            let input: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
            let x509: Vec<Value> = input["x509"]
                .as_array()?
                .iter()
                .map(|pem| {
                    recorded["parsed"]
                        .get(pem.as_str().unwrap_or_default())
                        .cloned()
                        .unwrap_or(json!(false))
                })
                .collect();
            return Some(json!({"x509": x509, "csr": [], "key": [], "pair": []}).to_string());
        }
        let (step, path) = helper_call(action, "openvpn")?;
        let input: Value = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
        seen.lock()
            .unwrap()
            .push(json!({"step": step, "input": input}));
        match step.as_str() {
            "certificates" => {
                // A certificate no longer in the config is found by neither helper.
                let stored = std::fs::read_to_string(&config).ok()?;
                let gone = |refid: &Value| {
                    refid.as_str().is_some_and(|refid| {
                        !refid.is_empty() && !stored.contains(&format!("<refid>{refid}</refid>"))
                    })
                };
                if gone(&input["server"]) {
                    let mut found = recorded["certificates"]
                        .get(format!(
                            "6b10000000e01|{}",
                            input["client"].as_str().unwrap_or("null")
                        ))
                        .cloned()
                        .unwrap_or(json!({"client": false}));
                    found["server"] = json!(false);
                    return Some(found.to_string());
                }
                let key = format!(
                    "{}|{}",
                    input["server"].as_str().unwrap_or_default(),
                    input["client"].as_str().unwrap_or("null")
                );
                Some(
                    recorded["certificates"]
                        .get(&key)
                        .cloned()
                        .unwrap_or(json!({"server": false, "client": false}))
                        .to_string(),
                )
            }
            "export" => {
                let template = input["config"]["template"].as_str().unwrap_or_default();
                if !["ArchiveOpenVPN", "PlainOpenVPN", "ViscosityVisz"].contains(&template) {
                    return Some("{}".into());
                }
                queue
                    .lock()
                    .unwrap()
                    .pop_front()
                    .map(|file| file.to_string())
            }
            _ => None,
        }
    });
    (lab, inputs)
}

/// The files PHP answered, in the sequence's order.
fn recorded_files() -> Vec<Value> {
    [
        "download_plain",
        "download_plain_no_port",
        "download_no_cert",
        // 26.7.10 refuses the server's own certificate and one of another CA before any
        // export: the archive is the user's (e02) now.
        "download_archive_user",
        "download_viscosity",
    ]
    .iter()
    .map(|name| {
        let body = recorded(&format!("openvpn_export_{name}"));
        json!({"filename": body["filename"], "filetype": body["filetype"], "content": body["content"]})
    })
    .collect()
}

#[tokio::test]
async fn with_no_server_the_providers_are_an_empty_list() {
    // json_encode([]) on a box with no OpenVPN server.
    let lab = lab_with(&[]);
    assert_eq!(replay(&lab, |name| name.starts_with("vpn_none_")).await, 1);
}

#[tokio::test]
async fn the_export_controller_answers_like_php_in_sequence() {
    let (lab, inputs) = export_lab(recorded_files());
    let export = |name: &str| name.starts_with("openvpn_export_");
    assert_eq!(replay(&lab, export).await, 31);
    let inputs = inputs.lock().unwrap();
    let exports: Vec<&Value> = inputs
        .iter()
        .filter(|seen| seen["step"] == "export")
        .map(|seen| &seen["input"]["config"])
        .collect();
    assert_eq!(exports.len(), 6);
    // downloadAction()'s config: the instance, its certificates and every preset field.
    let plain = exports[0];
    // The preset's own vpnid (the server's uuid) is copied over the instance's too.
    assert_eq!(plain["vpnid"], SERVER);
    assert_eq!(plain["local_port"], "1195");
    assert_eq!(plain["client_cn"], "lab_ovpn_user");
    assert_eq!(plain["server_subject_name"], "/C=NZ/CN=vpn.lab.internal");
    assert_eq!(plain["server_cert_is_srv"], true);
    assert!(plain["server_ca_chain"]
        .as_str()
        .unwrap()
        .contains("BEGIN CERTIFICATE"));
    // upstream-php-bugs #55: an empty preset port replaces the server's.
    assert_eq!(exports[1]["local_port"], "");
    // Without a client certificate, no client fields.
    assert!(exports[2].get("client_cn").is_none());
    // The PKCS#12 password goes to the helper, and isn't stored.
    assert_eq!(exports[3]["p12_password"], "lab-p12-pass");
    let config = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    assert!(!config.contains("lab-p12-pass"));
}

async fn post(lab: &Lab, path: &str, body: &Value) -> (u16, Value) {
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
        &body.to_string(),
    )
    .await;
    (answer.status, serde_json::from_str(&answer.body).unwrap())
}

fn presets(template: &str) -> Value {
    json!({"openvpn_export": {
        "hostname": "vpn.lab.internal", "template": template, "local_port": "1195",
        "random_local_port": "1", "validate_server_cn": "1", "cryptoapi": "0",
        "auth_nocache": "0", "static_challenge": "0", "plain_config": "",
        "p12_password": "lab-only-p12",
    }})
}

/// Review Focus 3: the client's key and the PKCS#12 password reach the helper in its input
/// file only; neither is in a configd action, and the files are gone after, a failing export
/// too.
#[tokio::test]
async fn an_export_keeps_its_secrets_out_of_configd_and_logs() {
    let (lab, inputs) = export_lab(Vec::new());
    // No file queued: the export step answers nothing, as a failing helper.
    let (status, _) = post(
        &lab,
        &format!("/api/openvpn/export/download/{SERVER}/6b10000000e02"),
        &presets("ArchiveOpenVPN"),
    )
    .await;
    assert_eq!(status, 500);
    let (_, answer) = post(
        &lab,
        &format!("/api/openvpn/export/download/{SERVER}/6b10000000e02"),
        &presets("NoSuchProvider"),
    )
    .await;
    // The template changed the preset again, so it was stored again; no file without a provider.
    assert_eq!(answer, json!({"result": "ok", "changed": true}));
    let inputs = inputs.lock().unwrap();
    let export = inputs.iter().find(|seen| seen["step"] == "export").unwrap();
    assert_eq!(export["input"]["config"]["p12_password"], "lab-only-p12");
    assert_eq!(export["input"]["config"]["client_prv"], "<private key>");
    for action in lab.configd.sent() {
        assert!(
            !action.contains("lab-only-p12") && !action.contains("PRIVATE"),
            "{action}"
        );
        assert!(
            !action.starts_with("ferrowall openvpn") || action.matches('\'').count() == 4,
            "{action}"
        );
    }
    let left: Vec<_> = std::fs::read_dir(lab.dir.path().join("trust"))
        .unwrap()
        .collect();
    assert!(left.is_empty(), "input files left: {left:?}");
    for log in ["PHP_errors.log", "pluginctl.log"] {
        let text = std::fs::read_to_string(lab.dir.path().join(log)).unwrap_or_default();
        assert!(!text.contains("lab-only-p12"), "{log}");
    }
}

/// Review Focus 2: an unknown client certificate is PHP's UserException, before the presets
/// are stored; a server whose own certificate is gone still exports, without its subject
/// or CA chain.
#[tokio::test]
async fn an_export_without_its_certificate_answers_as_php_does() {
    let (lab, inputs) = export_lab(recorded_files());
    let before = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    let (_, answer) = post(
        &lab,
        &format!("/api/openvpn/export/download/{SERVER}/nope"),
        &presets("PlainOpenVPN"),
    )
    .await;
    assert_eq!(answer, recorded("openvpn_export_download_unknown_cert"));
    assert_eq!(
        std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap(),
        before
    );
    // The server certificate gone from Trust: the helper finds none.
    let path = lab.dir.path().join("config.xml");
    let config = before.replace(
        "<refid>6b10000000e01</refid>",
        "<refid>6b10000000e0x</refid>",
    );
    std::fs::write(&path, config).unwrap();
    let (_, answer) = post(
        &lab,
        &format!("/api/openvpn/export/download/{SERVER}"),
        &presets("PlainOpenVPN"),
    )
    .await;
    assert_eq!(answer["result"], "ok");
    let inputs = inputs.lock().unwrap();
    let config = &inputs
        .iter()
        .rev()
        .find(|seen| seen["step"] == "export")
        .unwrap()["input"]["config"];
    assert_eq!(config["server_ca_chain"], "");
    assert_eq!(config["server_subject_name"], Value::Null);
    assert!(config.get("server_subject").is_none());
}

/// Review Focus 4: hostile vpnids and certrefs are refused or reach the helper inside its
/// input file only.
#[tokio::test]
async fn hostile_export_requests_answer_as_php_does() {
    let (lab, inputs) = export_lab(recorded_files());
    for path in [
        "download/x;id/6b10000000e02",
        "download/..%2F..%2Fetc/6b10000000e02",
    ] {
        let (_, answer) = post(
            &lab,
            &format!("/api/openvpn/export/{path}"),
            &presets("PlainOpenVPN"),
        )
        .await;
        assert_eq!(answer, json!({"result": "failed"}), "{path}");
    }
    let (_, answer) = post(
        &lab,
        &format!("/api/openvpn/export/download/{SERVER}/x';reboot;'"),
        &presets("PlainOpenVPN"),
    )
    .await;
    assert_eq!(answer, recorded("openvpn_export_download_unknown_cert"));
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        "/api/openvpn/export/accounts/x;id",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
        ],
        "",
    )
    .await;
    assert_eq!(
        serde_json::from_str::<Value>(&answer.body).unwrap(),
        recorded("openvpn_export_accounts_none")
    );
    let asked = inputs.lock().unwrap();
    assert!(asked
        .iter()
        .any(|seen| seen["input"]["client"] == "x';reboot;'"));
    for action in lab.configd.sent() {
        assert!(
            !action.contains("reboot") && !action.contains("x;id"),
            "{action}"
        );
    }
}

/// The final review's cases, recorded with the lab running (`openvpn_order_`): the status
/// type filter in the request's order with its duplicates (`array_intersect()`), then, with
/// lab_server's CA emptied, its certificate gone and its description cleared, and a legacy
/// server described "0" beside it: its accounts (no CA matches no certificate), the legacy
/// server's, and the providers' names (PHP's "server" fallback never applies to an instance;
/// SimpleXML's `empty()` takes "0" as empty).
#[tokio::test]
async fn the_review_cases_answer_like_php() {
    let (lab, _) = export_lab(Vec::new());
    let counters = |text: &str| {
        regex::Regex::new(r#""(bytes_sent|bytes_received)":"[0-9]*""#)
            .unwrap()
            .replace_all(text, r#""$1":"<n>""#)
            .into_owned()
    };
    let config = lab.dir.path().join("config.xml");
    let ran = crate::lab::replay_guided(
        &lab,
        |name| name.starts_with("openvpn_order_"),
        counters,
        |step| {
            assert_eq!(step, "openvpn_order_gone");
            let text = std::fs::read_to_string(&config).unwrap();
            let text = text
                .replace("<ca>6b10000000c01</ca>", "<ca/>")
                .replacen("<refid>6b10000000e01</refid>", "<refid>6b10000000e0x</refid>", 1)
                .replace("<description>lab_server</description>", "<description/>")
                .replace(
                    "<openvpn/>",
                    "<openvpn><openvpn-server><vpnid>7</vpnid><description>0</description><protocol>UDP4</protocol><local_port>1197</local_port><caref>6b10000000c02</caref></openvpn-server></openvpn>",
                );
            std::fs::write(&config, text).unwrap();
        },
    )
    .await;
    assert_eq!(ran, 6);
}
