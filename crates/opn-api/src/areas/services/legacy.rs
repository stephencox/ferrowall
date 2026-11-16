//! The legacy Network Time pages (`services_ntpd.php`, `services_ntpd_gps.php`,
//! `services_ntpd_pps.php`). They have no PHP API: these actions carry the
//! page's own `$pconfig` (GET) and form post (`$_POST`, checkboxes as "on")
//! as JSON, apply the same validation and config.xml writes, then run what the
//! page runs on save (`ntpd_configure_do()` → `service restart ntpd`, and for
//! General also `system_cron_configure()` → `cron restart`).

use serde_json::{json, Map, Value};

use super::service::run;
use crate::areas::Request;
use crate::App;
use opn_model::{Document, Element};

const GENERAL_FIELDS: &[&str] = &[
    "clientmode", "clockstats", "interface", "kod", "leapsec", "limited", "logpeer", "logsys", "loopstats", "maxclock",
    "nomodify", "nopeer", "query", "noserve", "notrap", "orphan", "peerstats", "statsgraph",
];
const GPS_FIELDS: &[&str] = &[
    "port", "type", "speed", "nmea", "fudge1", "fudge2", "stratum", "prefer", "noselect", "flag1", "flag2", "flag3", "flag4",
    "subsec", "refid", "initcmd",
];
const PPS_FIELDS: &[&str] = &["port", "fudge1", "stratum", "flag2", "flag3", "flag4", "refid"];

/// `services_opendns.php` (module `opendns`, action `general`).
pub async fn opendns(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    if request.controller != "settings" || action != "general" {
        return None;
    }
    Some(if request.is_get { opendns_get(app) } else { opendns_set(app, request.body).await })
}

fn opendns_get(app: &App) -> Value {
    let Ok(doc) = crate::load_config(app) else { return json!({"result": "failed"}) };
    let node = doc.root.child("opendns");
    let filled = |name: &str| text(node, name).filter(|value| !value.is_empty()).map(Value::String).unwrap_or(Value::Null);
    json!({"opendns": {
        "enable": node.and_then(|node| node.child("enable")).is_some(),
        "standalone": node.and_then(|node| node.child("standalone")).is_some(),
        "username": filled("username"),
        "password": filled("password"),
        "host": filled("host"),
    }})
}

/// `is_domain()`: dot separated labels of letters, digits and hyphens.
fn is_domain(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    !host.is_empty()
        && host.split('.').all(|label| {
            !label.is_empty() && label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-') && label.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
        })
}

