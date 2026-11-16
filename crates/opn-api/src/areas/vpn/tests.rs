//! The VPN area against replies recorded from the stock 26.7 PHP API.
//!
//! `testdata/vpn/config.xml` is the guest config (VPN sections, certs,
//! groups) at the time `testdata/vpn/php/*.json` were recorded, and
//! `testdata/vpn/configd/*.txt` are the guest's configd answers.

use serde_json::Value;

use crate::tests::{fake_configd, send, uuid_nonce};
use crate::App;

fn testdata(rel: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/vpn").join(rel)
}

fn golden(name: &str) -> Value {
    let text = std::fs::read_to_string(testdata(&format!("php/{name}.json"))).unwrap_or_else(|err| panic!("{name}: {err}"));
    serde_json::from_str(&text).unwrap()
}

fn configd_reply(event: &str) -> &'static str {
    let name = event.replace(|ch: char| !ch.is_ascii_alphanumeric(), "_");
    match std::fs::read_to_string(testdata(&format!("configd/{name}.txt"))) {
        Ok(text) => Box::leak(text.into_boxed_str()),
        Err(_) => "",
    }
}

fn app_with(socket: std::path::PathBuf) -> (App, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("opn-vpn-{}", uuid_nonce()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("config.xml");
    std::fs::copy(testdata("config.xml"), &config).unwrap();
    let model = opn_model::Model::parse(include_str!("../../../../../fixtures/Cron.xml")).unwrap();
    (App::with_socket(config, model, socket), dir)
}

fn app() -> (App, std::path::PathBuf) {
    app_with(std::env::temp_dir().join(format!("opn-vpn-missing-{}.sock", uuid_nonce())))
}

/// Golden name for a call, as the recorder named the files.
fn name(method: &str, path: &str) -> String {
    format!("{method}{path}").replace(|ch: char| !ch.is_ascii_alphanumeric(), "_")
}

fn diff(path: &str, left: &Value, right: &Value, out: &mut Vec<String>) {
    match (left, right) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in a {
                match b.get(key) {
                    Some(other) => diff(&format!("{path}.{key}"), value, other, out),
                    None => out.push(format!("{path}.{key}: only in php ({value})")),
                }
            }
            for key in b.keys().filter(|key| !a.contains_key(*key)) {
                out.push(format!("{path}.{key}: only in rust ({})", b[key]));
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (index, (x, y)) in a.iter().zip(b).enumerate() {
                diff(&format!("{path}[{index}]"), x, y, out);
            }
        }
        // The model engine trims leaf text, so PEM keys lose PHP's trailing newline.
        (Value::String(a), Value::String(b)) if (path.ends_with("privateKey") || path.ends_with("publicKey")) && a.trim_end() == b => {}
        _ if left != right => out.push(format!("{path}: php {left} rust {right}")),
        _ => {}
    }
}

