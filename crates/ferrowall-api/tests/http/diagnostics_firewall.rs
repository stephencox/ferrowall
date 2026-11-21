//! Firewall: Diagnostics: States and Sessions (`Diagnostics/Api/FirewallController.php`),
//! against the stock API's sequence recorded on the throwaway VM (`diagnostics_firewall_`):
//! state searches (filtered to an address with no states, since the live table changes
//! between any two reads), pftop, a state kill, the rule ids and the state table's size.
//! The flushes and an unfiltered kill are never sent to the VM: they would cut the
//! recorder's own connection.

use serde_json::{json, Value};

use crate::lab::{lab_with, replay_masked, send, sign_in, Lab, ROOT_PASSWORD};

/// The state table's size moves with every connection; a text answer ends in the
/// newlines configd sends over its socket, which configctl's output (what the recorded
/// configd steps hold) leaves out; and a recorded answer's masked `<uuid>`, passed on, is
/// escaped as the session client gets it (a real uuid needs no escaping).
fn live(text: &str) -> String {
    let text = text.replace("&lt;uuid&gt;", "<uuid>");
    let size = regex::Regex::new(r#""current":"[0-9]+""#)
        .unwrap()
        .replace_all(&text, r#""current":"<n>""#)
        .into_owned();
    regex::Regex::new(r#"(\\n)+""#)
        .unwrap()
        .replace_all(&size, "\"")
        .into_owned()
}

async fn post(lab: &Lab, path: &str, body: &Value) -> Value {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        &format!("/api/diagnostics/firewall/{path}"),
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        &body.to_string(),
    )
    .await;
    serde_json::from_str(&answer.body).unwrap_or(Value::Null)
}

async fn get(lab: &Lab, path: &str) -> Value {
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        &format!("/api/diagnostics/firewall/{path}"),
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    serde_json::from_str(&answer.body).unwrap_or(Value::Null)
}

#[tokio::test]
async fn the_states_and_sessions_answer_like_php() {
    let lab = lab_with(&[]);
    // One parameter with a space, which a recorded configd step can't hold.
    lab.configd.answer(
        "filter list states 192.0.2.99 7 7  dst_addr desc",
        r#"{"details":[],"total_entries":0,"total":0}"#,
    );
    let states = |name: &str| name.starts_with("diagnostics_firewall_");
    assert_eq!(replay_masked(&lab, states, live).await, 16);
}

#[tokio::test]
async fn flush_and_unfiltered_kill_answer_as_the_php_source_says() {
    let lab = lab_with(&[]);
    lab.configd.answer("filter flush states", "OK");
    lab.configd.answer("filter flush sources", "OK");
    assert_eq!(
        post(&lab, "flush_states", &json!({})).await,
        json!({"result": "ok"})
    );
    assert_eq!(
        post(&lab, "flush_sources", &json!({})).await,
        json!({"result": "ok"})
    );
    assert_eq!(
        post(&lab, "kill_states", &json!({})).await,
        json!({"result": "failed"})
    );
    assert_eq!(
        post(&lab, "kill_states", &json!({"filter": "", "ruleid": ""})).await,
        json!({"result": "failed"})
    );
    for path in ["flush_states", "flush_sources", "kill_states"] {
        assert_eq!(
            get(&lab, path).await,
            json!({"result": "failed"}),
            "GET {path}"
        );
    }
    let sent: Vec<String> = lab
        .configd
        .sent()
        .into_iter()
        .filter(|e| e.starts_with("filter"))
        .collect();
    assert_eq!(sent, ["filter flush states", "filter flush sources"]);
}

#[tokio::test]
async fn a_states_filter_reaches_configd_sanitized() {
    let lab = lab_with(&[]);
    post(
        &lab,
        "query_states",
        &json!({"rowCount": "9999", "searchPhrase": "a'b<c>", "ruleid": "x;y$(z)"}),
    )
    .await;
    post(
        &lab,
        "kill_states",
        &json!({"filter": "192.0.2.1;rm -rf", "ruleid": "ab;cd"}),
    )
    .await;
    post(&lab, "del_state/ab%3Bcd/e$(f)", &json!({})).await;
    let sent: Vec<String> = lab
        .configd
        .sent()
        .into_iter()
        .filter(|e| e.starts_with("filter"))
        .collect();
    assert_eq!(
        sent,
        [
            "filter list states 'a&#039;b&lt;c&gt;' '9999' '0' 'xyz' ''",
            "filter kill states '192.0.2.1rm -rf' 'abcd'",
            "filter kill state 'ab3Bcd' 'ef'",
        ]
    );
}

#[tokio::test]
async fn a_states_read_without_configd_answers_as_php_does() {
    let lab = lab_with(&[]);
    lab.configd.handle(|event| {
        event
            .starts_with("filter")
            .then(|| "Execute error".to_string())
    });
    assert_eq!(
        post(&lab, "query_states", &json!({})).await,
        json!({"rows": [], "rowCount": 0, "total": 0, "current": 0})
    );
    assert_eq!(
        post(&lab, "query_pf_top", &json!({})).await,
        json!({"total": 0, "rowCount": 0, "current": 1, "rows": []})
    );
    assert_eq!(
        post(&lab, "kill_states", &json!({"filter": "192.0.2.1"})).await,
        json!({"result": "failed"})
    );
}

/// The sources (`src_addr`) of the rows a search answers.
fn sources(answer: &Value) -> Vec<String> {
    answer["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["src_addr"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn the_sessions_and_states_read_configds_rows_as_php_does() {
    let lab = lab_with(&[]);
    let session = |proto: &str, src: &str, dst: &str, rule: &str| {
        json!({"proto": proto, "dir": "in", "src_addr": src, "src_port": "1", "dst_addr": dst,
               "dst_port": "22", "gw_addr": null, "gw_port": null, "state": "ESTABLISHED",
               "age": 1, "expire": 2, "pkts": 3, "bytes": 4, "avg": 5, "rule": rule})
    };
    let top = json!({
        "details": [
            session("tcp", "192.0.2.5", "10.0.2.15", "2"),
            session("udp", "10.0.2.15", "198.51.100.7", "3"),
            session("tcp", "::5", "2001:db8::1", "9"),
            session("tcp", "::1", "2001:db8::2", "9"),
        ],
        "metadata": {"labels": {
            "2": {"rid": "aaaa", "descr": "Rule A"},
            "3": {"rid": "bbbb", "descr": "Rule B"},
        }},
    });
    let states = json!({"details": [
        {"id": "1/1", "iface": "vtnet0", "src_addr": "192.0.2.1"},
        {"id": "2/1", "iface": "lo0", "src_addr": "127.0.0.1"},
        {"id": "3/1", "iface": "vtnet9", "src_addr": "192.0.2.2"},
    ], "total_entries": 3, "total": 3});
    lab.configd.handle(move |event| {
        if event == "filter diag top" {
            Some(top.to_string())
        } else {
            event
                .starts_with("filter list states")
                .then(|| states.to_string())
        }
    });
    let search = |phrase: &str, rule: &str| json!({"current": 1, "rowCount": -1, "sort": {}, "searchPhrase": phrase, "ruleid": rule});
    // A network, an address (given /32), a word searched for, a rule's label.
    let answer = post(&lab, "query_pf_top", &search("192.0.2.0/24", "")).await;
    assert_eq!(sources(&answer), ["192.0.2.5"]);
    assert_eq!(answer["rows"][0]["label"], "aaaa");
    assert_eq!(answer["rows"][0]["descr"], "Rule A");
    let answer = post(&lab, "query_pf_top", &search("192.0.2.5", "")).await;
    assert_eq!(sources(&answer), ["192.0.2.5"]);
    let answer = post(&lab, "query_pf_top", &search("udp", "")).await;
    assert_eq!(sources(&answer), ["10.0.2.15"]);
    let answer = post(&lab, "query_pf_top", &search("", "bbbb")).await;
    assert_eq!(sources(&answer), ["10.0.2.15"]);
    // `::1` is given /32, as PHP's `strpos()` reads position 0 as none (upstream-php-bugs
    // #32): every address in ::/32 matches.
    let answer = post(&lab, "query_pf_top", &search("::1", "")).await;
    assert_eq!(sources(&answer), ["::5", "::1"]);

    // Each state's interface by its description, else its key; lo0's own description is
    // kept over "loopback"; a device not configured shows as itself.
    let answer = post(&lab, "query_states", &json!({"rowCount": "9999"})).await;
    let named: Vec<&str> = answer["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["interface"].as_str().unwrap())
        .collect();
    assert_eq!(named, ["lan", "Loopback", "vtnet9"]);
    assert_eq!(answer["total"], 3);
}
