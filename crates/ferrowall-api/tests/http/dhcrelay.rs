//! Services: DHCP relay (`DHCRelay/Api/SettingsController.php`: the relays, each with its
//! status from `service list dhcrelay`, and the destinations, deletes refused while in use;
//! `ServiceController.php`: only `reconfigure`), against the stock API's sequence recorded on
//! the throwaway VM over the DHCP lab (`dhcrelay_`), and the configd call reconfigure sends.

use serde_json::json;

use crate::lab::{lab_with, replay, send, sign_in, with_dhcp_lab, Lab, ROOT_PASSWORD};
use crate::radvd::post;

fn relay_lab() -> Lab {
    let lab = lab_with(&[]);
    with_dhcp_lab(&lab);
    lab
}

#[tokio::test]
async fn the_relay_controllers_answer_like_php_in_sequence() {
    let lab = relay_lab();
    assert_eq!(replay(&lab, |name| name.starts_with("dhcrelay_")).await, 23);
}

#[tokio::test]
async fn reconfigure_sends_dhcrelay_configure_whatever_it_answers() {
    let lab = relay_lab();
    lab.configd.answer("dhcrelay configure", "Execute error");
    let from = lab.configd.sent().len();
    assert_eq!(
        post(&lab, "/api/dhcrelay/service/reconfigure").await,
        json!({"status": "ok"})
    );
    let sent: Vec<String> = lab.configd.sent().into_iter().skip(from).collect();
    assert_eq!(sent, ["dhcrelay configure"]);
}

/// `service list` answering nothing PHP can iterate: foreach warns (outside OPNsense's
/// error_reporting, so no exception) and every row is grey.
#[tokio::test]
async fn a_relay_search_without_service_list_answers_as_php_does() {
    let lab = relay_lab();
    lab.configd.answer("service list 'dhcrelay'", "");
    assert_eq!(relay_statuses(&lab).await, ["grey", "grey"]);
}

/// A service without a status is green (strpos(null) is false); one that is plain text is a
/// TypeError in PHP (an offset read on a string): a 500.
#[tokio::test]
async fn odd_service_list_entries_answer_as_php_does() {
    let lab = relay_lab();
    lab.configd.answer(
        "service list 'dhcrelay'",
        r#"[{"id": "178f70ba-2fc6-45db-979f-c8f79b72a13c"}, 5, null]"#,
    );
    assert_eq!(relay_statuses(&lab).await, ["grey", "green"]);
    lab.configd
        .answer("service list 'dhcrelay'", r#"["dhcrelay"]"#);
    let answer = search(&lab).await;
    assert_eq!(answer.status, 500);
}

async fn search(lab: &Lab) -> crate::lab::Answer {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    send(
        &lab.router,
        "POST",
        "/api/dhcrelay/settings/search_relay",
        &headers,
        r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":""}"#,
    )
    .await
}

/// Each row's status, in the search's order (opt1's relay, then opt2's).
async fn relay_statuses(lab: &Lab) -> Vec<String> {
    let answer = search(lab).await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    let body: serde_json::Value = serde_json::from_str(&answer.body).unwrap();
    body["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["status"].as_str().unwrap().to_string())
        .collect()
}
