//! Services: Unbound DNS's service (`Unbound/Api/ServiceController.php`: the service base over
//! `unbound`, enabled by `general.enabled`, with `dnsbl` and `reconfigure_general`), against
//! the stock API's sequence recorded on the throwaway VM (`unbound_service_`), and the
//! configd calls each sends, in PHP's order.

use serde_json::json;

use crate::lab::{lab_with, replay, send, sign_in, with_unbound_lab, Lab, ROOT_PASSWORD};

fn service_lab() -> Lab {
    let lab = lab_with(&[]);
    with_unbound_lab(&lab);
    lab
}

#[tokio::test]
async fn the_service_controller_answers_like_php_in_sequence() {
    let lab = service_lab();
    let service = |name: &str| name.starts_with("unbound_service_");
    assert_eq!(replay(&lab, service).await, 9);
}

async fn post(lab: &Lab, path: &str) -> serde_json::Value {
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
async fn dnsbl_and_reconfigure_general_send_phps_configd_calls_in_order() {
    let lab = service_lab();
    lab.configd
        .answer("'unbound' status", "unbound is running as pid 1.");
    lab.configd.answer("'unbound' reload", "OK");
    lab.configd.answer("unbound dnsbl", "OK\n\n");
    let from = lab.configd.sent().len();
    assert_eq!(
        post(&lab, "/api/unbound/service/dnsbl").await,
        json!({"status": "OK\n\n"})
    );
    assert_eq!(
        post(&lab, "/api/unbound/service/reconfigure_general").await,
        json!({"status": "ok"})
    );
    let sent: Vec<String> = lab.configd.sent().into_iter().skip(from).collect();
    assert_eq!(
        sent,
        [
            "template reload OPNsense/Unbound/*",
            "unbound dnsbl",
            "dns reload",
            // reconfigureForceRestart() is the base's own: true.
            "'unbound' stop",
            "'unbound' start",
            "dhcpd restart",
        ]
    );
}
