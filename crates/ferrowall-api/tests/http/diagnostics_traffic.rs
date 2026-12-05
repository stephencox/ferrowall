//! Reporting: Traffic (`Diagnostics/Api/TrafficController.php`), against the stock API's
//! answers recorded on the golden box (`diagnostics_traffic_`): the interface counters, the
//! top hosts by interface, an unknown and an absent interface, a stream poll that isn't a
//! number, and a user without the privilege. configd's answer before each call is PHP's
//! own; counters that moved since are masked, and so are the hosts iftop saw, which differ
//! from run to run.

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::Request;

use crate::lab::{lab_with, live_numbers, replay_masked, sign_in, ROOT_PASSWORD};

/// Each interface's `records` emptied: which hosts iftop saw in its two seconds moves.
fn without_hosts(text: &str) -> String {
    let Ok(serde_json::Value::Object(mut answer)) = serde_json::from_str(text) else {
        return text.to_string();
    };
    for entry in answer.values_mut() {
        if let Some(records) = entry.get_mut("records") {
            *records = serde_json::json!([]);
        }
    }
    serde_json::Value::Object(answer).to_string()
}

#[tokio::test]
async fn traffic_answers_like_php() {
    let lab = lab_with(&[]);
    let cases = |name: &str| name.starts_with("diagnostics_traffic_");
    let mask = |text: &str| live_numbers(&without_hosts(text));
    assert_eq!(replay_masked(&lab, cases, mask).await, 7);
}

async fn get(lab: &crate::lab::Lab, path: &str) -> String {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
    ];
    crate::lab::send(&lab.router, "GET", path, &headers, "")
        .await
        .body
}

#[tokio::test]
async fn top_maps_devices_back_to_interface_names() {
    let lab = lab_with(&[]);
    lab.configd.answer(
        "interface show top 'vtnet0'",
        r#"{"vtnet0": {"records": [{"address": "192.0.2.1"}]}, "vtnet9": {"records": []}}"#,
    );
    assert_eq!(
        get(&lab, "/api/diagnostics/traffic/top/lan").await,
        r#"{"lan":{"records":[{"address":"192.0.2.1"}]}}"#
    );
    lab.configd
        .answer("interface show top 'vtnet0'", "nonsense");
    assert_eq!(get(&lab, "/api/diagnostics/traffic/top/lan").await, "[]");
}

/// The stream as a browser would open it: its headers and body.
async fn streamed(lab: &crate::lab::Lab, path: &str) -> (hyper::HeaderMap, String) {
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
    assert_eq!(response.status(), 200);
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (headers, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn the_stream_relays_configd_as_events() {
    let lab = lab_with(&[]);
    let event = "event: message\ndata: {\"time\":1}\n\n";
    lab.configd.answer("interface stream traffic '2'", event);
    lab.configd.answer("interface stream traffic '1'", event);
    let (headers, body) = streamed(&lab, "/api/diagnostics/traffic/stream/2").await;
    assert_eq!(headers["content-type"], "text/event-stream;charset=UTF-8");
    assert_eq!(headers["cache-control"], "no-cache");
    assert!(body.starts_with(event));
    let (_, body) = streamed(&lab, "/api/diagnostics/traffic/stream").await;
    assert!(body.starts_with(event));
    let sent = lab.configd.sent();
    assert!(sent.contains(&"interface stream traffic '2'".to_string()));
    assert!(sent.contains(&"interface stream traffic '1'".to_string()));
}
