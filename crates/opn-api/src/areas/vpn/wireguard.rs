//! `OPNsense\Wireguard\Api\{General,Server,Client,Service}Controller`.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use axum::response::Response;
use opn_model::ArrayItem;
use serde_json::{json, Map, Value};

use super::meta::leaf_text;
use super::mvc::{self, Search, WG_CLIENT, WG_GENERAL, WG_SERVER};
use super::php::{param, reply, respond, search_recordset, text};
use crate::areas::Request;
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    let body = request.body;
    let arg = request.arg(0);
    let uuid = arg.unwrap_or("");
    let post = !request.is_get;
    let query = request.uri.query();
    Some(match (request.controller, request.action) {
        ("general", "get") => {
            if post {
                reply(json!([]))
            } else {
                respond(&mvc::settings_get(app, WG_GENERAL, "general", None))
            }
        }
        ("general", "set") => {
            if post {
                reply(mvc::settings_set(app, WG_GENERAL, "general", body))
            } else {
                reply(json!({"result": "failed"}))
            }
        }
        ("server", "key_pair") => reply(configd_json(app, "wireguard gen_keypair").await.unwrap_or(Value::Null)),
        ("server", "search_server") => reply(mvc::search(app, WG_SERVER, Search::new("servers.server"), body)),
        ("server", "get_server") => respond(&mvc::get(app, WG_SERVER, "server", "servers.server", arg)),
        ("server", "add_server") if post => reply(mvc::add(app, WG_SERVER, "server", "servers.server", body)),
        ("server", "set_server") if post => reply(mvc::set(app, WG_SERVER, "server", "servers.server", uuid, body)),
        ("server", "del_server") if post => reply(mvc::del(app, WG_SERVER, "servers.server", uuid)),
        ("server", "toggle_server") if post => reply(mvc::toggle(app, WG_SERVER, "servers.server", uuid, None)),
        ("client", "psk") => {
            let psk = crate::configd::run(&app.inner.configd_socket, "wireguard gen_psk").await.unwrap_or_default();
            reply(json!({"psk": psk.trim(), "status": "ok"}))
        }
        ("client", "list_servers") => reply(list_servers(app, post)),
        ("client", "search_client") => {
            let servers: Vec<String> = match param(body, query, "servers") {
                Some(Value::Array(items)) => items.iter().map(|item| text(Some(item))).filter(|item| !item.is_empty()).collect(),
                Some(Value::String(single)) if !single.is_empty() => vec![single],
                _ => Vec::new(),
            };
            let filter = |item: &ArrayItem| leaf_text(&item.children, "servers").split(',').any(|server| servers.iter().any(|wanted| wanted == server));
            let spec = Search { filter: if servers.is_empty() { None } else { Some(&filter) }, ..Search::new("clients.client") };
            reply(mvc::search(app, WG_CLIENT, spec, body))
        }
        ("client", "get_client") => respond(&mvc::get(app, WG_CLIENT, "client", "clients.client", arg)),
        ("client", "add_client") => reply(set_client(app, post, None, body, "client")),
        ("client", "set_client") => reply(set_client(app, post, arg.filter(|uuid| !uuid.is_empty()), body, "client")),
        ("client", "del_client") if post => reply(del_client(app, uuid)),
        ("client", "toggle_client") if post => reply(mvc::toggle(app, WG_CLIENT, "clients.client", uuid, None)),
        ("client", "get_client_builder") => respond(&mvc::get(app, WG_CLIENT, "configbuilder", "clients.client", None)),
        ("client", "add_client_builder") => reply(set_client(app, post, None, body, "configbuilder")),
        ("client", "get_server_info") => reply(server_info(app, post, uuid)),
        ("service", "reconfigure") => {
            if !post {
                reply(json!({"result": "failed"}))
            } else {
                let socket = &app.inner.configd_socket;
                let _ = crate::configd::run(socket, "interface invoke registration").await;
                let _ = crate::configd::run(socket, "template reload 'OPNsense/Wireguard'").await;
                let _ = crate::configd::run(socket, "wireguard configure").await;
                reply(json!({"result": "ok"}))
            }
        }
        ("service", "show") => reply(show(app, body, query).await),
        ("service", "status") => reply(status(app).await),
        ("service", action @ ("start" | "stop" | "restart")) => {
            if !post {
                reply(json!({"response": []}))
            } else {
                let response = crate::configd::run(&app.inner.configd_socket, &format!("'wireguard' {action}")).await.unwrap_or_default();
                reply(json!({"response": response.trim()}))
            }
        }
        _ => return None,
    })
}

