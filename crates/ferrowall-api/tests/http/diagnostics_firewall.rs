//! Firewall: Diagnostics: States and Sessions (`Diagnostics/Api/FirewallController.php`),
//! against the stock API's sequence recorded on the throwaway VM (`diagnostics_firewall_`):
//! state searches (filtered to an address with no states, since the live table changes
//! between any two reads), pftop, a state kill, the rule ids and the state table's size.
//! The flushes and an unfiltered kill are never sent to the VM: they would cut the
//! recorder's own connection.

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::Request;
use serde_json::{json, Value};

use crate::lab::{lab_with, replay, replay_masked, send, sign_in, Lab, ROOT_PASSWORD};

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
    let states = |name: &str| {
        name.starts_with("diagnostics_firewall_")
            && !name.starts_with("diagnostics_firewall_log_")
            && !name.starts_with("diagnostics_firewall_info_")
    };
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

#[tokio::test]
async fn an_action_php_answers_null_sends_an_empty_body() {
    // `queryPfTopAction()` has no answer but for a POST: PHP's null, sent as nothing.
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        "/api/diagnostics/firewall/query_pf_top",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    assert_eq!((answer.status, answer.body.as_str()), (200, ""));
}

/// pf's live counters (packets, searches, references) and times, which move between any
/// two reads; every digit run, as a rule's last active time lands in keys too
/// (upstream-php-bugs #33).
fn counters(text: &str) -> String {
    regex::Regex::new("[0-9]+")
        .unwrap()
        .replace_all(text, "<n>")
        .into_owned()
}

/// A recorded answer's masked `<uuid>`, passed on by ferrowall, is escaped as the session
/// client gets it (a real uuid needs no escaping).
fn unescaped(text: &str) -> String {
    text.replace("&lt;uuid&gt;", "<uuid>")
}

/// A streamed answer's end: configctl's output (what the recorded steps hold) ends in one
/// more newline than configd's socket sends before its end-of-stream marker.
fn stream_end(text: &str) -> String {
    regex::Regex::new("\n+\x00\x00\x00$")
        .unwrap()
        .replace(&unescaped(text), "\x00\x00\x00")
        .into_owned()
}

fn named(prefix: &'static str) -> impl Fn(&str) -> bool {
    move |name: &str| name.starts_with(prefix)
}

#[tokio::test]
async fn the_statistics_and_log_answer_like_php() {
    // The log as read after the guest's three blocked connections to 192.0.2.99, each
    // section of `filter diag info`, and the Live View's filter choices.
    let lab = lab_with(&[]);
    assert_eq!(
        replay_masked(&lab, named("diagnostics_firewall_log_read"), unescaped).await,
        4
    );
    assert_eq!(
        replay(&lab, named("diagnostics_firewall_log_filters")).await,
        1
    );
    assert_eq!(
        replay_masked(&lab, named("diagnostics_firewall_info_"), |text| {
            counters(&unescaped(text))
        })
        .await,
        7
    );
}

#[tokio::test]
async fn the_overview_counts_as_php_counts() {
    let lab = lab_with(&[]);
    assert_eq!(
        replay_masked(&lab, named("diagnostics_firewall_log_stats"), unescaped).await,
        8
    );
}

#[tokio::test]
async fn the_firewall_log_scopes_answer_like_php() {
    // General (`firewall`) and Plain View (`filter`): the Log Files pages' search and
    // download, over the same configd actions as System's logs.
    let lab = lab_with(&[]);
    assert_eq!(
        replay_masked(&lab, named("diagnostics_firewall_log_scope"), stream_end).await,
        3
    );
}

#[tokio::test]
async fn the_live_views_templates_and_lookups_answer_like_php() {
    // The Live View's filter templates (Diagnostics/Lvtemplate), and its hostname lookups
    // (`gethostbyaddr()`, here a getent that knows 127.0.0.1 only).
    let lab = lab_with(&[]);
    assert_eq!(
        replay(&lab, named("diagnostics_firewall_log_template")).await,
        8
    );
    assert_eq!(
        replay(&lab, named("diagnostics_firewall_log_reverse")).await,
        4
    );
}

#[tokio::test]
async fn the_log_stream_relays_configd_as_sse() {
    let lab = lab_with(&[]);
    lab.configd.answer(
        "filter stream log",
        "event: message\ndata: {\"label\":\"<b>\"}\n\n",
    );
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let request = Request::builder()
        .method("GET")
        .uri("/api/diagnostics/firewall/stream_log")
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
    assert_eq!(headers["content-type"], "text/event-stream;charset=UTF-8");
    assert_eq!(headers["cache-control"], "no-cache");
    let body = response.into_body().collect().await.unwrap().to_bytes();
    // A browser gets each line escaped (`htmlspecialchars($line, ENT_NOQUOTES)`), configd's
    // end-of-stream marker passed on as PHP passes it.
    assert_eq!(
        String::from_utf8(body.to_vec()).unwrap(),
        "event: message\ndata: {\"label\":\"&lt;b&gt;\"}\n\n\0\0\0"
    );
    assert!(lab
        .configd
        .sent()
        .contains(&"filter stream log".to_string()));
}

/// GET `path` (with its query) as root, the answer's body as JSON.
async fn get_api(lab: &Lab, path: &str) -> Value {
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        path,
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    serde_json::from_str(&answer.body).unwrap_or(Value::Null)
}

#[tokio::test]
async fn the_live_views_filter_choices_leave_out_groups_and_openvpn_in_natural_order() {
    let lab = lab_with(&[]);
    let path = lab.dir.path().join("config.xml");
    let config = std::fs::read_to_string(&path).unwrap();
    let extra = "<interfaces>\
        <opt1><if>vtnet1</if><descr>opt10</descr></opt1>\
        <opt2><if>vtnet2</if><descr>OPT9</descr></opt2>\
        <grp><type>group</type><if>lab_group</if><descr>Group</descr></grp>\
        <ovpn><if>openvpn</if><descr>VPN</descr></ovpn>";
    std::fs::write(&path, config.replacen("<interfaces>", extra, 1)).unwrap();
    let answer = get_api(&lab, "/api/diagnostics/firewall/log_filters").await;
    assert_eq!(
        answer["interface_name"],
        json!(["lan", "Loopback", "OPT9", "opt10"])
    );
}

#[tokio::test]
async fn the_overview_counts_leave_out_entries_without_the_field() {
    // `isset($record[$group_by])`: a field that is null, or not there, isn't counted; the
    // rest of the ten most as "other" counts every entry read.
    let lab = lab_with(&[]);
    // The null first, where it would be counted among the ten were it counted.
    let mut records = vec![json!({"dst": null}), json!({"src": "x"})];
    records.extend((0..12).map(|at| json!({"dst": format!("192.0.2.{at}")})));
    records.push(json!({"dst": "192.0.2.0"}));
    let log = Value::Array(records).to_string();
    lab.configd
        .handle(move |event| event.starts_with("filter read log").then(|| log.clone()));
    let answer = get_api(&lab, "/api/diagnostics/firewall/stats?group_by=dst").await;
    let rows = answer.as_array().unwrap();
    assert_eq!(rows.len(), 11);
    assert_eq!(rows[0], json!({"label": "192.0.2.0", "value": 2}));
    assert_eq!(rows[1], json!({"label": "192.0.2.1", "value": 1}));
    assert_eq!(rows[10], json!({"label": "other", "value": 15 - 11}));
}
