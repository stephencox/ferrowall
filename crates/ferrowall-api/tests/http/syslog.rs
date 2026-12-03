//! Logging: Syslog's SettingsController and its ServiceController over
//! ApiMutableServiceControllerBase, replayed against the stock GUI's recorded answers.

use md5::Digest;
use serde_json::{json, Value};

use crate::lab::{lab_with, replay, send, sign_in, Lab, ROOT_PASSWORD};

/// configd's answer to `syslog status` on the throwaway VM.
const RUNNING: &str = "syslog_ng is running as pid 53697.\n";

fn lab() -> Lab {
    let lab = lab_with(&[]);
    lab.configd.answer("'syslog' status", RUNNING);
    lab.configd
        .answer("template reload 'OPNsense/Syslog'", "OK\n");
    lab
}

/// What was sent to configd for the service, leaving out the option list the model reads
/// when it loads (`syslog list applications`), as PHP's `serviceEnabled()` loads it too.
fn service_actions(lab: &Lab) -> Vec<String> {
    lab.configd
        .sent()
        .into_iter()
        .filter(|action| action != "syslog list applications")
        .collect()
}

/// Sets `general.enabled` in the lab's Syslog section.
fn set_enabled(lab: &Lab, enabled: &str) {
    let path = lab.dir.path().join("config.xml");
    let config = std::fs::read_to_string(&path).unwrap();
    let at = config.find("<Syslog").unwrap();
    let start = at + config[at..].find("<enabled>").unwrap();
    let end = start + config[start..].find("</enabled>").unwrap() + "</enabled>".len();
    std::fs::write(
        &path,
        format!(
            "{}<enabled>{enabled}</enabled>{}",
            &config[..start],
            &config[end..]
        ),
    )
    .unwrap();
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
async fn the_syslog_controllers_answer_like_php_in_sequence() {
    let lab = lab();
    // The statistics are live counters; they have a test of their own.
    let checked = replay(&lab, |name| {
        name.starts_with("syslog_")
            && name != "syslog_stats"
            && !name.starts_with("syslog_validation_")
    })
    .await;
    assert_eq!(checked, 13);
}

#[tokio::test]
async fn a_destination_is_validated_as_the_syslog_model_validates_it() {
    // Syslog::performValidation(): the transport's family against an address, and a
    // certificate for TLS, on each changed field as the stock GUI answered.
    let lab = lab();
    let checked = replay(&lab, |name| name.starts_with("syslog_validation_")).await;
    assert_eq!(checked, 3);
}

#[tokio::test]
async fn reconfigure_renders_the_template_then_restarts_or_stops_by_enabled() {
    let lab = lab();
    assert_eq!(
        call(&lab, "POST", "/api/syslog/service/reconfigure", "{}").await,
        json!({"status": "ok"})
    );
    // Syslog doesn't force a restart: running and enabled, it is reloaded.
    assert_eq!(
        service_actions(&lab),
        [
            "template reload 'OPNsense/Syslog'",
            "'syslog' status",
            "'syslog' reload"
        ]
    );
    let lab = self::lab();
    set_enabled(&lab, "0");
    call(&lab, "POST", "/api/syslog/service/reconfigure", "{}").await;
    assert_eq!(
        service_actions(&lab),
        ["'syslog' stop", "template reload 'OPNsense/Syslog'"]
    );
}

#[tokio::test]
async fn a_failed_template_is_phps_configuration_exception() {
    let lab = lab_with(&[]);
    lab.configd.answer("'syslog' status", RUNNING);
    lab.configd
        .answer("template reload 'OPNsense/Syslog'", "ERR\n");
    assert_eq!(
        call(&lab, "POST", "/api/syslog/service/reconfigure", "{}").await,
        json!({
            "errorMessage": "Template generation failed for internal service \"syslog\". See backend log for details.",
            "errorTitle": "Configuration exception",
            "errorLevel": "error"
        })
    );
}

#[tokio::test]
async fn status_reports_running_stopped_and_disabled() {
    for (enabled, answer, status) in [
        ("1", RUNNING, "running"),
        ("1", "syslog_ng is not running.\n", "stopped"),
        ("0", "syslog_ng is not running.\n", "disabled"),
        ("0", "", "disabled"),
        ("1", "", "unknown"),
        // strpos() > 0: at the very start it isn't found.
        ("1", "is running\n", "unknown"),
    ] {
        let lab = lab_with(&[]);
        set_enabled(&lab, enabled);
        lab.configd.answer("'syslog' status", answer);
        let reply = call(&lab, "GET", "/api/syslog/service/status", "").await;
        assert_eq!(reply["status"], status, "{enabled} {answer:?}");
        assert_eq!(reply["widget"]["caption_restart"], "Restart");
    }
}

#[tokio::test]
async fn service_actions_need_post_and_send_the_quoted_name() {
    let lab = lab();
    lab.configd.answer("'syslog' restart", "OK\n");
    assert_eq!(
        call(&lab, "GET", "/api/syslog/service/restart", "").await,
        json!({"response": []})
    );
    assert_eq!(
        call(&lab, "POST", "/api/syslog/service/restart", "{}").await,
        json!({"response": "OK"})
    );
}

#[tokio::test]
async fn reset_answers_ok_only_when_configd_does() {
    let lab = lab();
    lab.configd.answer("syslog reset", "OK\n");
    assert_eq!(
        call(&lab, "POST", "/api/syslog/service/reset", "{}").await,
        json!({"status": "ok"})
    );
    lab.configd.answer("syslog reset", "Execute error\n");
    assert_eq!(
        call(&lab, "POST", "/api/syslog/service/reset", "{}").await,
        json!({"status": "failed"})
    );
}

/// statsAction(): each line of `syslog stats` a record keyed by its md5, its destination's
/// description beside it, then the search, the page and the sort, in PHP's order.
#[tokio::test]
async fn stats_follow_phps_rules() {
    let lab = lab();
    let recorded = std::fs::read_to_string(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../ferrowall-model/testdata/configd/syslog_stats.json"),
    )
    .unwrap();
    let lines = recorded.trim().lines().count() - 1;
    let all = call(
        &lab,
        "POST",
        "/api/syslog/service/stats",
        r#"{"current":1,"rowCount":50,"sort":{}}"#,
    )
    .await;
    assert_eq!(all["total"], lines);
    assert_eq!(all["rowCount"], 50);
    let first = &all["rows"][0];
    let line = recorded.trim().lines().nth(1).unwrap();
    let digest: String = md5::Md5::digest(line.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(first["#"], digest);
    assert_eq!(first["SourceName"], line.split(';').next().unwrap());
    assert_eq!(first["Description"], "");
    let found = call(
        &lab,
        "POST",
        "/api/syslog/service/stats",
        r#"{"current":1,"rowCount":50,"searchPhrase":"d_local_ntpd"}"#,
    )
    .await;
    assert!(found["total"].as_u64().unwrap() >= 1);
    for row in found["rows"].as_array().unwrap() {
        assert!(row.to_string().contains("d_local_ntpd"));
    }
    let sorted = call(
        &lab,
        "POST",
        "/api/syslog/service/stats",
        r#"{"current":1,"rowCount":9999,"sort":{"Number":"desc"}}"#,
    )
    .await;
    let numbers: Vec<i64> = sorted["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["Number"].as_str().unwrap().parse().unwrap())
        .collect();
    assert!(
        numbers.windows(2).all(|pair| pair[0] >= pair[1]),
        "{numbers:?}"
    );
}