async fn configd_json(app: &App, event: &str) -> Option<Value> {
    let reply = crate::configd::run(&app.inner.configd_socket, event).await.ok()?;
    serde_json::from_str(reply.trim()).ok()
}

fn list_servers(app: &App, post: bool) -> Value {
    if post {
        return json!({"status": "failed"});
    }
    let rows: Vec<Value> = mvc::load(app, WG_SERVER)
        .ok()
        .map(|loaded| {
            loaded
                .model
                .array(&loaded.bound, "servers.server")
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|item| json!({"uuid": item.uuid, "name": leaf_text(&item.children, "name")}))
                .collect()
        })
        .unwrap_or_default();
    json!({"rows": rows, "status": "ok"})
}

fn peers_of(item: &ArrayItem) -> Vec<String> {
    leaf_text(&item.children, "peers").split(',').filter(|peer| !peer.is_empty()).map(str::to_string).collect()
}

fn store_peers(model: &opn_model::Model, document: &mut opn_model::Document, update: &dyn Fn(&str, Vec<String>) -> Vec<String>) {
    let mut bound = model.bind(document);
    let Ok(mut items) = model.array(&bound, "servers.server").cloned() else {
        return;
    };
    for item in items.iter_mut() {
        let next = update(&item.uuid, peers_of(item));
        super::meta::set_leaf(&mut item.children, "peers", &next.join(","));
    }
    if model.replace_items(&mut bound, "servers.server", items).is_ok() {
        model.write(document, &bound);
    }
}

/// `setClientAction` / `addClientBuilderAction`: keep the servers' `peers` lists in step, then `setBase`.
fn set_client(app: &App, post: bool, uuid: Option<&str>, body: Option<&Value>, key: &str) -> Value {
    let Some(posted) = mvc::posted(body, key).cloned().filter(|_| post) else {
        return json!({"result": "failed"});
    };
    let fresh = uuid.is_none();
    let uuid = uuid.map(str::to_string).unwrap_or_else(|| super::meta::load_model(WG_CLIENT.file).ok().and_then(|model| model.new_item("clients.client").ok()).map(|(uuid, _)| uuid).unwrap_or_default());
    let wanted: Vec<String> = if key == "configbuilder" {
        vec![text(posted.get("server"))]
    } else {
        text(posted.get("servers")).split(',').filter(|server| !server.is_empty()).map(str::to_string).collect()
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let (Ok(servers), Ok(mut document)) = (super::meta::load_model(WG_SERVER.file), crate::load_config(app)) else {
        return json!({"result": "failed"});
    };
    let builder = key == "configbuilder";
    store_peers(&servers, &mut document, &|server, mut peers| {
        let listed = peers.contains(&uuid);
        let wants = wanted.iter().any(|wanted| wanted == server);
        if listed && !wants && !builder {
            peers.retain(|peer| peer != &uuid);
        } else if !listed && wants {
            peers.push(uuid.clone());
        }
        peers
    });
    let Ok(clients) = super::meta::load_model(WG_CLIENT.file) else {
        return json!({"result": "failed"});
    };
    let body = body.cloned().unwrap_or(Value::Null);
    let mut result = mvc::set_in(&clients, &mut document, key, "clients.client", &uuid, &body);
    if result["result"] == "saved" {
        if let Err(message) = crate::store_config(app, &document) {
            return mvc::failed(message);
        }
        if fresh {
            result["uuid"] = json!(uuid);
        }
    }
    result
}

fn del_client(app: &App, uuid: &str) -> Value {
    {
        let _guard = app.inner.gate.lock().expect("lock");
        if let (Ok(servers), Ok(mut document)) = (super::meta::load_model(WG_SERVER.file), crate::load_config(app)) {
            store_peers(&servers, &mut document, &|_, mut peers| {
                peers.retain(|peer| peer != uuid);
                peers
            });
            let _ = crate::store_config(app, &document);
        }
    }
    mvc::del(app, WG_CLIENT, "clients.client", uuid)
}

fn host(address: &str) -> Option<IpAddr> {
    address.split('/').next()?.trim().parse().ok()
}

/// First address of `cidr` (after the network address) that is not in `used`.
fn first_free(cidr: &str, used: &[IpAddr]) -> Option<String> {
    let (address, bits) = cidr.split_once('/')?;
    let bits: u32 = bits.trim().parse().ok()?;
    match address.trim().parse::<IpAddr>().ok()? {
        IpAddr::V4(v4) => {
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits.min(32)) };
            let network = u32::from(v4) & mask;
            let size = 1u64 << (32 - bits.min(32));
            (1..size).map(|offset| Ipv4Addr::from(network.wrapping_add(offset as u32))).find(|candidate| !used.contains(&IpAddr::V4(*candidate))).map(|found| format!("{found}/32"))
        }
        IpAddr::V6(v6) => {
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits.min(128)) };
            let network = u128::from(v6) & mask;
            (1..65_536u128).map(|offset| Ipv6Addr::from(network.wrapping_add(offset))).find(|candidate| !used.contains(&IpAddr::V6(*candidate))).map(|found| format!("{found}/128"))
        }
    }
}

