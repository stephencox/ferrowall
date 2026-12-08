//! Services: Captive Portal's zones, templates and service (`CaptivePortal/Api/{Settings,
//! Template,Service}Controller.php`) against the stock answers recorded on the throwaway VM
//! in the `portal` state (tools/goldens/recipes.txt: opt1, the voucher server, a zone with
//! listed origins, the lab template, the service running): every zone action and refusal,
//! the templates downloaded (compared by their zip members), saved (a subfolder, an upsert,
//! a uuid not found, content that isn't a zip, too many files) and deleted, and the
//! service. configd's `strip_template` answers as stock's did for the same content
//! (portal_strip_template.json, recorded by `portal_seed.sh strip`); `fetch_template`
//! answers a zip of the members stock's download held.

use std::collections::HashMap;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::lab::{
    lab_with, recording, replay_masked, send, sign_in, testdata, with_portal_lab, Lab,
    ROOT_PASSWORD,
};

/// CRC-32 (IEEE), as a zip stores it.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A zip of empty stored members with these names.
fn stored_zip(names: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for name in names {
        let offset = u32::try_from(out.len()).unwrap();
        let crc = crc32(b"");
        let length = u16::try_from(name.len()).unwrap();
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(name.as_bytes());
        central.extend_from_slice(b"PK\x01\x02");
        central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&[0; 8]);
        central.extend_from_slice(&length.to_le_bytes());
        central.extend_from_slice(&[0; 12]);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let start = u32::try_from(out.len()).unwrap();
    let size = u32::try_from(central.len()).unwrap();
    let count = u16::try_from(names.len()).unwrap();
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

/// configd's template actions: `fetch_template` a zip with the members stock's download of
/// that file id held, `strip_template` stock's answer for the file's content.
fn template_configd(lab: &Lab) {
    use base64::Engine;
    let mut downloads: HashMap<String, Vec<String>> = HashMap::new();
    for (fileid, case) in [
        ("6b13bfdf61d04", "portal_template_get"),
        ("default", "portal_template_get_default"),
        ("nosuchfile0001", "portal_template_get_unknown"),
    ] {
        let names: Vec<String> =
            serde_json::from_str(recording(case)["body"].as_str().unwrap()).unwrap();
        downloads.insert(fileid.to_string(), names);
    }
    let strips: HashMap<String, String> = serde_json::from_str(
        &std::fs::read_to_string(testdata("http/portal_strip_template.json")).unwrap(),
    )
    .unwrap();
    lab.configd.handle(move |event| {
        if let Some(rest) = event.strip_prefix("captiveportal fetch_template ") {
            let fileid = rest.trim_matches('\'');
            let names = downloads.get(fileid)?;
            let payload = base64::engine::general_purpose::STANDARD.encode(stored_zip(names));
            return Some(json!({"payload": payload}).to_string());
        }
        if let Some(rest) = event.strip_prefix("captiveportal strip_template ") {
            let path = rest.trim_matches('\'');
            let content = std::fs::read(path).ok()?;
            let digest: String = Sha256::digest(&content)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            return strips.get(&digest).cloned();
        }
        None
    });
}

/// A stored template's `content` (a base64 zip) as its members' names: a new one's zip
/// carries the time it was stripped; and the file id `uniqid()` gives a new one.
fn templates_masked(text: &str) -> String {
    use base64::Engine;
    let content = regex::Regex::new(r#""content":"([^"]*)""#).unwrap();
    let text = content.replace_all(text, |found: &regex::Captures| {
        let raw = found[1].replace("\\/", "/");
        let names = base64::engine::general_purpose::STANDARD
            .decode(raw.as_bytes())
            .map(|zip| crate::lab::zip_names(&zip))
            .unwrap_or_else(|_| "not base64".into());
        format!("\"content\":{}", serde_json::to_string(&names).unwrap())
    });
    let uniqid = regex::Regex::new(r#""fileid":"[0-9a-f]{13}""#).unwrap();
    uniqid
        .replace_all(&text, r#""fileid":"<uniqid>""#)
        .replace(crate::lab::ROOT_PASSWORD, "<secret>")
}

fn portal_lab() -> Lab {
    let lab = lab_with(&[]);
    with_portal_lab(&lab);
    template_configd(&lab);
    lab
}

/// `path` as root: its status and its body read as JSON.
async fn root_call(lab: &Lab, method: &str, path: &str, body: &str) -> (u16, Value) {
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
    (answer.status, serde_json::from_str(&answer.body).unwrap())
}

/// The base's `getAction()` and `setAction()`, which both controllers inherit: the model under
/// its name, and a POST without it validated and saved as it stands, as stock's does (found by
/// the release rehearsal's model-gets set, where both answered 404).
#[tokio::test]
async fn the_portal_controllers_answer_the_base_get_and_set() {
    let lab = portal_lab();
    let (status, zones) = root_call(&lab, "GET", "/api/captiveportal/settings/get", "").await;
    assert_eq!(status, 200);
    let (_, searched) = root_call(
        &lab,
        "POST",
        "/api/captiveportal/settings/search_zones",
        r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":""}"#,
    )
    .await;
    let uuid = searched["rows"][0]["uuid"].as_str().unwrap().to_string();
    assert!(
        zones["zone"]["zones"]["zone"].get(&uuid).is_some(),
        "{zones}"
    );
    let (status, templates) = root_call(&lab, "GET", "/api/captiveportal/template/get", "").await;
    assert_eq!(status, 200);
    assert!(
        templates["template"]["templates"].is_object(),
        "{templates}"
    );
    for path in ["settings", "template"] {
        let (status, answer) = root_call(
            &lab,
            "POST",
            &format!("/api/captiveportal/{path}/set"),
            "{}",
        )
        .await;
        assert_eq!(
            (status, answer),
            (200, json!({"result": "saved"})),
            "{path}"
        );
    }
}

#[tokio::test]
async fn the_portal_zones_answer_like_php_in_sequence() {
    let lab = portal_lab();
    let checked = replay_masked(
        &lab,
        |name| name.starts_with("portal_zone_"),
        templates_masked,
    )
    .await;
    assert_eq!(checked, 13);
}

#[tokio::test]
async fn the_portal_templates_answer_like_php_in_sequence() {
    let lab = portal_lab();
    let checked = replay_masked(
        &lab,
        |name| name.starts_with("portal_template_"),
        templates_masked,
    )
    .await;
    assert_eq!(checked, 12);
}

#[tokio::test]
async fn the_portal_service_answers_like_php() {
    let lab = portal_lab();
    lab.configd.answer("template reload OPNsense/IPFW", "OK");
    lab.configd.answer("ipfw reload", "OK");
    lab.configd
        .answer("template reload 'OPNsense/Captiveportal'", "OK");
    lab.configd.answer("'captiveportal' reload", "OK");
    lab.configd.answer("filter reload", "OK");
    let checked = replay_masked(
        &lab,
        |name| name.starts_with("portal_service_"),
        templates_masked,
    )
    .await;
    assert_eq!(checked, 2);
}

/// `ipfw reload` failing stops the reconfigure with its answer.
#[tokio::test]
async fn a_failing_ipfw_reload_stops_the_reconfigure() {
    let lab = portal_lab();
    lab.configd.answer("ipfw reload", "Execute error");
    let (session, token) =
        crate::lab::sign_in(&lab.router, "root", crate::lab::ROOT_PASSWORD).await;
    let answer = crate::lab::send(
        &lab.router,
        "POST",
        "/api/captiveportal/service/reconfigure",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        "{}",
    )
    .await;
    let body: Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(
        body,
        json!({"status": "error reloading ipfw (Execute error)"})
    );
    let sent = lab.configd.sent();
    assert_eq!(sent.last().map(String::as_str), Some("ipfw reload"));
}

/// A template's upload is read like the stock page's `post_max_size` allows (the zip as
/// base64 in JSON; strip_template.py itself enforces 50 MB and 1000 files), not cut at the
/// API's usual 4 MiB.
#[tokio::test]
async fn a_large_template_upload_reaches_strip_template() {
    use crate::lab::{send, sign_in, ROOT_PASSWORD};
    let lab = portal_lab();
    lab.configd.handle(|event| {
        event
            .starts_with("captiveportal strip_template ")
            .then(|| r#"{"error":"File too large"}"#.to_string())
    });
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let content = "A".repeat(6 * 1024 * 1024);
    let answer = send(
        &lab.router,
        "POST",
        "/api/captiveportal/template/save_template",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        &json!({"name": "big", "content": content}).to_string(),
    )
    .await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(
        serde_json::from_str::<Value>(&answer.body).unwrap(),
        json!({"name": "big", "error": "File too large"})
    );
}