async fn opendns_set(app: &App, body: Option<&Value>) -> Value {
    let post = body.and_then(|body| body.get("opendns")).and_then(Value::as_object).cloned().unwrap_or_default();
    let mut errors: Vec<String> = Vec::new();
    if !empty(post.get("enable")) {
        for (field, label) in [("host", "Network"), ("username", "Username"), ("password", "Password")] {
            if value_text(post.get(field)).is_empty() {
                errors.push(format!("The field {label} is required."));
            }
        }
    }
    let host = value_text(post.get("host"));
    if !host.is_empty() && !is_domain(&host) {
        errors.push("The host name contains invalid characters.".into());
    }
    if empty(post.get("username")) {
        errors.push("The username cannot be empty.".into());
    }
    if !empty(post.get("test")) {
        return json!({"result": "tested", "input_errors": errors, "test_results": opendns_register(&post).split("\r\n").collect::<Vec<_>>()});
    }
    if !errors.is_empty() {
        return json!({"result": "failed", "input_errors": errors});
    }
    {
        let _guard = app.inner.gate.lock().expect("lock");
        let Ok(mut doc) = crate::load_config(app) else { return json!({"result": "failed"}) };
        let enable = !empty(post.get("enable"));
        let standalone = !empty(post.get("standalone"));
        let ipv6 = doc
            .root
            .child("OPNsense")
            .and_then(|node| node.child("Interfaces"))
            .and_then(|node| node.child("settings"))
            .and_then(|node| node.child("disableipv6"))
            .is_none_or(|node| super::mvc::php_empty(&node.text()));
        let prefer_v4 = doc.root.child("system").and_then(|system| system.child("prefer_ipv4")).is_some();
        {
            let node = doc.root.child_mut("opendns");
            set_or_remove(node, "enable", enable.then(|| "1".to_string()));
            set_or_remove(node, "standalone", standalone.then(|| "1".to_string()));
            for field in ["username", "password", "host"] {
                node.retain_elements(|child| child.name != field);
                node.append_element(field).set_text(&value_text(post.get(field)));
            }
        }
        if !standalone {
            let servers: Vec<&str> = if enable {
                let (v4, v6) = (["208.67.222.222", "208.67.220.220"], ["2620:119:35::35", "2620:119:53::53"]);
                let mut list = Vec::new();
                if prefer_v4 {
                    list.extend(v4);
                    if ipv6 {
                        list.extend(v6);
                    }
                } else {
                    if ipv6 {
                        list.extend(v6);
                    }
                    list.extend(v4);
                }
                list
            } else {
                vec![""]
            };
            let system = doc.root.child_mut("system");
            system.retain_elements(|child| child.name != "dnsserver");
            for server in servers {
                system.append_element("dnsserver").set_text(server);
            }
            system.child_mut("dnsallowoverride").set_text(if enable { "0" } else { "1" });
        }
        if let Err(message) = crate::store_config(app, &doc) {
            return json!({"result": "failed", "errorMessage": message});
        }
    }
    // system_resolver_configure() and plugins_configure('dhcp')
    run(app, "dns reload").await;
    run(app, "plugins configure dhcp").await;
    json!({"result": "saved"})
}

/// `opendns_register()`: GET the OpenDNS update URL with the account as basic
/// auth and return the body (PHP's curl call; `false` on failure becomes "").
fn opendns_register(post: &Map<String, Value>) -> String {
    #[cfg(test)]
    if let Some(endpoint) = tests::ENDPOINT.with(|cell| cell.borrow().clone()) {
        return opendns_request(&endpoint, post);
    }
    opendns_request("https://updates.opendns.com/nic/update", post)
}

/// A value inside a double-quoted curl config string.
fn curl_quoted(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

fn opendns_request(endpoint: &str, post: &Map<String, Value>) -> String {
    use std::io::Write;
    // The credentials go to curl on stdin (a config file), not on the command line.
    let config = format!(
        "url = \"{}?hostname={}\"\nuser = \"{}:{}\"\nsilent\n",
        curl_quoted(endpoint),
        curl_quoted(&value_text(post.get("host"))),
        curl_quoted(&value_text(post.get("username"))),
        curl_quoted(&value_text(post.get("password"))),
    );
    let Ok(mut child) = std::process::Command::new("curl")
        .args(["--config", "-", "--max-time", "20"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return String::new();
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    child.wait_with_output().map(|output| String::from_utf8_lossy(&output.stdout).into_owned()).unwrap_or_default()
}

pub async fn answer(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    if request.controller != "settings" {
        return None;
    }
    Some(match (action, request.is_get) {
        ("general", true) => general_get(app),
        ("general", false) => general_set(app, request.body).await,
        ("gps", true) => clock_get(app, "gps", GPS_FIELDS),
        ("gps", false) => clock_set(app, request.body, "gps", GPS_FIELDS).await,
        ("pps", true) => clock_get(app, "pps", PPS_FIELDS),
        ("pps", false) => clock_set(app, request.body, "pps", PPS_FIELDS).await,
        _ => return None,
    })
}

fn text(element: Option<&Element>, name: &str) -> Option<String> {
    element.and_then(|node| node.child(name)).map(Element::text)
}

fn empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Bool(flag)) => !flag,
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Array(list)) => list.is_empty(),
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::Object(map)) => map.is_empty(),
    }
}

fn value_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(flag)) => if *flag { "1".into() } else { String::new() },
        Some(Value::Array(list)) => list.iter().map(|item| value_text(Some(item))).collect::<Vec<_>>().join(","),
        Some(other) => other.to_string(),
    }
}