fn server_info(app: &App, post: bool, uuid: &str) -> Value {
    let mut result = json!({"status": "failed"});
    if post {
        return result;
    }
    let (Ok(servers), Ok(clients)) = (mvc::load(app, WG_SERVER), mvc::load(app, WG_CLIENT)) else {
        return result;
    };
    let peers = clients.model.array(&clients.bound, "clients.client").cloned().unwrap_or_default();
    for server in servers.model.array(&servers.bound, "servers.server").cloned().unwrap_or_default() {
        if server.uuid != uuid {
            continue;
        }
        let field = |name: &str| leaf_text(&server.children, name);
        result["endpoint"] = json!(field("endpoint"));
        result["peer_dns"] = json!(field("peer_dns"));
        result["mtu"] = json!(field("mtu"));
        result["pubkey"] = json!(field("pubkey"));
        let mut subnets: Vec<(bool, String)> = Vec::new();
        let mut used: Vec<IpAddr> = Vec::new();
        for address in field("tunneladdress").split(',').filter(|address| !address.is_empty()) {
            let v6 = address.contains(':');
            if !subnets.iter().any(|(family, _)| *family == v6) {
                subnets.push((v6, address.to_string()));
            }
            used.extend(host(address));
        }
        for peer in peers_of(&server) {
            if let Some(item) = peers.iter().find(|item| item.uuid == peer) {
                used.extend(leaf_text(&item.children, "tunneladdress").split(',').filter_map(host));
            }
        }
        let addresses: Vec<String> = subnets.iter().filter_map(|(_, cidr)| first_free(cidr, &used)).collect();
        result["address"] = json!(addresses.join(","));
        result["status"] = json!("ok");
        break;
    }
    result
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0)
}

