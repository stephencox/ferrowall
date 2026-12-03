//! VPN: WireGuard: the service (`Wireguard/Api/ServiceController.php`: the service base over
//! `wireguard`, enabled by `enabled`, with its own `reconfigure`), against the stock API's
//! sequence recorded on the throwaway VM (`wireguard_service_`): status (configd has no
//! `wireguard status`), reconfigure, restart, and GETs of each; and the configd calls
//! reconfigure sends, in PHP's order, whether WireGuard is on or off.

use serde_json::json;

use crate::lab::{lab_with, replay, send, sign_in, with_wireguard_lab, Lab, ROOT_PASSWORD};

fn service_lab() -> Lab {
    let lab = lab_with(&[]);
    with_wireguard_lab(&lab);
    lab
}

#[tokio::test]
async fn the_wireguard_service_answers_like_php_in_sequence() {
    let lab = service_lab();
    let service = |name: &str| name.starts_with("wireguard_service_");
    assert_eq!(replay(&lab, service).await, 5);
}

async fn post(lab: &Lab, path: &str, body: &str) -> serde_json::Value {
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
async fn reconfigure_sends_phps_configd_calls_in_order() {
    let lab = service_lab();
    for enabled in ["1", "0"] {
        let body = json!({"general": {"enabled": enabled}}).to_string();
        post(&lab, "/api/wireguard/general/set", &body).await;
        let from = lab.configd.sent().len();
        let answer = post(&lab, "/api/wireguard/service/reconfigure", "{}").await;
        assert_eq!(answer, json!({"result": "ok"}));
        let sent: Vec<String> = lab.configd.sent().into_iter().skip(from).collect();
        assert_eq!(
            sent,
            [
                // 26.7.10's runInterfaceRegistration()
                "interface invoke registration",
                "!interface list assign-opts",
                "template reload 'OPNsense/Wireguard'",
                "wireguard configure",
            ],
            "enabled {enabled}"
        );
    }
}
