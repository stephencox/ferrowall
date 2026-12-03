//! VPN: IPsec: the service (`IPsec/Api/ServiceController.php`, the service base over
//! `ipsec`), against the stock API's sequence recorded on the throwaway VM (`ipsec_service_`)
//! from the IPsec lab: status running, stopped and disabled, start, stop, restart, and
//! reconfigure with IPsec on and off; and the configd calls each reconfigure sends, in
//! `ApiMutableServiceControllerBase::reconfigureAction()`'s order.

use crate::lab::{lab_with, replay, send, sign_in, with_ipsec_lab, Lab, ROOT_PASSWORD};

/// The lab, configd answering the service's commands and the template reload as on the VM.
fn service_lab() -> Lab {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    for action in [
        "template reload 'OPNsense/IPsec'",
        "'ipsec' start",
        "'ipsec' stop",
        "'ipsec' restart",
        "'ipsec' reload",
        "interface invoke registration",
        "filter reload skip_alias",
    ] {
        lab.configd.answer(action, "OK");
    }
    lab
}

#[tokio::test]
async fn the_ipsec_service_answers_like_php_in_sequence() {
    let lab = service_lab();
    let service = |name: &str| name.starts_with("ipsec_service_");
    assert_eq!(replay(&lab, service).await, 12);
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

/// What configd was sent after `from`, the service's own calls only.
fn sent_after(lab: &Lab, from: usize) -> Vec<String> {
    lab.configd
        .sent()
        .into_iter()
        .skip(from)
        .filter(|action| !action.starts_with("ferrowall ") && !action.starts_with("ipsec list"))
        .collect()
}

#[tokio::test]
async fn reconfigure_sends_phps_configd_calls_in_order() {
    let lab = service_lab();
    lab.configd
        .answer("'ipsec' status", "strongswan is running as pid 7.");
    let from = lab.configd.sent().len();
    let answer = post(&lab, "/api/ipsec/service/reconfigure").await;
    assert_eq!(answer, serde_json::json!({"status": "ok"}));
    assert_eq!(
        sent_after(&lab, from),
        [
            "interface invoke registration",
            "!interface list assign-opts",
            "filter reload skip_alias",
            "template reload 'OPNsense/IPsec'",
            "'ipsec' status",
            "'ipsec' reload",
        ]
    );
    // Stopped: started instead of reloaded.
    lab.configd
        .answer("'ipsec' status", "strongswan is not running.");
    let from = lab.configd.sent().len();
    post(&lab, "/api/ipsec/service/reconfigure").await;
    assert_eq!(sent_after(&lab, from).last().unwrap(), "'ipsec' start");
    // Disabled: stopped first, and nothing started.
    post(&lab, "/api/ipsec/connections/toggle/0").await;
    let from = lab.configd.sent().len();
    post(&lab, "/api/ipsec/service/reconfigure").await;
    assert_eq!(
        sent_after(&lab, from),
        [
            "'ipsec' stop",
            "interface invoke registration",
            "!interface list assign-opts",
            "filter reload skip_alias",
            "template reload 'OPNsense/IPsec'",
        ]
    );
}
