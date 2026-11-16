//! WireGuard instance rows.
//!
//! The post body key is `server` and the array path is `servers.server`,
//! matching `ServerController` search/add/set/del. `present_item` blanks
//! update-only fields. `render` writes the tunnel text. Key generation is the
//! configd event `wireguard gen_keypair`.

use std::collections::BTreeMap;

use opn_model::{Document, Model, NodeValue};
use serde_json::{json, Value};

const ITEMS: &str = "servers.server";
const CLIENTS: &str = "clients.client";

pub fn search_client(model: &Model, document: &Document) -> Value {
    crate::grid::ArrayApi { items: CLIENTS, key: "client" }.search(model, document)
}

pub fn add_client(model: &Model, document: &mut Document, body: &Value) -> Value {
    crate::grid::ArrayApi { items: CLIENTS, key: "client" }.add(model, document, body)
}

pub fn del_client(model: &Model, document: &mut Document, uuid: &str) -> Value {
    crate::grid::ArrayApi { items: CLIENTS, key: "client" }.del(model, document, uuid)
}

pub fn show() -> Value {
    json!({"status": "ok", "interfaces": []})
}

/// Tunnel text for `template reload OPNsense/Wireguard`. Private keys are read
/// from the stored document, not from the blanked search row.
pub fn render(servers: &Model, clients: &Model, document: &Document) -> String {
    let server_bound = servers.bind(document);
    let Ok(items) = servers.array(&server_bound, ITEMS) else {
        return String::from("# wireguard\n");
    };
    let client_bound = clients.bind(document);
    let empty = Vec::new();
    let peers = clients.array(&client_bound, CLIENTS).unwrap_or(&empty);
    let mut out = String::from("# wireguard\n");
    for item in items {
        if leaf(&item.children, "enabled") == "0" {
            continue;
        }
        out.push_str(&format!(
            "[Interface]\n# {}\nPrivateKey = {}\nAddress = {}\nListenPort = {}\n",
            leaf(&item.children, "name"),
            leaf(&item.children, "privkey"),
            leaf(&item.children, "tunneladdress"),
            leaf(&item.children, "port")
        ));
        for id in leaf(&item.children, "peers").split(',') {
            let id = id.trim();
            if id.is_empty() {
                continue;
            }
            let Some(peer) = peers.iter().find(|peer| peer.uuid == id) else {
                continue;
            };
            out.push_str(&format!(
                "\n[Peer]\n# {}\nPublicKey = {}\nAllowedIPs = {}\n",
                leaf(&peer.children, "name"),
                leaf(&peer.children, "pubkey"),
                leaf(&peer.children, "tunneladdress")
            ));
        }
    }
    out
}

/// `showAction` joins a recorded `wireguard show` payload with instance and
/// peer names. An empty payload stays an empty interface list.
pub fn annotate(servers: &Model, clients: &Model, document: &Document, payload: &Value) -> Value {
    let records = payload
        .get("records")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if records.is_empty() {
        return show();
    }
    let server_bound = servers.bind(document);
    let client_bound = clients.bind(document);
    let empty = Vec::new();
    let server_items = servers.array(&server_bound, ITEMS).unwrap_or(&empty);
    let client_items = clients.array(&client_bound, CLIENTS).unwrap_or(&empty);
    let mut peer_by_uuid: BTreeMap<String, (String, String)> = BTreeMap::new();
    for client in client_items {
        peer_by_uuid.insert(
            client.uuid.clone(),
            (leaf(&client.children, "name"), leaf(&client.children, "pubkey")),
        );
    }
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut ifnames: BTreeMap<String, String> = BTreeMap::new();
    for server in server_items {
        let interface = leaf(&server.children, "interface");
        let ifname = if interface.is_empty() {
            format!("wg{}", leaf(&server.children, "instance"))
        } else {
            interface
        };
        let server_name = leaf(&server.children, "name");
        ifnames.insert(ifname.clone(), server_name.clone());
        names.insert(
            format!("{ifname}-{}", leaf(&server.children, "pubkey")),
            server_name,
        );
        for id in leaf(&server.children, "peers").split(',') {
            if let Some((name, pubkey)) = peer_by_uuid.get(id.trim()) {
                names.insert(format!("{ifname}-{pubkey}"), name.clone());
            }
        }
    }
    let interfaces: Vec<Value> = records
        .into_iter()
        .map(|mut record| {
            if let Some(obj) = record.as_object_mut() {
                let ifn = obj.get("if").and_then(Value::as_str).unwrap_or("").to_string();
                let key = obj.get("public-key").and_then(Value::as_str).unwrap_or("").to_string();
                let name = names.get(&format!("{ifn}-{key}")).cloned().unwrap_or_default();
                let ifname = ifnames.get(&ifn).cloned().unwrap_or_default();
                obj.insert("name".into(), Value::String(name));
                obj.insert("ifname".into(), Value::String(ifname));
                let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
                let age = handshake_age(obj.get("latest-handshake"));
                let status = if kind == "peer" {
                    match age {
                        Some(seconds) if seconds <= 300 => "online",
                        Some(_) => "stale",
                        None => "offline",
                    }
                } else {
                    "offline"
                };
                obj.insert("peer-status".into(), Value::String(status.into()));
            }
            record
        })
        .collect();
    json!({"status": "ok", "interfaces": interfaces})
}

