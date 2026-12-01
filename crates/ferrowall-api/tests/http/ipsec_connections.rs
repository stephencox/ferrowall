//! VPN: IPsec: Connections (`IPsec/Api/ConnectionsController.php`), against the stock API's
//! sequence recorded on the throwaway VM (`ipsec_connections_`) from the IPsec lab: the
//! connections (search, get, a copy and its children, sets, adds, toggles, deletes with their
//! children), their locals, remotes and children (each filtered and preselected by
//! `connection`), IPsec's enable switch, and swanctl.conf (its secrets masked).

use crate::lab::{
    ipsec_secrets, lab_with, recording, replay_masked, send, sign_in, with_ipsec_lab, Lab,
    ROOT_PASSWORD,
};

/// lab_ipsec_a, and the uuid the sequence gives its copy.
const A: &str = "55fc29b4-0d41-4a23-baf4-8effcec5ca38";
const COPY: &str = "6b100000-0000-4000-8000-00000000c0f1";

/// The recording's swanctl.conf, its placeholders back as values ferrowall's own answer
/// doesn't escape (`masked()` turns them back): a uuid, the PSK, the scripts' path.
fn swanctl_answer() -> String {
    let body: serde_json::Value = serde_json::from_str(
        recording("ipsec_connections_swanctl")["body"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let content = body["content"]
        .as_str()
        .unwrap()
        .replace("<uuid>", "00000000-0000-4000-8000-000000000001")
        .replace("secret = <psk>", "secret = masked-psk")
        .replace("/usr/local/<secret>/", "/usr/local/opnsense/");
    serde_json::json!({ "content": content }).to_string()
}

/// `ipsec_secrets()`, and the recorder's mask of the root password (`opnsense`), which the
/// scripts' path in swanctl.conf holds.
fn masked(text: &str) -> String {
    ipsec_secrets(text).replace(r"\/usr\/local\/opnsense\/", r"\/usr\/local\/<secret>\/")
}

fn ipsec_lab() -> Lab {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    lab.configd.answer("ipsec get swanctl", &swanctl_answer());
    lab
}

#[tokio::test]
async fn the_connections_controller_answers_like_php_in_sequence() {
    let lab = ipsec_lab();
    let connections = |name: &str| name.starts_with("ipsec_connections_");
    assert_eq!(replay_masked(&lab, connections, masked).await, 52);
}

async fn call(lab: &Lab, method: &str, path: &str, body: &str) -> serde_json::Value {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let answer = send(&lab.router, method, path, &headers, body).await;
    serde_json::from_str(&answer.body).unwrap()
}

/// Each item of `path` (`locals.local`) whose `connection` is `connection`, from the saved
/// config.
fn items_of(lab: &Lab, path: &str, connection: &str) -> usize {
    let config = ferrowall_model::Config::open(&lab.dir.path().join("config.xml")).unwrap();
    let (section, item) = path.split_once('.').unwrap();
    config
        .document
        .find(&format!("OPNsense/Swanctl/{section}"))
        .into_iter()
        .flat_map(|found| found.children_named(item))
        .filter(|node| {
            node.child("connection")
                .is_some_and(|field| field.text() == connection)
        })
        .count()
}

/// Review Focus 3: a copy takes the original's locals, remotes and children only while it
/// has none; deleting it removes them and nothing else.
#[tokio::test]
async fn connection_copies_and_deletes_answer_as_php_does() {
    let lab = ipsec_lab();
    let refs = ["locals.local", "remotes.remote", "children.child"];
    let before: Vec<usize> = refs.iter().map(|path| items_of(&lab, path, A)).collect();
    assert_eq!(before, [1, 1, 1]);
    let copy = format!(
        r#"{{"connection":{{"uuid":"{COPY}","org_uuid":"{A}","description":"copy","local_addrs":"192.0.2.1"}}}}"#
    );
    let answer = call(&lab, "POST", "/api/ipsec/connections/set_connection", &copy).await;
    assert_eq!(answer["result"], "saved", "{answer}");
    let copied: Vec<usize> = refs.iter().map(|path| items_of(&lab, path, COPY)).collect();
    assert_eq!(copied, [1, 1, 1]);
    // Saved again with its children in place: nothing more is copied.
    call(&lab, "POST", "/api/ipsec/connections/set_connection", &copy).await;
    let again: Vec<usize> = refs.iter().map(|path| items_of(&lab, path, COPY)).collect();
    assert_eq!(again, [1, 1, 1]);
    let answer = call(
        &lab,
        "POST",
        &format!("/api/ipsec/connections/del_connection/{COPY}"),
        "{}",
    )
    .await;
    assert_eq!(answer["result"], "deleted", "{answer}");
    let left: Vec<usize> = refs.iter().map(|path| items_of(&lab, path, COPY)).collect();
    assert_eq!(left, [0, 0, 0]);
    let original: Vec<usize> = refs.iter().map(|path| items_of(&lab, path, A)).collect();
    assert_eq!(original, before);
}

/// Review Focus 2: swanctl.conf holds the PSKs; it reaches the page and no log. configd's
/// own failure is PHP's `failed` with its message.
#[tokio::test]
async fn the_swanctl_answer_is_never_logged() {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    lab.configd.answer(
        "ipsec get swanctl",
        r#"{"content":"secrets {\n    ike-1 {\n        secret = lab-only-psk\n    }\n}\n"}"#,
    );
    let answer = call(&lab, "GET", "/api/ipsec/connections/swanctl", "").await;
    assert_eq!(answer["status"], "success");
    assert!(answer["content"].as_str().unwrap().contains("lab-only-psk"));
    for log in [
        "PHP_errors.log",
        "pluginctl.log",
        "configd.log",
        "audit.log",
    ] {
        let text = std::fs::read_to_string(lab.dir.path().join(log)).unwrap_or_default();
        assert!(!text.contains("lab-only-psk"), "{log}");
    }
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    lab.configd.answer(
        "ipsec get swanctl",
        r#"{"error":"no file","message":"swanctl.conf not found"}"#,
    );
    let answer = call(&lab, "GET", "/api/ipsec/connections/swanctl", "").await;
    assert_eq!(
        answer,
        serde_json::json!({"status": "failed", "message": "swanctl.conf not found"})
    );
}
