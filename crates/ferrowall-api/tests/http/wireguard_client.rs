//! VPN: WireGuard: Peers (`Wireguard/Api/ClientController.php`), against the stock API's
//! sequences recorded on the throwaway VM from the WireGuard lab: `wireguard_client_`
//! (searches with and without the instance filter, a filter PHP answers with a 500, the
//! instance list, a generated PSK, gets, adds, sets that move the peer between instances,
//! a refused one, an upsert, a toggle, deletes, a comma-separated delete that leaves the
//! deleted peers listed in their instances), and `wireguard_dup_` (an instance listing a
//! peer twice and an unknown one). Then the peer links in the config itself, and the keys
//! kept out of configd and the logs.

use serde_json::{json, Value};

use crate::lab::{
    lab_with, replay_guided, replay_masked, send, sign_in, wireguard_secrets, with_wireguard_lab,
    Lab, ROOT_PASSWORD,
};

const A: &str = "45f08c65-7f02-49b0-9311-58891b9d02fb";
const B: &str = "b74ea0a0-8f14-4ac5-920d-e2de580c4de6";
const OFF: &str = "a69d0616-ead8-4054-92c5-06f120f92470";
const PEER_B: &str = "dbab6153-38f7-4990-9d58-dbeeee68da8a";
const SPARE: &str = "87aeeeb3-09c8-4247-acb6-021f52171b53";
const ZERO: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

fn wireguard_lab() -> Lab {
    let lab = lab_with(&[]);
    with_wireguard_lab(&lab);
    lab
}

#[tokio::test]
async fn the_client_controller_answers_like_php_in_sequence() {
    let lab = wireguard_lab();
    let cases = |name: &str| name.starts_with("wireguard_client_");
    assert_eq!(replay_masked(&lab, cases, wireguard_secrets).await, 39);
}

/// `wireguard_dup_guest`'s edit on the VM: lab_wg_a's peers list lab_peer_b twice and a
/// peer that doesn't exist.
fn list_a_peer_twice(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let text = std::fs::read_to_string(&path).unwrap().replace(
        &format!("<peers>{PEER_B},{SPARE}</peers>"),
        &format!("<peers>{PEER_B},{PEER_B},0c0c0c0c-0c0c-4c0c-8c0c-0c0c0c0c0c0c</peers>"),
    );
    std::fs::write(&path, text).unwrap();
}

#[tokio::test]
async fn a_peer_listed_twice_answers_like_php() {
    let lab = wireguard_lab();
    let cases = |name: &str| name.starts_with("wireguard_dup_");
    let checked = replay_guided(&lab, cases, wireguard_secrets, |name| {
        assert_eq!(name, "wireguard_dup_guest");
        list_a_peer_twice(&lab);
    })
    .await;
    assert_eq!(checked, 3);
}

async fn call(lab: &Lab, method: &str, path: &str, body: &Value) -> Value {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let answer = send(&lab.router, method, path, &headers, &body.to_string()).await;
    serde_json::from_str(&answer.body).unwrap_or(Value::Null)
}

/// Each instance's stored `peers`, by uuid, as the config file holds them.
fn peers(lab: &Lab) -> Vec<(String, String)> {
    let doc = ferrowall_model::Config::open(&lab.dir.path().join("config.xml"))
        .unwrap()
        .document;
    let servers = doc
        .root
        .child("OPNsense")
        .and_then(|e| e.child("wireguard"))
        .and_then(|e| e.child("server"))
        .and_then(|e| e.child("servers"))
        .unwrap();
    servers
        .elements()
        .map(|server| {
            (
                server.attr("uuid").unwrap_or_default().to_string(),
                server.child("peers").map(|p| p.text()).unwrap_or_default(),
            )
        })
        .collect()
}

fn listed(lab: &Lab, server: &str, peer: &str) -> bool {
    peers(lab)
        .iter()
        .any(|(uuid, peers)| uuid == server && peers.split(',').any(|p| p == peer))
}

fn peer(servers: &str, port: &str, keepalive: &str) -> Value {
    json!({"client": {"enabled": "1", "name": "links", "pubkey": ZERO, "psk": "",
        "tunneladdress": "198.18.0.2/32", "serveraddress": "192.0.2.60", "serverport": port,
        "servers": servers, "keepalive": keepalive}})
}

