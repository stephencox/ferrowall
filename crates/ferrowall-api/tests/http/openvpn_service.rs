//! VPN: OpenVPN: Connection Status (`OpenVPN/Api/ServiceController.php`), against the stock
//! API's sequence recorded on the throwaway VM (`openvpn_status_`) with the lab running:
//! lab_server with lab_client's session, its routes, the type filter, kills by common name,
//! the service calls, everything stopped, then legacy sections beside the instances.

use crate::lab::{
    lab_with, recording, replay_guided, send, sign_in, with_openvpn_lab, Lab, ROOT_PASSWORD,
};
use serde_json::{json, Value};

const SERVER: &str = "1045a0a2-1d84-4a58-a4be-97be7479ce9f";

/// The sections the `openvpn_status_legacy` step puts in place of `<openvpn/>`.
const LEGACY: &str = "<openvpn><openvpn-server><vpnid>7</vpnid><description>legacy server</description></openvpn-server><openvpn-server><vpnid>9</vpnid><disable>1</disable></openvpn-server><openvpn-client><vpnid>8</vpnid><description>legacy client</description><disable>1</disable></openvpn-client></openvpn>";

fn install_legacy(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    let section = ferrowall_model::Document::parse(LEGACY).unwrap().root;
    let slot = config
        .document
        .root
        .children
        .iter_mut()
        .find(|node| matches!(node, ferrowall_model::Node::Element(e) if e.name == "openvpn"))
        .expect("the lab has <openvpn/>");
    *slot = ferrowall_model::Node::Element(section);
    std::fs::write(&path, config.document.to_xml()).unwrap();
}

/// The byte counters, which move between configd's answer and PHP's own call.
fn counters(text: &str) -> String {
    regex::Regex::new(r#""(bytes_sent|bytes_received)":"[0-9]*""#)
        .unwrap()
        .replace_all(text, r#""$1":"<n>""#)
        .into_owned()
}

/// The lab, its fake configd answering each kill as PHP's answer shows the script did
/// (configctl can't pass this action's quoted parameters, see the instances test).
fn status_lab() -> Lab {
    let lab = lab_with(&[]);
    with_openvpn_lab(&lab);
    for (case, server, session) in [
        ("kill_by_common_name", SERVER, "lab_ovpn_user"),
        (
            "kill_unknown_server",
            "00000000-0000-4000-8000-000000000000",
            "lab_ovpn_user",
        ),
        ("kill_unknown_session", SERVER, "127.0.0.1:1"),
    ] {
        lab.configd.answer(
            &format!("openvpn kill '{server}' '{session}'"),
            recording(&format!("openvpn_status_{case}"))["body"]
                .as_str()
                .unwrap(),
        );
    }
    lab
}

#[tokio::test]
async fn the_service_controller_answers_like_php_in_sequence() {
    let lab = status_lab();
    let status = |name: &str| name.starts_with("openvpn_status_");
    let ran = replay_guided(&lab, status, counters, |step| {
        assert_eq!(step, "openvpn_status_legacy");
        install_legacy(&lab);
    })
    .await;
    assert_eq!(ran, 34);
    // The service calls reached configd as PHP sends them, the id one quoted parameter.
    let sent = lab.configd.sent();
    for action in [
        "service stop 'openvpn' '123b9149-3896-4e2c-aa5a-f85e0fc1291d'",
        "service restart 'openvpn' '32ccfa1a-e704-4664-b98b-cde020eb742a'",
        "service start 'openvpn' '1045a0a2-1d84-4a58-a4be-97be7479ce9f'",
        "openvpn configure",
        "interface invoke registration",
        "!interface list assign-opts",
    ] {
        assert!(sent.iter().any(|s| s == action), "{action}: {sent:?}");
    }
}

async fn post(lab: &Lab, path: &str, body: &Value) -> Value {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        path,
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        &body.to_string(),
    )
    .await;
    serde_json::from_str(&answer.body).unwrap()
}

/// Review Focus 5: configd answering nothing, `{}`, or failing, with a legacy section beside
/// the instances: the enabled ones listed without stats, as PHP listed them with nothing
/// running (`openvpn_status_sessions_legacy`).
#[tokio::test]
async fn status_without_running_instances_answers_as_php_does() {
    let php: Value = serde_json::from_str(
        recording("openvpn_status_sessions_legacy")["body"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    for answer in ["", "{}", "Execute error", "null"] {
        let lab = lab_with(&[]);
        with_openvpn_lab(&lab);
        install_legacy(&lab);
        lab.configd
            .answer("openvpn connections client,server", answer);
        let ours = post(
            &lab,
            "/api/openvpn/service/search_sessions",
            &json!({"current": 1, "rowCount": -1, "sort": {}, "searchPhrase": ""}),
        )
        .await;
        let masked = crate::lab::mask(&ours.to_string());
        assert_eq!(
            serde_json::from_str::<Value>(&masked).unwrap(),
            php,
            "{answer:?}"
        );
        let routes = post(
            &lab,
            "/api/openvpn/service/search_routes",
            &json!({"current": 1, "rowCount": -1, "sort": {}, "searchPhrase": ""}),
        )
        .await;
        assert_eq!(
            routes,
            json!({"total": 0, "rowCount": 0, "current": 1, "rows": []})
        );
    }
}

/// Review Focus 4: an id or session reaches configd as one quoted parameter each.
#[tokio::test]
async fn hostile_service_ids_reach_configd_quoted() {
    let lab = lab_with(&[]);
    with_openvpn_lab(&lab);
    for (path, id) in [
        ("start_service", "x;id"),
        ("stop_service", "a%20b"),
        ("restart_service", "..%2Fx"),
        ("start_service", "it's"),
    ] {
        let answer = post(
            &lab,
            &format!("/api/openvpn/service/{path}/{id}"),
            &json!({}),
        )
        .await;
        assert_eq!(answer, json!({"result": "ok"}), "{path}/{id}");
    }
    let answer = post(
        &lab,
        "/api/openvpn/service/kill_session",
        &json!({"server_id": "x';reboot;'", "session_id": "$(id)"}),
    )
    .await;
    assert_eq!(answer, json!({"result": "failed"}));
    let sent = lab.configd.sent();
    for action in [
        "service start 'openvpn' 'x;id'",
        "service stop 'openvpn' 'a%20b'",
        "service restart 'openvpn' '..%2Fx'",
        r"service start 'openvpn' 'it'\''s'",
        r"openvpn kill 'x'\'';reboot;'\''' '$(id)'",
    ] {
        assert!(sent.iter().any(|s| s == action), "{action}: {sent:?}");
    }
}
