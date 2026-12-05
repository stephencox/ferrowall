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

/// `service list` answering nothing PHP can iterate: a warning, which api.php makes a 500.
#[tokio::test]
async fn a_relay_search_without_service_list_answers_as_php_does() {
    let lab = relay_lab();
    lab.configd.answer("service list 'dhcrelay'", "");
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let answer = send(
        &lab.router,
        "POST",
        "/api/dhcrelay/settings/search_relay",
        &headers,
        r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":""}"#,
    )
    .await;
    // api.php turns PHP's warning for foreach over json_decode('') (null) into an
    // ErrorException: a 500.
    assert_eq!(answer.status, 500);
    let body: serde_json::Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"errorMessage": "Unexpected error, check log for details"})
    );
}
