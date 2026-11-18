//! System: Log Files: `Diagnostics/Api/LogController.php`, whose `__call()` answers
//! `/api/diagnostics/log/<module>/<scope>[/clear|/export|/live]`. configd's answers for the
//! boot log (which stays as it is after boot) were recorded beside the HTTP cases
//! (testdata/log/configd.json).

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::Request;
use serde_json::{json, Value};

use crate::lab::{lab_with, replay, send, sign_in, Lab, ROOT_PASSWORD};

/// The lab, with configd answering each recorded event as it did.
fn lab() -> Lab {
    let lab = lab_with(&[]);
    let recorded: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/log/configd.json"),
        )
        .unwrap(),
    )
    .unwrap();
    for capture in recorded.as_object().unwrap().values() {
        lab.configd.answer(
            capture["event"].as_str().unwrap(),
            capture["answer"].as_str().unwrap(),
        );
    }
    lab
}

async fn call(lab: &Lab, method: &str, path: &str, body: &str) -> String {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    send(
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
    .await
    .body
}

/// A GET's headers and body, for the streamed answers.
async fn streamed(lab: &Lab, path: &str) -> (hyper::HeaderMap, Vec<u8>) {
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let request = Request::builder()
        .method("GET")
        .uri(path)
        .header("host", "localhost")
        .header("cookie", format!("ferrowall_session={session}"))
        .body(Full::new(Bytes::new()))
        .unwrap();
    let response = lab
        .router
        .handle(request, "127.0.0.1:50000".parse().unwrap())
        .await;
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (headers, body.to_vec())
}

#[tokio::test]
async fn log_search_sends_phps_parameters() {
    let lab = lab();
    let checked = replay(&lab, |name| name.starts_with("log_")).await;
    assert_eq!(checked, 8);
    let sent = lab.configd.sent();
    for event in [
        "system diag log '20' '0' '' 'core' 'boot' '' '0'",
        "system diag log '5' '5' 'cpu' 'core' 'boot' 'Notice,Informational' '0'",
        "system diag log '5000' '0' '' 'core' 'boot' '' '0'",
        "system diag log '10' '0' '' 'core' 'nosuchscope' '' '0'",
        "system diag log_stream '0' '0' 'unbound' 'core' 'boot' '' '0'",
        "system clear log 'core' 'routing'",
    ] {
        assert!(sent.contains(&event.to_string()), "{event} not in {sent:?}");
    }
}

#[tokio::test]
async fn search_input_reaches_configd_as_escaped_arguments() {
    let lab = lab();
    let phrase = r#"'"; $(x) .*["#;
    let body = json!({"current": 3, "rowCount": 999_999_999, "searchPhrase": phrase,
        "severity": ["Error", "Warning"], "validFrom": 1_700_000_000});
    call(
        &lab,
        "POST",
        "/api/diagnostics/log/core/system",
        &body.to_string(),
    )
    .await;
    // rowCount is capped at 9999, as PHP's min() does; the offset follows from it.
    assert_eq!(
        lab.configd.sent(),
        [
            r#"system diag log '9999' '19998' ''\''"; $(x) .*[' 'core' 'system' 'Error,Warning' '1700000000'"#
        ]
    );
}

#[tokio::test]
async fn clear_needs_post_and_sends_clear_log() {
    let lab = lab();
    assert_eq!(
        call(&lab, "GET", "/api/diagnostics/log/core/system/clear", "").await,
        "[]"
    );
    assert!(lab.configd.sent().is_empty());
    assert_eq!(
        call(&lab, "POST", "/api/diagnostics/log/core/system/clear", "{}").await,
        r#"{"status":"ok"}"#
    );
    assert_eq!(lab.configd.sent(), ["system clear log 'core' 'system'"]);
}

#[tokio::test]
async fn export_answers_csv_with_phps_header() {
    let lab = lab();
    let (headers, body) = streamed(
        &lab,
        "/api/diagnostics/log/core/boot/export?searchPhrase=unbound",
    )
    .await;
    assert_eq!(headers["content-type"], "text/csv;charset=UTF-8");
    assert_eq!(
        headers["content-disposition"],
        "attachment; filename=boot.log"
    );
    assert_eq!(headers["pragma"], "no-cache");
    // fpassthru(): configd's end-of-stream marker reaches the client too.
    assert!(
        body.ends_with(b"done.\n\0\0\0") || body.ends_with(b"...\n\0\0\0"),
        "{body:?}"
    );
}

#[tokio::test]
async fn an_unknown_scope_is_what_php_answers() {
    let lab = lab();
    let answer: Value = serde_json::from_str(
        &call(
            &lab,
            "POST",
            "/api/diagnostics/log/core/nosuchscope",
            r#"{"current":1,"rowCount":10,"sort":{}}"#,
        )
        .await,
    )
    .unwrap();
    assert_eq!(
        answer,
        json!({"filters": "", "rows": [], "total_rows": 0, "origin": "nosuchscope",
            "rowCount": 0, "total": 0, "current": 1})
    );
}

#[tokio::test]
async fn live_streams_escaped_lines_as_events() {
    let lab = lab();
    lab.configd.answer(
        "system diag log_live '3' 'a' 'core' 'system' ''",
        "event: message\ndata: {\"line\":\"<b>&\"}\n\n",
    );
    let (headers, body) = streamed(
        &lab,
        "/api/diagnostics/log/core/system/live?offset=3&searchPhrase=a",
    )
    .await;
    assert_eq!(headers["content-type"], "text/event-stream;charset=UTF-8");
    assert_eq!(headers["cache-control"], "no-cache");
    assert_eq!(headers["x-accel-buffering"], "no");
    assert_eq!(
        String::from_utf8(body).unwrap(),
        "event: message\ndata: {\"line\":\"&lt;b&gt;&amp;\"}\n\n\0\0\0"
    );
}