fn list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items.iter().map(|item| value_text(Some(item))).collect(),
        Some(Value::String(text)) if !text.is_empty() => text.split(',').map(String::from).collect(),
        _ => Vec::new(),
    }
}

/// `get_configured_interface_with_descr()`: non-virtual interfaces, key -> description.
fn interfaces(doc: &Document) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(list) = doc.root.child("interfaces") {
        for node in list.element_children() {
            if node.child("virtual").is_some() {
                continue;
            }
            let descr = text(Some(node), "descr").filter(|descr| !descr.is_empty()).unwrap_or_else(|| node.name.to_uppercase());
            out.insert(node.name.clone(), json!(descr));
        }
    }
    out
}

fn b64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..4 {
            out.push(if index <= chunk.len() { TABLE[((n >> (18 - 6 * index)) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn b64_decode(text: &str) -> String {
    let mut out = Vec::new();
    let (mut buffer, mut bits) = (0u32, 0);
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn general_get(app: &App) -> Value {
    let Ok(doc) = crate::load_config(app) else { return json!({"result": "failed"}) };
    let ntpd = doc.root.child("ntpd");
    let mut pconfig = Map::new();
    for field in GENERAL_FIELDS {
        pconfig.insert(field.to_string(), json!(text(ntpd, field).unwrap_or_default()));
    }
    pconfig.insert("noquery".into(), json!(empty(pconfig.get("query"))));
    let leapsec = b64_decode(&value_text(pconfig.get("leapsec")));
    pconfig.insert("leapsec".into(), json!(leapsec));
    let interface = list(pconfig.get("interface"));
    pconfig.insert("interface".into(), json!(interface));
    pconfig.insert("custom_options".into(), json!(text(ntpd, "custom_options").unwrap_or_default()));
    let split = |name: &str| text(ntpd, name).filter(|value| !value.is_empty()).map(|value| value.split(' ').map(String::from).collect::<Vec<_>>()).unwrap_or_default();
    let servers = text(doc.root.child("system"), "timeservers").unwrap_or_default();
    let (mut hosts, mut noselect, mut prefer, mut iburst, mut ispool) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    if !servers.is_empty() {
        noselect = split("noselect");
        prefer = split("prefer");
        iburst = split("iburst");
        ispool = split("ispool");
        hosts = servers.split(' ').map(String::from).collect();
        for host in &hosts {
            if host.ends_with(".pool.ntp.org") && !ispool.contains(host) {
                ispool.push(host.clone());
            }
        }
    }
    pconfig.insert("timeservers_host".into(), json!(hosts));
    pconfig.insert("timeservers_noselect".into(), json!(noselect));
    pconfig.insert("timeservers_prefer".into(), json!(prefer));
    pconfig.insert("timeservers_iburst".into(), json!(iburst));
    pconfig.insert("timeservers_ispool".into(), json!(ispool));
    json!({"ntpd": pconfig, "interfaces": interfaces(&doc)})
}

fn set_or_remove(parent: &mut Element, name: &str, value: Option<String>) {
    match value.filter(|value| !value.is_empty()) {
        Some(value) => parent.child_mut(name).set_text(&value),
        None => parent.retain_elements(|child| child.name != name),
    }
}

fn numeric(value: &str) -> Option<f64> {
    value.trim().parse::<f64>().ok()
}

async fn general_set(app: &App, body: Option<&Value>) -> Value {
    let mut post = body.and_then(|body| body.get("ntpd")).and_then(Value::as_object).cloned().unwrap_or_default();
    let mut errors = Vec::new();
    let orphan = value_text(post.get("orphan"));
    if !empty(post.get("orphan")) && numeric(&orphan).is_none_or(|value| !(0.0..=15.0).contains(&value)) {
        errors.push("Orphan mode must be a value between 0..15");
    }
    let maxclock = value_text(post.get("maxclock"));
    if !empty(post.get("maxclock")) && numeric(&maxclock).is_none_or(|value| !(2.0..=99.0).contains(&value)) {
        errors.push("Maxclock value must be a value between 2..99");
    }
    if !errors.is_empty() {
        return json!({"result": "failed", "input_errors": errors});
    }
    for field in ["kod", "limited", "nomodify", "nopeer", "notrap"] {
        let swapped = empty(post.get(field));
        post.insert(field.into(), json!(swapped));
    }
    {
        let _guard = app.inner.gate.lock().expect("lock");
        let Ok(mut doc) = crate::load_config(app) else { return json!({"result": "failed"}) };
        let query = empty(post.get("noquery"));
        post.insert("query".into(), json!(query));
        let ntpd = doc.root.child_mut("ntpd");
        for field in GENERAL_FIELDS {
            let value = if empty(post.get(*field)) { None } else { Some(value_text(post.get(*field))) };
            set_or_remove(ntpd, field, value);
        }
        let joined = |name: &str| {
            let items = list(post.get(name));
            if items.is_empty() { None } else { Some(items.join(" ").trim().to_string()) }
        };
        let servers = list(post.get("timeservers_host")).join(" ").trim().to_string();
        set_or_remove(ntpd, "noselect", joined("timeservers_noselect"));
        set_or_remove(ntpd, "prefer", joined("timeservers_prefer"));
        set_or_remove(ntpd, "iburst", joined("timeservers_iburst"));
        set_or_remove(ntpd, "ispool", joined("timeservers_ispool"));
        let interface = list(post.get("interface"));
        set_or_remove(ntpd, "interface", if interface.is_empty() { None } else { Some(interface.join(",")) });
        // PHP base64-encodes the posted leap second text it just copied.
        let leap = if empty(post.get("leapsec")) { None } else { Some(b64_encode(value_text(post.get("leapsec")).as_bytes())) };
        set_or_remove(ntpd, "leapsec", leap);
        let custom = value_text(post.get("custom_options")).replace("\r\n", "\n");
        set_or_remove(ntpd, "custom_options", Some(custom));
        set_or_remove(doc.root.child_mut("system"), "timeservers", Some(servers));
        if let Err(message) = crate::store_config(app, &doc) {
            return json!({"result": "failed", "errorMessage": message});
        }
    }
    run(app, "service restart ntpd").await;
    run(app, "cron restart").await;
    json!({"result": "saved"})
}

fn serial_ports() -> Vec<String> {
    let mut ports: Vec<String> = std::fs::read_dir("/dev")
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| {
                    // /dev/cua?[0-9]{,.[0-9]}
                    let chars: Vec<char> = name.chars().collect();
                    let base = chars.len() >= 5 && name.starts_with("cua") && chars[4].is_ascii_digit();
                    base && (chars.len() == 5 || (chars.len() == 7 && chars[5] == '.' && chars[6].is_ascii_digit()))
                })
                .collect()
        })
        .unwrap_or_default();
    ports.sort();
    ports
}

fn clock_get(app: &App, name: &str, fields: &[&str]) -> Value {
    let Ok(doc) = crate::load_config(app) else { return json!({"result": "failed"}) };
    let node = doc.root.child("ntpd").and_then(|ntpd| ntpd.child(name));
    let mut pconfig = Map::new();
    for field in fields {
        pconfig.insert(field.to_string(), text(node, field).map(Value::String).unwrap_or(Value::Null));
    }
    if name == "gps" {
        let init = b64_decode(&value_text(pconfig.get("initcmd")));
        pconfig.insert("initcmd".into(), json!(init));
    }
    json!({name: pconfig, "serialports": serial_ports()})
}

async fn clock_set(app: &App, body: Option<&Value>, name: &str, fields: &[&str]) -> Value {
    let mut post = body.and_then(|body| body.get(name)).and_then(Value::as_object).cloned().unwrap_or_default();
    let stratum = value_text(post.get("stratum"));
    if !empty(post.get("stratum")) && numeric(&stratum).is_none_or(|value| !(0.0..=17.0).contains(&value)) {
        return json!({"result": "failed", "input_errors": ["Clock stratum must be a number in the range 0..16"]});
    }
    if name == "gps" {
        let prefer = if empty(post.get("prefer")) { "on" } else { "" };
        post.insert("prefer".into(), json!(prefer));
    }
    {
        let _guard = app.inner.gate.lock().expect("lock");
        let Ok(mut doc) = crate::load_config(app) else { return json!({"result": "failed"}) };
        let node = doc.root.child_mut("ntpd").child_mut(name);
        node.retain_elements(|_| false);
        for field in fields {
            if *field == "initcmd" {
                continue;
            }
            if !empty(post.get(*field)) {
                node.append_element(field).set_text(&value_text(post.get(*field)));
            }
        }
        if name == "gps" {
            let init = if empty(post.get("initcmd")) { String::new() } else { value_text(post.get("initcmd")) };
            node.append_element("initcmd").set_text(&b64_encode(init.as_bytes()));
        }
        if let Err(message) = crate::store_config(app, &doc) {
            return json!({"result": "failed", "errorMessage": message});
        }
    }
    run(app, "service restart ntpd").await;
    json!({"result": "saved"})
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};

    use serde_json::json;

    use crate::tests::{send, uuid_nonce};

    thread_local! {
        /// The OpenDNS update endpoint for this test thread (a local stand-in server).
        pub(super) static ENDPOINT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    }

    /// One HTTP exchange: answers `body` and hands back the request head.
    fn fake_update_server(body: &'static str) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/nic/update", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = Vec::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                head.push(line.trim_end().to_string());
            }
            let mut stream = stream;
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            head
        });
        (endpoint, handle)
    }

    #[tokio::test]
    async fn opendns_test_update_calls_the_update_url_with_the_account_and_saves_nothing() {
        let (endpoint, server) = fake_update_server("good 192.0.2.7\r\n");
        ENDPOINT.with(|cell| *cell.borrow_mut() = Some(endpoint));
        let dir = std::env::temp_dir().join(format!("opn-opendns-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(&config, "<opnsense><system><hostname>fw</hostname></system></opnsense>").unwrap();
        let before = std::fs::read(&config).unwrap();
        let app = crate::App::new(config.clone(), opn_model::Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap());
        // "Test/Update" posts test=yes: the update runs even with input errors, nothing is stored.
        let body = json!({"opendns": {"enable": "yes", "username": "ada", "password": "p\"w:1", "host": "home", "test": "yes"}});
        let reply = send(&app, "POST", "/api/opendns/settings/general", &body.to_string()).await;
        assert_eq!(reply["result"], "tested", "{reply}");
        assert_eq!(reply["input_errors"], json!([]), "{reply}");
        assert_eq!(reply["test_results"], json!(["good 192.0.2.7", ""]), "explode(\"\\r\\n\", $output)");
        let head = server.join().unwrap();
        assert_eq!(head[0], "GET /nic/update?hostname=home HTTP/1.1", "{head:?}");
        let auth = head.iter().find(|line| line.to_ascii_lowercase().starts_with("authorization:")).cloned().unwrap_or_default();
        assert_eq!(auth, format!("Authorization: Basic {}", super::b64_encode(b"ada:p\"w:1")), "{head:?}");
        assert_eq!(std::fs::read(&config).unwrap(), before);

        // No server: curl fails and PHP's explode of `false` leaves one empty line.
        let missing = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let closed = format!("http://{}/nic/update", missing.local_addr().unwrap());
        drop(missing);
        ENDPOINT.with(|cell| *cell.borrow_mut() = Some(closed));
        let reply = send(&app, "POST", "/api/opendns/settings/general", r#"{"opendns":{"username":"","host":"bad host","test":"1"}}"#).await;
        assert_eq!(reply["result"], "tested", "{reply}");
        assert_eq!(reply["input_errors"], json!(["The host name contains invalid characters.", "The username cannot be empty."]), "{reply}");
        assert_eq!(reply["test_results"], json!([""]), "{reply}");
        ENDPOINT.with(|cell| *cell.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn base64_round_trip() {
        assert_eq!(super::b64_encode(b"$PUBX,40\r\n"), "JFBVQlgsNDANCg==");
        assert_eq!(super::b64_decode("JFBVQlgsNDANCg=="), "$PUBX,40\r\n");
    }
}
