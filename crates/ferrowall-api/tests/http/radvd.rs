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
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let answer = send(&lab.router, "POST", path, &headers, "{}").await;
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