pub fn show_records(payload: &Value, servers: &[ArrayItem], clients: &[ArrayItem], now: i64) -> Vec<Map<String, Value>> {
    let mut records: Vec<Map<String, Value>> = payload.get("records").and_then(Value::as_array).map(|list| list.iter().filter_map(|item| item.as_object().cloned()).collect()).unwrap_or_default();
    let mut names: Vec<(String, String)> = Vec::new();
    let mut ifnames: Vec<(String, String)> = Vec::new();
    for server in servers {
        let interface = leaf_text(&server.children, "interface");
        names.push((format!("{interface}-{}", leaf_text(&server.children, "pubkey")), leaf_text(&server.children, "name")));
        for peer in leaf_text(&server.children, "peers").split(',') {
            if let Some(client) = clients.iter().find(|client| client.uuid == peer) {
                names.push((format!("{interface}-{}", leaf_text(&client.children, "pubkey")), leaf_text(&client.children, "name")));
            }
        }
        ifnames.push((interface, leaf_text(&server.children, "name")));
    }
    for record in records.iter_mut() {
        record.insert("name".into(), json!(""));
        let pubkey = text(record.get("public-key"));
        if !pubkey.is_empty() {
            let key = format!("{}-{pubkey}", text(record.get("if")));
            if let Some((_, name)) = names.iter().rev().find(|(candidate, name)| *candidate == key && !name.is_empty()) {
                record.insert("name".into(), json!(name));
            }
        }
        let handshake = match record.get("latest-handshake") {
            Some(Value::Number(number)) => number.as_i64().unwrap_or(0),
            Some(Value::String(value)) => value.parse().unwrap_or(0),
            _ => 0,
        };
        let age = if handshake != 0 { Some(now - handshake) } else { None };
        record.insert("latest-handshake-age".into(), age.map(|age| json!(age)).unwrap_or(Value::Null));
        record.insert("latest-handshake-epoch".into(), if handshake != 0 { json!(utc_date(handshake)) } else { Value::Null });
        let status = match (text(record.get("type")) == "peer", age) {
            (true, Some(age)) if age <= 300 => "online",
            (true, Some(_)) => "stale",
            _ => "offline",
        };
        record.insert("peer-status".into(), json!(status));
        let ifname = ifnames.iter().find(|(interface, _)| *interface == text(record.get("if"))).map(|(_, name)| json!(name)).unwrap_or(Value::Null);
        record.insert("ifname".into(), ifname);
    }
    records
}

fn utc_date(timestamp: i64) -> String {
    let days = timestamp.div_euclid(86_400);
    let secs = timestamp.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
}

async fn show(app: &App, body: Option<&Value>, query: Option<&str>) -> Value {
    let payload = configd_json(app, "wireguard show").await.unwrap_or(Value::Null);
    let servers = mvc::load(app, WG_SERVER).ok().and_then(|loaded| loaded.model.array(&loaded.bound, "servers.server").ok().cloned()).unwrap_or_default();
    let clients = mvc::load(app, WG_CLIENT).ok().and_then(|loaded| loaded.model.array(&loaded.bound, "clients.client").ok().cloned()).unwrap_or_default();
    let records = show_records(&payload, &servers, &clients, unix_now());
    let types: Vec<String> = match param(body, query, "type") {
        Some(Value::Array(items)) => items.iter().map(|item| text(Some(item))).collect(),
        Some(Value::String(single)) if !single.is_empty() => vec![single],
        _ => Vec::new(),
    };
    if types.is_empty() {
        return search_recordset(records, body, None);
    }
    let filter = |record: &Map<String, Value>| types.contains(&text(record.get("type")));
    search_recordset(records, body, Some(&filter))
}

async fn status(app: &App) -> Value {
    let response = crate::configd::run(&app.inner.configd_socket, "'wireguard' status").await.unwrap_or_default();
    let enabled = mvc::load(app, WG_GENERAL).ok().is_some_and(|loaded| leaf_text(&loaded.bound.nodes, "enabled") == "1");
    let status = if response.find("not running").is_some_and(|at| at > 0) {
        if enabled {
            "stopped"
        } else {
            "disabled"
        }
    } else if response.find("is running").is_some_and(|at| at > 0) {
        "running"
    } else if !enabled {
        "disabled"
    } else {
        "unknown"
    };
    json!({"status": status, "widget": {"caption_restart": "Restart", "caption_start": "Start", "caption_stop": "Stop"}})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_free_skips_used_hosts() {
        let used = vec![host("10.255.0.1/24").unwrap(), host("10.255.0.2/32").unwrap()];
        assert_eq!(first_free("10.255.0.1/24", &used).as_deref(), Some("10.255.0.3/32"));
        assert_eq!(first_free("fd00::1/64", &[host("fd00::1").unwrap()]).as_deref(), Some("fd00::2/128"));
        assert_eq!(utc_date(0), "1970-01-01 00:00:00");
    }
}
