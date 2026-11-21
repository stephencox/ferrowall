//! A configd step that fails (configd answers `Execute error`, times out or isn't there),
//! as Firewall part 1's controllers meet it: `Backend::configdRun()` answers `''` then, never
//! throws, so PHP carries on with the next step and answers as for an empty answer.

use serde_json::{json, Value};

use crate::lab::{lab_with, send, sign_in, with_firewall_lab, Lab, ROOT_PASSWORD};

/// The firewall lab, configd failing the steps named and answering the rest OK.
fn failing(steps: &'static [&'static str]) -> Lab {
    let lab = lab_with(&[]);
    with_firewall_lab(&lab);
    lab.configd.handle(move |event| {
        if steps.iter().any(|step| event.starts_with(step)) {
            Some("Execute error".to_string())
        } else if event.starts_with("filter refresh_aliases") {
            Some("{}".to_string())
        } else if ["filter", "template", "cron", "interface"]
            .iter()
            .any(|start| event.starts_with(start))
        {
            Some("OK".to_string())
        } else {
            None
        }
    });
    lab
}

async fn call(lab: &Lab, method: &str, path: &str, body: &Value) -> (u16, String) {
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
        &body.to_string(),
    )
    .await;
    (answer.status, answer.body)
}

fn json_of(answer: &(u16, String)) -> (u16, Value) {
    (
        answer.0,
        serde_json::from_str(&answer.1).unwrap_or(Value::Null),
    )
}

fn sent(lab: &Lab, start: &str) -> bool {
    lab.configd
        .sent()
        .iter()
        .any(|event| event.starts_with(start))
}

#[tokio::test]
async fn a_table_add_after_a_failed_template_reload_still_reaches_pf() {
    let lab = failing(&["template reload"]);
    let answer = call(
        &lab,
        "POST",
        "/api/firewall/alias_util/add/lab_hosts",
        &json!({"address": "192.0.2.50"}),
    )
    .await;
    assert_eq!(json_of(&answer), (200, json!({"status": "done"})));
    assert!(sent(&lab, "filter add table 'lab_hosts' '192.0.2.50'"));
    let config = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    assert!(config.contains("192.0.2.50"));
}

#[tokio::test]
async fn an_alias_apply_carries_on_past_a_failed_step() {
    let lab = failing(&["filter reload skip_alias", "template reload"]);
    let answer = call(&lab, "POST", "/api/firewall/alias/reconfigure", &json!({})).await;
    assert_eq!(json_of(&answer), (200, json!({"status": "ok"})));
    assert!(sent(&lab, "filter refresh_aliases"));
    // Detached, as configdRun("cron restart", true) starts it.
    assert!(sent(&lab, "&cron restart"));
}

#[tokio::test]
async fn a_group_apply_carries_on_past_a_failed_registration() {
    let lab = failing(&["interface invoke registration"]);
    let answer = call(&lab, "POST", "/api/firewall/group/reconfigure", &json!({})).await;
    assert_eq!(json_of(&answer), (200, json!({"status": "ok"})));
    assert!(sent(&lab, "filter reload skip_alias"));
}

#[tokio::test]
async fn the_tables_read_without_configd_answer_as_php_does() {
    let lab = failing(&[
        "filter list",
        "filter delete table",
        "filter diag table_size",
    ]);
    // json_decode('') is null: nothing; a table's entries: none; a flush: done.
    assert_eq!(
        call(&lab, "GET", "/api/firewall/alias_util/aliases", &json!({})).await,
        (200, String::new())
    );
    assert_eq!(
        json_of(
            &call(
                &lab,
                "POST",
                "/api/firewall/alias_util/list/lab_hosts",
                &json!({})
            )
            .await
        ),
        (
            200,
            json!({"rows": [], "rowCount": 0, "total": 0, "current": 1})
        )
    );
    assert_eq!(
        json_of(
            &call(
                &lab,
                "POST",
                "/api/firewall/alias_util/flush/lab_hosts",
                &json!({})
            )
            .await
        ),
        (200, json!({"status": "done"}))
    );
    assert_eq!(
        call(
            &lab,
            "GET",
            "/api/firewall/alias/get_table_size",
            &json!({})
        )
        .await,
        (200, String::new())
    );
}
