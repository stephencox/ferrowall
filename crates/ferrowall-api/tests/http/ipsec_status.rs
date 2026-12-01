//! VPN: IPsec: Status Overview, Lease Status, SAD and SPD (`IPsec/Api/SessionsController`,
//! `LeasesController`, `SadController`, `SpdController`), against the stock API's sequence
//! recorded on the throwaway VM (`ipsec_status_`) from the IPsec lab: first as the box is
//! (IKE SAs without child SAs, no SAs in the kernel), then with the kernel's two lab SAs and
//! the child SAs and leases one box can't make of its own (`ipsec_seed.sh status`); the
//! searches by connection, pool and phrase, connect, disconnect and the deletes.

use crate::lab::{
    ipsec_secrets, lab_with, replay_guided, send, sign_in, with_ipsec_lab, Lab, ROOT_PASSWORD,
};

/// `ipsec_secrets()`, and what setkey prints anew each time it runs: its own pid and the
/// SAs' current times.
fn masked(text: &str) -> String {
    let live = regex::Regex::new(r#""(pid|addtime_current|addtime_diff|sadb_seq)":("[^"]*"|\d+)"#)
        .unwrap();
    live.replace_all(&ipsec_secrets(text), "\"$1\":\"<live>\"")
        .into_owned()
}

fn status_lab() -> Lab {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    for action in [
        "ipsec connect '55fc29b4-0d41-4a23-baf4-8effcec5ca38'",
        "ipsec disconnect 'x'\\'';y z'",
    ] {
        lab.configd.answer(action, "");
    }
    // The scripts' answers, as the recordings show them (the controllers add `result`).
    for action in [
        "ipsec saddelete 'nonexistent'",
        "ipsec spddelete 'nonexistent'",
    ] {
        lab.configd
            .answer(action, r#"{"status":"not_found","items":[]}"#);
    }
    lab
}

#[tokio::test]
async fn the_status_controllers_answer_like_php_in_sequence() {
    let lab = status_lab();
    let status = |name: &str| name.starts_with("ipsec_status_");
    // The guest steps change what configd answers; the recorded answers follow them.
    assert_eq!(replay_guided(&lab, status, masked, |_| {}).await, 25);
}

async fn call(lab: &Lab, method: &str, path: &str, body: &str) -> serde_json::Value {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let answer = send(&lab.router, method, path, &headers, body).await;
    serde_json::from_str(&answer.body).unwrap()
}

/// Review Focus 5: with configd answering nothing for each list, every search is empty and
/// the pools are `{"pools": []}`, as `json_decode('')` and PHP's `!empty()` make them.
#[tokio::test]
async fn status_without_sas_answers_as_php_does() {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    for action in [
        "ipsec list status",
        "ipsec list leases",
        "ipsec list sad",
        "ipsec list spd",
    ] {
        lab.configd.answer(action, "");
    }
    let empty = serde_json::json!({"total": 0, "rowCount": 0, "current": 1, "rows": []});
    let search = r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":""}"#;
    for path in [
        "/api/ipsec/sessions/search_phase1",
        "/api/ipsec/sessions/search_phase2",
        "/api/ipsec/leases/search",
        "/api/ipsec/sad/search",
        "/api/ipsec/spd/search",
    ] {
        assert_eq!(call(&lab, "POST", path, search).await, empty, "{path}");
    }
    assert_eq!(
        call(&lab, "GET", "/api/ipsec/leases/pools", "").await,
        serde_json::json!({"pools": []})
    );
}

/// Review Focus 4: an id reaches configd as one quoted parameter; a GET sends nothing.
#[tokio::test]
async fn hostile_status_ids_reach_configd_quoted() {
    let lab = status_lab();
    for (path, action) in [
        ("sessions/connect/a;b'c", "ipsec connect 'a;b'\\''c'"),
        // PHP's router doesn't decode the path (`_url` is the path as sent): neither does
        // ferrowall's (seen in configd's log on 26.7: "IPsec disconnect a%20b%3Bc%2Fd%25e").
        (
            "sessions/disconnect/a%20b%3Bc",
            "ipsec disconnect 'a%20b%3Bc'",
        ),
        ("sad/delete/x'$(id)", "ipsec saddelete 'x'\\''$(id)'"),
        ("spd/delete/..;x", "ipsec spddelete '..;x'"),
    ] {
        lab.configd.answer(action, "{}");
        let from = lab.configd.sent().len();
        call(&lab, "POST", &format!("/api/ipsec/{path}"), "{}").await;
        let sent: Vec<String> = lab.configd.sent().into_iter().skip(from).collect();
        assert_eq!(sent, [action], "{path}");
        let from = lab.configd.sent().len();
        call(&lab, "GET", &format!("/api/ipsec/{path}"), "").await;
        assert!(lab.configd.sent().len() == from, "{path}: GET");
    }
}
