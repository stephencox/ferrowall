//! VPN: IPsec: Key Pairs (`IPsec/Api/KeyPairsController.php`), against the stock API's
//! sequence recorded on the throwaway VM (`ipsec_keypairs_`) from the IPsec lab: search, get,
//! adds (a public key alone, a key that isn't one, no type), a rename, deletes, and a key
//! pair of each type and size generated or refused (keys masked as the recorder masks them).

use crate::lab::{
    ipsec_secrets, lab_with, replay_masked, send, sign_in, with_ipsec_lab, Lab, ROOT_PASSWORD,
};

fn ipsec_lab() -> Lab {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    lab
}

#[tokio::test]
async fn the_key_pairs_controller_answers_like_php_in_sequence() {
    let lab = ipsec_lab();
    let pairs = |name: &str| name.starts_with("ipsec_keypairs_");
    assert_eq!(replay_masked(&lab, pairs, ipsec_secrets).await, 24);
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

/// Review Focus 2: a key pair's private key goes to the helper in its 0600 input file, never
/// as a configd argument, and into no log; the input file is gone afterwards, a failing
/// parse included.
#[tokio::test]
async fn a_key_pair_keeps_its_private_key_out_of_configd_and_logs() {
    let lab = lab_with(&[]);
    let modes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = modes.clone();
    lab.configd.handle(move |action| {
        use std::os::unix::fs::PermissionsExt;
        let path = action
            .strip_prefix("ferrowall ipsec 'key' '")?
            .trim_end_matches('\'');
        let mode = std::fs::metadata(path).ok()?.permissions().mode() & 0o777;
        seen.lock().unwrap().push(mode);
        Some(r#"{"keys":[{"message":"lab-only failure"},{"message":"lab-only failure"}]}"#.into())
    });
    // After this test's handler, so that one answers the key step.
    with_ipsec_lab(&lab);
    let body = r#"{"keyPair":{"name":"secret","keyType":"rsa","publicKey":"lab-only-public","privateKey":"lab-only-private-key"}}"#;
    let answer = post(&lab, "/api/ipsec/key_pairs/add_item", body).await;
    assert_eq!(answer["result"], "failed", "{answer}");
    assert_eq!(*modes.lock().unwrap(), [0o600]);
    let sent = lab.configd.sent();
    assert!(sent
        .iter()
        .any(|action| action.starts_with("ferrowall ipsec 'key' '")));
    assert!(
        sent.iter().all(|action| !action.contains("lab-only")),
        "{sent:?}"
    );
    let trust = lab.state.system.trust_dir();
    let left: Vec<_> = std::fs::read_dir(trust)
        .map(|dir| dir.flatten().map(|entry| entry.file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
    for log in ["PHP_errors.log", "pluginctl.log", "configd.log"] {
        let text = std::fs::read_to_string(lab.dir.path().join(log)).unwrap_or_default();
        assert!(!text.contains("lab-only-private"), "{log}");
    }
}

/// `touch('/var/lib/php/tmp/ipsec.dirty')` after a saved add, set or delete, and not after a
/// refused one.
#[tokio::test]
async fn the_dirty_marker_is_touched_only_on_a_saved_key_pair() {
    let lab = ipsec_lab();
    let marker = lab.dir.path().join("tmp/ipsec.dirty");
    let refused = r#"{"keyPair":{"name":"bad","keyType":"","publicKey":""}}"#;
    let answer = post(&lab, "/api/ipsec/key_pairs/add_item", refused).await;
    assert_eq!(answer["result"], "failed");
    assert!(!marker.exists());
    let answer = post(
        &lab,
        "/api/ipsec/key_pairs/del_item/00000000-0000-4000-8000-000000000000",
        "{}",
    )
    .await;
    assert_eq!(answer["result"], "not found");
    assert!(!marker.exists());
    // A public key alone, the lab's own ECDSA one (its private keys are masked here).
    let public = crate::lab::recording("ipsec_keypairs_get_added");
    let added: serde_json::Value = serde_json::from_str(public["body"].as_str().unwrap()).unwrap();
    let body = serde_json::json!({"keyPair": {
        "name": "saved", "keyType": "ecdsa", "privateKey": "",
        "publicKey": added["keyPair"]["publicKey"],
    }});
    let answer = post(&lab, "/api/ipsec/key_pairs/add_item", &body.to_string()).await;
    assert_eq!(answer["result"], "saved", "{answer}");
    assert!(marker.exists());
}