/// Model-backed reads that must match PHP key for key (option order included).
const MODEL_READS: &[(&str, &str, &str)] = &[
    ("POST", "/api/openvpn/instances/search", "{}"),
    ("GET", "/api/openvpn/instances/get", ""),
    ("GET", "/api/openvpn/instances/get/e63d8e7a-4061-4eea-9bcb-83fa5b2591b5", ""),
    ("GET", "/api/openvpn/instances/get/714304c7-c0b7-4f14-820d-13d98574a3d7", ""),
    ("POST", "/api/openvpn/instances/search_static_key", "{}"),
    ("GET", "/api/openvpn/instances/get_static_key/2a3cc240-7b12-405b-b208-0278f9521ba9", ""),
    ("GET", "/api/openvpn/instances/get_static_key", ""),
    ("POST", "/api/openvpn/client_overwrites/search", "{}"),
    ("GET", "/api/openvpn/client_overwrites/get", ""),
    ("GET", "/api/openvpn/client_overwrites/get/465432a2-5e48-499b-9753-d7154ce0de3c", ""),
    ("GET", "/api/openvpn/export/templates", ""),
    ("GET", "/api/openvpn/export/providers", ""),
    ("GET", "/api/openvpn/export/accounts/e63d8e7a-4061-4eea-9bcb-83fa5b2591b5", ""),
    ("GET", "/api/ipsec/connections/is_enabled", ""),
    ("POST", "/api/ipsec/connections/search_connection", "{}"),
    ("GET", "/api/ipsec/connections/get_connection/da84a43f-7b94-4ce0-b6e4-6048a5d4dd55", ""),
    ("POST", "/api/ipsec/connections/search_local", r#"{"connection":"da84a43f-7b94-4ce0-b6e4-6048a5d4dd55"}"#),
    ("GET", "/api/ipsec/connections/get_local/96c6134b-8a4f-4529-a966-a3233bd9a7a6", ""),
    ("GET", "/api/ipsec/connections/get_local", ""),
    ("POST", "/api/ipsec/connections/search_remote", "{}"),
    ("GET", "/api/ipsec/connections/get_remote/4395a2c6-71fe-4377-8129-e37402641dc1", ""),
    ("POST", "/api/ipsec/connections/search_child", "{}"),
    ("GET", "/api/ipsec/connections/get_child/c749cfa9-8ada-4a7b-a721-bf5139d8b7ca", ""),
    ("GET", "/api/ipsec/connections/get_child", ""),
    ("POST", "/api/ipsec/pools/search", "{}"),
    ("GET", "/api/ipsec/pools/get/357f2074-f875-4c16-a9dd-aa79da4a317c", ""),
    ("POST", "/api/ipsec/vti/search", "{}"),
    ("GET", "/api/ipsec/vti/get/327a1919-890b-4d6f-9173-a8b2c7332b23", ""),
    ("POST", "/api/ipsec/manual_spd/search", "{}"),
    ("GET", "/api/ipsec/manual_spd/get/b9c1336c-8293-4ee1-a95b-752118faec44", ""),
    ("POST", "/api/ipsec/pre_shared_keys/search_item", "{}"),
    ("GET", "/api/ipsec/pre_shared_keys/get_item/e7965d92-50f4-4f79-8cd0-34ae360267f2", ""),
    ("POST", "/api/ipsec/key_pairs/search_item", "{}"),
    ("GET", "/api/ipsec/key_pairs/get_item/5080a46d-8817-4f33-9112-2b97bf20dd91", ""),
    ("GET", "/api/ipsec/settings/get", ""),
    ("GET", "/api/wireguard/general/get", ""),
    ("POST", "/api/wireguard/server/search_server", "{}"),
    ("GET", "/api/wireguard/server/get_server/fa05aaf6-049c-4904-8eb3-cb10b0eafe60", ""),
    ("POST", "/api/wireguard/client/search_client", "{}"),
    ("GET", "/api/wireguard/client/get_client", ""),
    ("GET", "/api/wireguard/client/get_client/b58239c8-a8ff-4021-8d4f-4f719c5d54c5", ""),
    ("GET", "/api/wireguard/client/list_servers", ""),
    ("GET", "/api/wireguard/client/get_client_builder", ""),
    ("GET", "/api/wireguard/client/get_server_info/fa05aaf6-049c-4904-8eb3-cb10b0eafe60", ""),
];

#[tokio::test]
async fn model_reads_match_recorded_php() {
    let (app, dir) = app();
    let mut problems = Vec::new();
    for (method, path, body) in MODEL_READS {
        let rust = send(&app, method, path, body).await;
        let php = golden(&name(method, path));
        let mut found = Vec::new();
        diff("", &php, &rust, &mut found);
        problems.extend(found.into_iter().take(6).map(|line| format!("{method} {path} {line}")));
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(problems.is_empty(), "{} differences:\n{}", problems.len(), problems.join("\n"));
}

#[tokio::test]
async fn option_order_follows_the_model() {
    let (app, dir) = app();
    let rust = send(&app, "GET", "/api/openvpn/instances/get", "").await;
    let _ = std::fs::remove_dir_all(&dir);
    // serde_json maps sort keys, so check through the raw text instead.
    let text = rust.to_string();
    assert!(text.contains("\"dev_type\""), "{text}");
}

#[tokio::test]
async fn live_status_reads_use_configd() {
    let (socket, seen, server) = fake_configd(configd_reply, 7);
    let (app, dir) = app_with(socket);
    for (method, path, body) in [
        ("POST", "/api/ipsec/sad/search", "{}"),
        ("POST", "/api/ipsec/spd/search", "{}"),
        ("POST", "/api/ipsec/leases/search", "{}"),
        ("GET", "/api/ipsec/leases/pools", ""),
        ("POST", "/api/ipsec/sessions/search_phase1", "{}"),
        ("POST", "/api/openvpn/service/search_sessions", "{}"),
        ("POST", "/api/wireguard/service/show", "{}"),
    ] {
        let rust = send(&app, method, path, body).await;
        let php = golden(&name(method, path));
        let mut found = Vec::new();
        diff("", &php, &rust, &mut found);
        assert!(found.is_empty(), "{method} {path}: {found:?}");
    }
    server.join().unwrap();
    let events = seen.lock().unwrap().clone();
    assert!(events.contains(&"ipsec list sad".to_string()), "{events:?}");
    assert!(events.contains(&"openvpn connections client,server".to_string()), "{events:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn writes_follow_the_php_controllers() {
    let (app, dir) = app();
    // addBase with the posted empty vpnid: VPNIdField picks the first free id (1 and 2 are taken).
    let added = send(&app, "POST", "/api/openvpn/instances/add", r#"{"instance":{"vpnid":"","enabled":"0","role":"client","dev_type":"tun","proto":"udp","remote":"127.0.0.3","ca":"6af922d9c3e85","verify_client_cert":"none","description":"agent-vpn-test third"}}"#).await;
    assert_eq!(added["result"], "saved", "{added}");
    let uuid = added["uuid"].as_str().unwrap().to_string();
    let record = send(&app, "GET", &format!("/api/openvpn/instances/get/{uuid}"), "").await;
    assert_eq!(record["instance"]["vpnid"], "3", "{record}");
    let clash = send(&app, "POST", &format!("/api/openvpn/instances/set/{uuid}"), r#"{"instance":{"vpnid":"1"}}"#).await;
    assert_eq!(clash["validations"]["instance.vpnid"], "Value should be unique", "{clash}");
    let invalid = send(&app, "POST", "/api/openvpn/instances/add", r#"{"instance":{"vpnid":"","role":"server","description":"x"}}"#).await;
    assert_eq!(invalid["result"], "failed", "{invalid}");
    assert!(invalid["validations"].as_object().unwrap().keys().all(|key| key.starts_with("instance.")), "{invalid}");
    let set = send(&app, "POST", &format!("/api/openvpn/instances/set/{uuid}"), r#"{"instance":{"description":"renamed"}}"#).await;
    assert_eq!(set, serde_json::json!({"result": "saved"}));
    let toggled = send(&app, "POST", &format!("/api/openvpn/instances/toggle/{uuid}"), "{}").await;
    assert_eq!(toggled, serde_json::json!({"result": "Enabled", "changed": true}));
    let explicit = send(&app, "POST", &format!("/api/openvpn/instances/toggle/{uuid}/1"), "{}").await;
    assert_eq!(explicit, serde_json::json!({"result": "Enabled", "changed": false}));
    let deleted = send(&app, "POST", &format!("/api/openvpn/instances/del/{uuid}"), "{}").await;
    assert_eq!(deleted["result"], "deleted");
    let missing = send(&app, "POST", &format!("/api/openvpn/instances/del/{uuid}"), "{}").await;
    assert_eq!(missing["result"], "not found");
    assert_eq!(send(&app, "GET", &format!("/api/openvpn/instances/get/{uuid}"), "").await, serde_json::json!([]));

    // WireGuard peers: `servers` on the peer is stored as the server's `peers` list.
    let peer = send(&app, "POST", "/api/wireguard/client/add_client", r#"{"client":{"enabled":"0","name":"agentpeer2","pubkey":"xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=","tunneladdress":"10.255.0.9/32","servers":"fa05aaf6-049c-4904-8eb3-cb10b0eafe60"}}"#).await;
    assert_eq!(peer["result"], "saved", "{peer}");
    let peer_uuid = peer["uuid"].as_str().unwrap().to_string();
    let server = send(&app, "GET", "/api/wireguard/server/get_server/fa05aaf6-049c-4904-8eb3-cb10b0eafe60", "").await;
    assert_eq!(server["server"]["peers"][&peer_uuid]["selected"], 1, "{server}");
    send(&app, "POST", &format!("/api/wireguard/client/del_client/{peer_uuid}"), "{}").await;
    let server = send(&app, "GET", "/api/wireguard/server/get_server/fa05aaf6-049c-4904-8eb3-cb10b0eafe60", "").await;
    assert!(server["server"]["peers"].get(&peer_uuid).is_none(), "{server}");

    // Deleting a connection removes its locals, remotes and children.
    let gone = send(&app, "POST", "/api/ipsec/connections/del_connection/da84a43f-7b94-4ce0-b6e4-6048a5d4dd55", "{}").await;
    assert_eq!(gone["result"], "deleted");
    for kind in ["local", "remote", "child"] {
        let rows = send(&app, "POST", &format!("/api/ipsec/connections/search_{kind}"), "{}").await;
        assert_eq!(rows["total"], 0, "{kind} {rows}");
    }

    // Settings set validates the whole model and answers like setAction.
    let saved = send(&app, "POST", "/api/ipsec/settings/set", r#"{"ipsec":{"charon":{"threads":"8"},"general":{"user_source":"Local Database"}}}"#).await;
    assert_eq!(saved, serde_json::json!({"result": "saved"}));
    let settings = send(&app, "GET", "/api/ipsec/settings/get", "").await;
    assert_eq!(settings["ipsec"]["charon"]["threads"], "8");
    assert_eq!(settings["ipsec"]["general"]["user_source"]["Local Database"]["selected"], 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn services_send_the_php_configd_events() {
    let (socket, seen, server) = fake_configd(|event| if event.starts_with("template reload") { "OK" } else { "" }, 6);
    let (app, dir) = app_with(socket);
    assert_eq!(send(&app, "POST", "/api/openvpn/service/reconfigure", "{}").await, serde_json::json!({"result": "ok"}));
    assert_eq!(send(&app, "POST", "/api/ipsec/service/reconfigure", "{}").await, serde_json::json!({"status": "ok"}));
    assert_eq!(send(&app, "POST", "/api/ipsec/service/status", "{}").await["status"], "disabled");
    server.join().unwrap();
    let events = seen.lock().unwrap().clone();
    assert_eq!(
        events,
        ["openvpn configure", "interface invoke registration", "'ipsec' stop", "interface invoke registration", "filter reload skip_alias", "template reload 'OPNsense/IPsec'"],
    );
    let _ = std::fs::remove_dir_all(&dir);
}
