//! Services: Router Advertisements (`Radvd/Api/SettingsController.php`: the base's actions
//! over `entries`; `ServiceController.php`: the service base over `radvd`, always enabled,
//! with its own `reconfigure`), against the stock API's sequence recorded on the throwaway VM
//! over the DHCP lab (`radvd_`), and the configd call reconfigure sends.

use serde_json::json;

use crate::lab::{lab_with, replay, send, sign_in, with_dhcp_lab, Lab, ROOT_PASSWORD};

fn radvd_lab() -> Lab {
    let lab = lab_with(&[]);
    with_dhcp_lab(&lab);
    lab
}

#[tokio::test]
async fn the_radvd_controllers_answer_like_php_in_sequence() {
    let lab = radvd_lab();
    assert_eq!(replay(&lab, |name| name.starts_with("radvd_")).await, 25);
}

pub(crate) async fn post(lab: &Lab, path: &str) -> serde_json::Value {
    post_body(lab, path, "{}").await
}

/// A POST of `body` as root, its answer decoded.
pub(crate) async fn post_body(lab: &Lab, path: &str, body: &str) -> serde_json::Value {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let answer = send(&lab.router, "POST", path, &headers, body).await;
    serde_json::from_str(&answer.body).unwrap()
}

#[tokio::test]
async fn reconfigure_sends_radvd_configure_whatever_it_answers() {
    let lab = radvd_lab();
    lab.configd.answer("radvd configure", "Execute error");
    let from = lab.configd.sent().len();
    assert_eq!(
        post(&lab, "/api/radvd/service/reconfigure").await,
        json!({"status": "ok"})
    );
    let sent: Vec<String> = lab.configd.sent().into_iter().skip(from).collect();
    assert_eq!(sent, ["radvd configure"]);
}

/// `setEntryAction($uuid)` and `delEntryAction($uuid)` (and the relay's own) take a required
/// `$uuid`: without one PHP has no action to call, a 404, and nothing is saved.
#[tokio::test]
async fn sets_and_deletes_without_a_uuid_are_not_found() {
    let lab = radvd_lab();
    let before = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    for path in [
        "/api/radvd/settings/set_entry",
        "/api/radvd/settings/del_entry",
        "/api/radvd/settings/toggle_entry",
        "/api/dhcrelay/settings/set_relay",
        "/api/dhcrelay/settings/del_relay",
        "/api/dhcrelay/settings/toggle_relay",
        "/api/dhcrelay/settings/set_dest",
        "/api/dhcrelay/settings/del_dest",
    ] {
        let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
        let headers = [
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".to_string()),
        ];
        let body = r#"{"entries":{"interface":"lan"},"relay":{"interface":"lan"},"destination":{"name":"x","server":"192.0.2.9"}}"#;
        let answer = send(&lab.router, "POST", path, &headers, body).await;
        assert_eq!(answer.status, 404, "{path}: {}", answer.body);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&answer.body).unwrap(),
            json!({"errorMessage": "Endpoint not found"}),
            "{path}"
        );
    }
    let after = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    assert_eq!(before, after);
}