#[tokio::test]
async fn peer_links_answer_as_php_does() {
    let lab = wireguard_lab();
    // A new peer: its uuid in the answer and in both instances' peers.
    let added = call(
        &lab,
        "POST",
        "/api/wireguard/client/add_client",
        &peer(&format!("{A},{B}"), "51910", ""),
    )
    .await;
    assert_eq!(added["result"], "saved", "{added}");
    let uuid = added["uuid"].as_str().unwrap().to_string();
    assert!(listed(&lab, A, &uuid) && listed(&lab, B, &uuid) && !listed(&lab, OFF, &uuid));
    // Moved: dropped from A and B, added to off, the other peers kept in their order.
    let path = format!("/api/wireguard/client/set_client/{uuid}");
    let moved = call(&lab, "POST", &path, &peer(OFF, "51910", "")).await;
    assert_eq!(moved, json!({"result": "saved"}));
    assert!(!listed(&lab, A, &uuid) && !listed(&lab, B, &uuid) && listed(&lab, OFF, &uuid));
    assert!(peers(&lab).contains(&(A.to_string(), format!("{PEER_B},{SPARE}"))));
    assert!(peers(&lab).contains(&(OFF.to_string(), format!("{SPARE},{uuid}"))));
    // Refused: neither section written.
    let before = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    let refused = call(&lab, "POST", &path, &peer(B, "51910", "0")).await;
    assert_eq!(refused["result"], "failed", "{refused}");
    let after = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    assert_eq!(before, after);
    // Deleted: gone from every instance.
    let deleted = call(
        &lab,
        "POST",
        &format!("/api/wireguard/client/del_client/{uuid}"),
        &json!({}),
    )
    .await;
    assert_eq!(deleted, json!({"result": "deleted"}));
    assert!(peers(&lab).iter().all(|(_, peers)| !peers.contains(&uuid)));
    // A comma-separated delete, as 26.7.11: the peers go, and their uuids from the instances.
    let one = call(
        &lab,
        "POST",
        "/api/wireguard/client/add_client",
        &peer(A, "51911", ""),
    )
    .await;
    let two = call(
        &lab,
        "POST",
        "/api/wireguard/client/add_client",
        &peer(B, "51912", ""),
    )
    .await;
    let (one, two) = (one["uuid"].as_str().unwrap(), two["uuid"].as_str().unwrap());
    let both = call(
        &lab,
        "POST",
        &format!("/api/wireguard/client/del_client/{one},{two}"),
        &json!({}),
    )
    .await;
    assert_eq!(both, json!({"result": "deleted"}));
    assert!(!listed(&lab, A, one) && !listed(&lab, B, two));
}

#[tokio::test]
async fn wireguard_keys_stay_out_of_configd_and_logs() {
    let lab = wireguard_lab();
    // base64 of "lab-only private key, 32 bytes!!" and "lab-only shared key, 32 bytes!!!"
    let private = "bGFiLW9ubHkgcHJpdmF0ZSBrZXksIDMyIGJ5dGVzISE=";
    let shared = "bGFiLW9ubHkgc2hhcmVkIGtleSwgMzIgYnl0ZXMhISE=";
    let server = json!({"server": {"enabled": "1", "name": "keys", "pubkey": ZERO,
        "privkey": private, "port": "51920", "tunneladdress": "198.18.2.1/24", "peers": "",
        "disableroutes": "0", "gateway": "", "debug": "0"}});
    let added = call(&lab, "POST", "/api/wireguard/server/add_server", &server).await;
    assert_eq!(added["result"], "saved", "{added}");
    let mut client = peer(added["uuid"].as_str().unwrap(), "51921", "");
    client["client"]["psk"] = json!(shared);
    let added = call(&lab, "POST", "/api/wireguard/client/add_client", &client).await;
    assert_eq!(added["result"], "saved", "{added}");
    // Refused saves log their messages: none may carry a key.
    let mut refused = server.clone();
    refused["server"]["port"] = json!("99999");
    call(&lab, "POST", "/api/wireguard/server/add_server", &refused).await;
    call(
        &lab,
        "POST",
        "/api/wireguard/service/reconfigure",
        &json!({}),
    )
    .await;
    let sent = lab.configd.sent();
    assert!(
        sent.iter().any(|action| action == "wireguard configure"),
        "{sent:?}"
    );
    assert!(
        sent.iter()
            .all(|action| !action.contains(private) && !action.contains(shared)),
        "{sent:?}"
    );
    for log in [
        "PHP_errors.log",
        "pluginctl.log",
        "configd.log",
        "system.log",
    ] {
        let text = std::fs::read_to_string(lab.dir.path().join(log)).unwrap_or_default();
        assert!(!text.contains(private) && !text.contains(shared), "{log}");
    }
}

/// `array_intersect()` fails only when the filter runs: with no peers at all, a plain
/// `servers` value answers the empty page as PHP's `searchBase()` does.
#[tokio::test]
async fn a_plain_servers_filter_with_no_peers_answers_an_empty_page() {
    let lab = lab_with(&[]);
    let body = json!({"current": 1, "rowCount": -1, "sort": {}, "searchPhrase": "", "servers": A});
    let answer = call(&lab, "POST", "/api/wireguard/client/search_client", &body).await;
    assert_eq!(
        answer,
        json!({"rows": [], "rowCount": 0, "total": 0, "current": 1})
    );
}

/// `wireguard_loose_`: `set_client/0` is `empty()` to PHP, so it adds a peer and answers its
/// uuid; a set without an id is no route (404).
#[tokio::test]
async fn loose_peer_ids_answer_as_php_does() {
    let lab = wireguard_lab();
    let cases = |name: &str| name.starts_with("wireguard_loose_");
    assert_eq!(replay_masked(&lab, cases, wireguard_secrets).await, 5);
}

/// The replays' mask, as http.sh's: an unlisted key is masked after an escaped newline or
/// tab too (a key starting a line of multi-line text), a listed one kept.
#[test]
fn wireguard_secrets_masks_keys_after_escaped_control_characters() {
    let unlisted = r"yAnz5TF+lXXJte14tji3zlMNq+hd2rYU\/gJBgB3fBmk=";
    let listed = r"uMq+8r\/suFx8ZZSFZvMJcBhqm0IXwnP3G9QVJyqXBFM=";
    let text = format!(r#"{{"a":"x\n{unlisted}","b":"y\t{unlisted}","c":"z\n{listed}"}}"#);
    assert_eq!(
        wireguard_secrets(&text),
        format!(r#"{{"a":"x\nmasked-key","b":"y\tmasked-key","c":"z\n{listed}"}}"#)
    );
}