fn handshake_age(value: Option<&Value>) -> Option<i64> {
    let raw = match value {
        Some(Value::Number(number)) => number.as_i64(),
        Some(Value::String(text)) if !text.is_empty() => text.parse().ok(),
        _ => None,
    }?;
    if raw <= 0 {
        return None;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    Some(now.saturating_sub(raw))
}

fn leaf(nodes: &[(String, NodeValue)], name: &str) -> String {
    nodes
        .iter()
        .find(|(field, _)| field == name)
        .and_then(|(_, value)| match value {
            NodeValue::Leaf(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

pub fn client_builder(body: &Value) -> Value {
    let client = body.get("client").and_then(Value::as_object);
    let pubkey = client.and_then(|map| map.get("pubkey")).and_then(Value::as_str).unwrap_or("");
    let allowed = client.and_then(|map| map.get("tunneladdress")).and_then(Value::as_str).unwrap_or("");
    json!({"conf": format!("[Peer]\nPublicKey = {pubkey}\nAllowedIPs = {allowed}\n")})
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIV: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
    const PUB: &str = "HIgo9xNzJMWLKASShiTqIybxZ0U3wGLiUeJ1PKf8ykw=";

    #[test]
    fn peer_round_trips_and_builder_uses_the_posted_key() {
        let model = Model::load_file(
            "/tmp/opnsense-core/src/opnsense/mvc/app/models/OPNsense/Wireguard/Client.xml",
        )
        .unwrap();
        let mut document = Document::parse("<opnsense><system><hostname>keep-me</hostname></system></opnsense>").unwrap();
        let before = document.to_xml().unwrap();
        let rejected = add_client(
            &model,
            &mut document,
            &json!({"client": {"name": "bad name", "pubkey": PUB, "tunneladdress": "10.10.10.2/32"}}),
        );
        assert_eq!(rejected["result"], "failed", "{rejected}");
        assert_eq!(document.to_xml().unwrap(), before);
        let saved = add_client(
            &model,
            &mut document,
            &json!({"client": {"enabled":"1","name":"phone","pubkey":PUB,"tunneladdress":"10.10.10.2/32"}}),
        );
        assert_eq!(saved["result"], "saved", "{saved}");
        let uuid = saved["uuid"].as_str().unwrap().to_string();
        assert_eq!(search_client(&model, &document)["rows"][0]["name"], "phone");
        assert!(document.to_xml().unwrap().contains("<hostname>keep-me</hostname>"));
        let kept = document.clone();
        let removed = del_client(&model, &mut document, &uuid);
        assert_eq!(removed["result"], "deleted");
        let built = client_builder(&json!({"client": {"pubkey": PUB, "tunneladdress": "10.10.10.2/32"}}));
        assert!(built["conf"].as_str().unwrap().contains(PUB));
        assert_eq!(show()["status"], "ok");
        assert!(show()["interfaces"].as_array().unwrap().is_empty());

        let servers = Model::load_file(
            "/tmp/opnsense-core/src/opnsense/mvc/app/models/OPNsense/Wireguard/Server.xml",
        )
        .unwrap();
        let mut both = kept;
        let saved_server = crate::grid::ArrayApi { items: ITEMS, key: "server" }.add(
            &servers,
            &mut both,
            &json!({"server": {
                "enabled": "1",
                "name": "home",
                "pubkey": PUB,
                "privkey": PRIV,
                "port": "51820",
                "mtu": "1420",
                "tunneladdress": "10.10.10.1/24",
                "disableroutes": "0",
                "peers": uuid
            }}),
        );
        assert_eq!(saved_server["result"], "saved", "{saved_server}");
        let text = render(&servers, &model, &both);
        assert!(text.contains(PRIV), "{text}");
        assert!(text.contains("[Peer]"), "{text}");
        assert!(text.contains("phone"), "{text}");
        let status = annotate(
            &servers,
            &model,
            &both,
            &json!({"records": [{"type": "peer", "if": "wg0", "public-key": PUB}]}),
        );
        assert_eq!(status["interfaces"][0]["name"], "phone");
        assert_eq!(status["interfaces"][0]["peer-status"], "offline");
        assert!(both.to_xml().unwrap().contains("<hostname>keep-me</hostname>"));
    }
}
