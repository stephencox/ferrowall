//! VPN: OpenVPN: Instances (`OpenVPN/Api/InstancesController.php`), against the stock API's
//! sequence recorded on the throwaway VM (`openvpn_instances_`) from the OpenVPN lab: the
//! instances (search, get, a copy, adds, sets, toggles, deletes) and the static keys, and a
//! key of each type generated (every key masked as the recorder masks it).

use crate::lab::{
    lab_with, recording, replay, send, sign_in, with_openvpn_lab, Lab, ROOT_PASSWORD,
};

/// The lab, its fake configd answering each key type with the key the recording shows
/// (configctl passes a quoted parameter on as it is, so `http.sh` can't record this
/// action's answer itself).
fn instances_lab() -> Lab {
    let lab = lab_with(&[]);
    with_openvpn_lab(&lab);
    for (case, kind) in [
        ("gen_key_secret", "secret"),
        ("gen_key_auth_token", "auth-token"),
        ("gen_key_tls_auth", "tls-auth"),
        ("gen_key_tls_crypt", "tls-crypt"),
        ("gen_key_tls_crypt_v2_server", "tls-crypt-v2-server"),
    ] {
        let body: serde_json::Value = serde_json::from_str(
            recording(&format!("openvpn_instances_{case}"))["body"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        lab.configd.answer(
            &format!("openvpn genkey '{kind}'"),
            &format!("{}\n", body["key"].as_str().unwrap()),
        );
    }
    lab
}

#[tokio::test]
async fn the_instances_controller_answers_like_php_in_sequence() {
    let lab = instances_lab();
    let instances = |name: &str| name.starts_with("openvpn_instances_");
    assert_eq!(replay(&lab, instances).await, 35);
}

/// Review Focus 3: the key comes back in the answer and nowhere else; configd is asked for
/// the type alone.
#[tokio::test]
async fn a_generated_key_is_never_a_configd_argument() {
    let lab = lab_with(&[]);
    with_openvpn_lab(&lab);
    let key = "-----BEGIN OpenVPN Static key V1-----\nlab-only-key-material\n-----END OpenVPN Static key V1-----";
    lab.configd
        .answer("openvpn genkey 'tls-crypt'", &format!("{key}\n"));
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
    ];
    let answer = send(
        &lab.router,
        "GET",
        "/api/openvpn/instances/gen_key/tls-crypt",
        &headers,
        "",
    )
    .await;
    let body: serde_json::Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(body, serde_json::json!({"result": "ok", "key": key}));
    let sent: Vec<String> = lab
        .configd
        .sent()
        .into_iter()
        .filter(|action| action.starts_with("openvpn"))
        .collect();
    assert_eq!(sent, ["openvpn genkey 'tls-crypt'"]);
    assert!(lab
        .configd
        .sent()
        .iter()
        .all(|action| !action.contains("lab-only")));
    for log in ["PHP_errors.log", "pluginctl.log"] {
        let text = std::fs::read_to_string(lab.dir.path().join(log)).unwrap_or_default();
        assert!(!text.contains("lab-only"), "{log}");
    }
    // Nor does a type that isn't one of the five reach configd.
    for kind in ["tls-crypt-v2-client", "x;id", "secret'%20id"] {
        let answer = send(
            &lab.router,
            "GET",
            &format!("/api/openvpn/instances/gen_key/{kind}"),
            &headers,
            "",
        )
        .await;
        assert_eq!(
            answer.body, r#"{"result":"failed","message":"unknown key type"}"#,
            "{kind}"
        );
    }
    assert_eq!(
        lab.configd
            .sent()
            .iter()
            .filter(|action| action.starts_with("openvpn"))
            .count(),
        1
    );
}
