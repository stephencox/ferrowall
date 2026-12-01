//! VPN: IPsec: Tunnels, the legacy phase 1 and 2 entries (`IPsec/Api/TunnelController.php`)
//! and their apply (`IPsec/Api/LegacySubsystemController.php`), against the stock API's
//! sequence recorded on the throwaway VM (`ipsec_tunnel_`) from the IPsec lab: the
//! searches, toggles and deletes by ikeid and position, IPsec's switch, the dirty marker
//! and its apply.

use crate::lab::{lab_with, replay, send, sign_in, with_ipsec_lab, Lab, ROOT_PASSWORD};

fn tunnel_lab() -> Lab {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    lab.configd.answer("ipsec reload", "OK");
    lab
}

#[tokio::test]
async fn the_tunnel_controller_answers_like_php_in_sequence() {
    let lab = tunnel_lab();
    let tunnel = |name: &str| name.starts_with("ipsec_tunnel_");
    assert_eq!(replay(&lab, tunnel).await, 30);
}

async fn call(lab: &Lab, method: &str, path: &str) -> serde_json::Value {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let answer = send(&lab.router, method, path, &headers, "{}").await;
    serde_json::from_str(&answer.body).unwrap()
}

/// Each `<phase1>`'s `disabled`, in order.
fn phase1_disabled(lab: &Lab) -> Vec<String> {
    let config = ferrowall_model::Config::open(&lab.dir.path().join("config.xml")).unwrap();
    config
        .document
        .root
        .child("ipsec")
        .unwrap()
        .children_named("phase1")
        .map(|phase1| {
            phase1
                .child("disabled")
                .map(ferrowall_model::Element::text)
                .unwrap_or_default()
        })
        .collect()
}

/// Review Focus 4: an ikeid read as PHP's `intval()` reads it; a seqid kept only when
/// `(string)intval($seqid) == $seqid` (PHP's loose comparison, so "1.0" is 1) and there;
/// a GET changes nothing.
#[tokio::test]
async fn legacy_ids_answer_as_php_does() {
    let lab = tunnel_lab();
    assert_eq!(phase1_disabled(&lab), ["1", ""]);
    let answer = call(&lab, "GET", "/api/ipsec/tunnel/toggle_phase1/1").await;
    assert_eq!(answer, serde_json::json!({"status": "failed"}));
    assert_eq!(phase1_disabled(&lab), ["1", ""]);
    // "1abc" is ikeid 1 to intval(), "1e1" ikeid 10: no such phase 1.
    let answer = call(&lab, "POST", "/api/ipsec/tunnel/toggle_phase1/1e1").await;
    assert_eq!(answer, serde_json::json!({"status": "not_found"}));
    let answer = call(&lab, "POST", "/api/ipsec/tunnel/del_phase1/1e1").await;
    assert_eq!(
        answer,
        serde_json::json!({"status": "ok", "phase1count": 0, "phase2count": 0})
    );
    assert_eq!(phase1_disabled(&lab), ["1", ""]);
    let answer = call(&lab, "POST", "/api/ipsec/tunnel/toggle_phase1/1abc/1").await;
    assert_eq!(answer, serde_json::json!({"status": "ok", "disabled": "0"}));
    assert_eq!(phase1_disabled(&lab), ["", ""]);
    // "2;x" is ikeid 2 to intval(): phase 1 #2 disabled.
    let answer = call(&lab, "POST", "/api/ipsec/tunnel/toggle_phase1/2;x").await;
    assert_eq!(answer, serde_json::json!({"status": "ok", "disabled": "1"}));
    assert_eq!(phase1_disabled(&lab), ["", "1"]);
    // `(string)intval($seqid) == $seqid`: not "0x1", "1abc" or one past the end...
    for seqid in ["0x1", "1abc", "99"] {
        let answer = call(
            &lab,
            "POST",
            &format!("/api/ipsec/tunnel/del_phase2/{seqid}"),
        )
        .await;
        assert_eq!(
            answer,
            serde_json::json!({"status": "not_found"}),
            "{seqid}"
        );
    }
    // ...but "1.0" compares equal to "1", as numeric strings do: phase 2 #1 goes.
    let answer = call(&lab, "POST", "/api/ipsec/tunnel/del_phase2/1.0").await;
    assert_eq!(answer, serde_json::json!({"status": "ok"}));
    let answer = call(&lab, "POST", "/api/ipsec/tunnel/del_phase1/abc").await;
    // intval("abc") is 0: no phase 1 has ikeid 0.
    assert_eq!(
        answer,
        serde_json::json!({"status": "ok", "phase1count": 0, "phase2count": 0})
    );
}
