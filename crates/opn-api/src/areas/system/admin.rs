//! System: Settings: Administration, the legacy `system_advanced_admin.php`.
//!
//! `GET /api/core/system_advanced_admin/get` is the page load (`pconfig` as
//! PHP fills it on GET, plus the option lists the page renders) and
//! `POST /api/core/system_advanced_admin/set` the form post (PHP's field
//! names; multi-selects as arrays, checkboxes "yes"). A save writes what PHP
//! writes, then sends what PHP sends: `filter_configure()` (`filter reload`),
//! `system_login_configure()` (`service restart login`),
//! `system_resolver_configure()` (`dns reload`), `plugins_configure('dns')`
//! and `('dhcp')` (`pluginctl -c`), a detached `openssh restart`, and a
//! detached `webgui restart 3` when a web GUI setting changed.

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::general::SAVED;
use super::legacy::{self, child_text, flag, isset, list, php_empty, put, put_or_remove, remove, text};
use super::{configd_detached, configd_text, reply, Request};
use crate::App;

pub const REKEY_LIMITS: [(&str, &str); 8] = [
    ("", "System defaults"),
    ("default 60s", "60 seconds"),
    ("default 600s", "10 minutes"),
    ("512M 60s", "512MB, 60 seconds"),
    ("512M 600s", "512MB, 10 minutes"),
    ("512M 1h", "512MB, 1 hour"),
    ("1G 60s", "1GB, 60 seconds"),
    ("1G 1h", "1GB, 1 hour"),
];

/// `system_console_types()`.
const CONSOLES: [(&str, &str); 4] = [("video", "VGA Console"), ("serial", "Serial Console"), ("efi", "EFI Console"), ("null", "Mute Console")];
const SERIAL_SPEEDS: [&str; 7] = ["1500000", "115200", "57600", "38400", "19200", "14400", "9600"];

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if (request.module, request.controller) != ("core", "system_advanced_admin") {
        return None;
    }
    let value = match request.action {
        "get" => {
            let ciphers = configd_text(app, "system ssl ciphers").await;
            let ssh = super::decode(&configd_text(app, "openssh query").await).unwrap_or(Value::Null);
            get(app, &ciphers, &ssh)
        }
        "set" if !request.is_get => {
            let body = request.body.cloned().unwrap_or(Value::Null);
            set(app, &body).await
        }
        "set" => json!({"result": "failed"}),
        _ => return None,
    };
    Some(reply(value))
}

fn system(document: &Document) -> Option<&Element> {
    document.root.child("system")
}

fn split(parent: Option<&Element>, name: &str, by: char) -> Vec<String> {
    child_text(parent, name).filter(|text| !text.is_empty()).map(|text| text.split(by).map(str::to_string).collect()).unwrap_or_default()
}

/// `auth_get_authserver_list('WebGui')`: Local Database and every typed, named authserver.
fn auth_servers(document: &Document) -> Vec<(String, String)> {
    let mut out = vec![("Local Database".to_string(), "Local Database".to_string())];
    for server in system(document).into_iter().flat_map(|sys| sys.children_named("authserver")) {
        let name = server.child("name").map(Element::text).unwrap_or_default();
        let kind = server.child("type").map(Element::text).unwrap_or_default();
        if !name.is_empty() && !kind.is_empty() {
            match out.iter_mut().find(|(key, _)| *key == name) {
                Some(slot) => slot.1 = name.clone(),
                None => out.push((name.clone(), name)),
            }
        }
    }
    out
}

fn groups(document: &Document) -> Vec<String> {
    system(document).into_iter().flat_map(|sys| sys.children_named("group")).map(|group| group.child("name").map(Element::text).unwrap_or_default()).collect()
}

fn get(app: &App, ciphers: &str, ssh: &Value) -> Value {
    let Ok(document) = crate::load_config(app) else { return json!({"result": "failed"}) };
    let sys = system(&document);
    let webgui = sys.and_then(|sys| sys.child("webgui"));
    let ssh_node = sys.and_then(|sys| sys.child("ssh"));
    let mut p = Map::new();
    p.insert("webguiinterfaces".into(), json!(split(webgui, "interfaces", ',')));
    p.insert("authmode".into(), json!(split(webgui, "authmode", ',')));
    p.insert("session_timeout".into(), json!(child_text(webgui, "session_timeout").filter(|value| !value.is_empty())));
    p.insert("webguiproto".into(), json!(child_text(webgui, "protocol").unwrap_or_default()));
    p.insert("webguiport".into(), json!(child_text(webgui, "port").unwrap_or_default()));
    p.insert("ssl-certref".into(), json!(child_text(webgui, "ssl-certref").unwrap_or_default()));
    p.insert("compression".into(), json!(child_text(webgui, "compression")));
    p.insert("ssl-ciphers".into(), json!(split(webgui, "ssl-ciphers", ':')));
    for (key, name) in [("ssl-hsts", "ssl-hsts"), ("disablehttpredirect", "disablehttpredirect"), ("httpaccesslog", "httpaccesslog"), ("nodnsrebindcheck", "nodnsrebindcheck"), ("nohttpreferercheck", "nohttpreferercheck"), ("noroot", "noroot"), ("quietlogin", "quietlogin")] {
        p.insert(key.into(), json!(isset(webgui, name)));
    }
    p.insert("disableconsolemenu".into(), json!(isset(sys, "disableconsolemenu")));
    p.insert("usevirtualterminal".into(), json!(isset(sys, "usevirtualterminal")));
    p.insert("sudo_allow_wheel".into(), json!(child_text(sys, "sudo_allow_wheel").unwrap_or_default()));
    p.insert("sudo_allow_group".into(), json!(child_text(sys, "sudo_allow_group")));
    p.insert("user_allow_gen_token".into(), json!(child_text(sys, "user_allow_gen_token").map(|text| text.split(',').map(str::to_string).collect::<Vec<_>>()).unwrap_or_default()));
    p.insert("althostnames".into(), json!(child_text(webgui, "althostnames")));
    p.insert("serialspeed".into(), json!(child_text(sys, "serialspeed").unwrap_or_default()));
    p.insert("serialusb".into(), json!(!php_empty(child_text(sys, "serialusb").map(Value::String).as_ref())));
    p.insert("primaryconsole".into(), json!(child_text(sys, "primaryconsole").unwrap_or_default()));
    p.insert("secondaryconsole".into(), json!(child_text(sys, "secondaryconsole")));
    p.insert("autologout".into(), json!(child_text(sys, "autologout")));
    p.insert("enablesshd".into(), json!(child_text(ssh_node, "enabled")));
    p.insert("sshport".into(), json!(child_text(ssh_node, "port")));
    p.insert("sshinterfaces".into(), json!(split(ssh_node, "interfaces", ',')));
    for (key, name) in [("ssh-kex", "kex"), ("ssh-ciphers", "ciphers"), ("ssh-macs", "macs"), ("ssh-keys", "keys"), ("ssh-keysig", "keysig")] {
        p.insert(key.into(), json!(split(ssh_node, name, ',')));
    }
    p.insert("ssh-rekeylimit".into(), json!(child_text(ssh_node, "rekeylimit").filter(|value| !value.is_empty()).unwrap_or_default()));
    p.insert("sshpasswordauth".into(), json!(isset(ssh_node, "passwordauth")));
    p.insert("sshdpermitrootlogin".into(), json!(isset(ssh_node, "permitrootlogin")));
    p.insert("deployment".into(), json!(child_text(sys, "deployment").unwrap_or_default()));
    p.insert("loglighttpd".into(), json!(php_empty(document.root.child("syslog").and_then(|syslog| syslog.child("nologlighttpd")).map(|node| Value::String(node.text())).as_ref())));

    let certs: Vec<&Element> = document.root.children_named("cert").collect();
    if text(&Value::Object(p.clone()), "webguiproto").is_empty() || certs.is_empty() {
        p.insert("webguiproto".into(), json!("http"));
    }
    let mut cipher_list: Vec<(String, String)> = ordered_pairs_full(ciphers);
    cipher_list.sort_by(|left, right| left.0.cmp(&right.0));
    let ssh_list = |key: &str| ssh.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    json!({
        "pconfig": p,
        "options": {
            "certs_available": !certs.is_empty(),
            "certificates": certs.iter().filter(|cert| cert.child("prv").is_some()).map(|cert| json!([cert.child("refid").map(Element::text).unwrap_or_default(), cert.child("descr").map(Element::text).unwrap_or_default()])).collect::<Vec<_>>(),
            "ssl_ciphers": cipher_list.iter().map(|(key, label)| json!([key, label])).collect::<Vec<_>>(),
            "interfaces": legacy::config_interfaces(&document, true).into_iter().map(|(name, descr)| json!([name, descr])).collect::<Vec<_>>(),
            "ssh_kex": ssh_list("kex"),
            "ssh_ciphers": ssh_list("cipher"),
            "ssh_macs": ssh_list("mac"),
            "ssh_keys": ssh_list("key"),
            "ssh_keysig": ssh_list("key-sig"),
            "ssh_rekeylimit": REKEY_LIMITS.iter().map(|(key, label)| json!([key, label])).collect::<Vec<_>>(),
            "consoles": CONSOLES.iter().map(|(key, label)| json!([key, label])).collect::<Vec<_>>(),
            "serial_speeds": SERIAL_SPEEDS,
            "authmode": auth_servers(&document).into_iter().map(|(key, label)| json!([key, label])).collect::<Vec<_>>(),
            "groups": groups(&document),
        },
    })
}

/// `system ssl ciphers`: cipher -> description (or the cipher name).
fn ordered_pairs_full(text: &str) -> Vec<(String, String)> {
    let Some(Value::Object(map)) = super::decode(text) else { return Vec::new() };
    map.into_iter()
        .map(|(key, data)| {
            let description = data.get("description").map(super::value_text).filter(|text| !text.is_empty()).unwrap_or_else(|| key.clone());
            (key, description)
        })
        .collect()
}

/// `cert_get_purpose($crt)['server']`: the extended key usage names TLS Web Server Authentication.
fn server_purpose(crt_b64: &str) -> bool {
    let pem = String::from_utf8_lossy(&legacy::base64_decode(crt_b64)).into_owned();
    let output = std::process::Command::new("openssl")
        .args(["x509", "-noout", "-ext", "extendedKeyUsage"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(pem.as_bytes());
            }
            child.wait_with_output()
        });
    output.map(|out| String::from_utf8_lossy(&out.stdout).contains("TLS Web Server Authentication")).unwrap_or(false)
}

pub(super) fn validate(document: &Document, body: &Value, ciphers: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let field = |name: &str| text(body, name);
    if !php_empty(body.get("webguiport")) && !legacy::is_port(&field("webguiport")) {
        errors.push("You must specify a valid web GUI port number.".into());
    }
    if !matches!(field("webguiproto").as_str(), "http" | "https") {
        errors.push("You must specify a valid web GUI protocol.".into());
    }
    if !php_empty(body.get("althostnames")) {
        for host in field("althostnames").split(' ') {
            if !legacy::is_hostname(host) {
                errors.push(format!("Alternate hostname {} is not a valid hostname.", html_escape(host)));
            }
        }
    }
    if !php_empty(body.get("sshport")) && !legacy::is_port(&field("sshport")) {
        errors.push("You must specify a valid SSH port number.".into());
    }
    let positive = |name: &str| legacy::is_numeric(&field(name)) && field(name).trim().parse::<f64>().is_ok_and(|value| value > 0.0);
    if !php_empty(body.get("session_timeout")) && !positive("session_timeout") {
        errors.push("Session timeout must be an integer value.".into());
    }
    if !php_empty(body.get("autologout")) && !positive("autologout") {
        errors.push("Inactivity timeout must be an integer value.".into());
    }
    if !php_empty(body.get("compression")) && !matches!(field("compression").as_str(), "1" | "5" | "9") {
        errors.push("Invalid compression value.".into());
    }
    let servers = auth_servers(document);
    for mode in list(body, "authmode") {
        if !servers.iter().any(|(key, _)| *key == mode) {
            errors.push(format!("Authentication server \"{mode}\" is invalid."));
        }
    }
    let certref = field("ssl-certref");
    if !certref.is_empty() {
        if let Some(cert) = document.root.children_named("cert").find(|cert| cert.child("refid").map(Element::text).as_deref() == Some(certref.as_str())) {
            if !server_purpose(&cert.child("crt").map(Element::text).unwrap_or_default()) {
                errors.push(format!("Certificate {} is not intended for server use.", cert.child("descr").map(Element::text).unwrap_or_default()));
            }
        }
    }
    let chosen = list(body, "ssl-ciphers");
    if !chosen.is_empty() {
        if let Some(Value::Object(all)) = super::decode(ciphers) {
            let tls13 = all.iter().any(|(cipher, settings)| settings.get("version").and_then(Value::as_str) == Some("TLSv1.3") && chosen.contains(cipher));
            if tls13 && !chosen.iter().any(|cipher| cipher == "TLS_AES_128_GCM_SHA256") {
                errors.push("A TLS 1.3-compliant application MUST implement the TLS_AES_128_GCM_SHA256 according to RFC 8446.".into());
            }
        }
    }
    if !php_empty(body.get("ssh-rekeylimit")) && !REKEY_LIMITS.iter().any(|(key, _)| *key == field("ssh-rekeylimit")) {
        errors.push("Invalid rekey limit option.".into());
    }
    errors
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The `$restart_webgui` comparison of stored and posted settings.
fn restart_webgui(document: &Document, body: &Value) -> bool {
    let sys = system(document);
    let webgui = sys.and_then(|sys| sys.child("webgui"));
    let stored = |name: &str| child_text(webgui, name).unwrap_or_default();
    let field = |name: &str| text(body, name);
    let stored_set = |name: &str| !php_empty(child_text(webgui, name).map(Value::String).as_ref());
    let posted_set = |name: &str| !php_empty(body.get(name));
    let nologlighttpd = document.root.child("syslog").and_then(|syslog| syslog.child("nologlighttpd")).map(Element::text);
    stored("protocol") != field("webguiproto")
        || stored("session_timeout") != field("session_timeout")
        || stored("port") != field("webguiport")
        || stored("ssl-certref") != field("ssl-certref")
        || stored("compression") != field("compression")
        || stored("ssl-ciphers") != list(body, "ssl-ciphers").join(":")
        || stored("interfaces") != list(body, "webguiinterfaces").join(",")
        || stored_set("noroot") != posted_set("noroot")
        || posted_set("httpaccesslog") != stored_set("httpaccesslog")
        || posted_set("ssl-hsts") != stored_set("ssl-hsts")
        || posted_set("disablehttpredirect") != stored_set("disablehttpredirect")
        || child_text(sys, "deployment").unwrap_or_default() != field("deployment")
        || !php_empty(nologlighttpd.map(Value::String).as_ref()) != php_empty(body.get("loglighttpd"))
}

/// The `$config` writes of a valid post.
fn write(document: &mut Document, body: &Value) {
    let field = |name: &str| text(body, name);
    let set = |name: &str| !php_empty(body.get(name));
    {
        let webgui = document.root.child_mut("system").child_mut("webgui");
        put(webgui, "protocol", &field("webguiproto"));
        put(webgui, "port", &field("webguiport"));
        put(webgui, "ssl-certref", &field("ssl-certref"));
        put(webgui, "ssl-ciphers", &list(body, "ssl-ciphers").join(":"));
        put(webgui, "interfaces", &list(body, "webguiinterfaces").join(","));
        put(webgui, "compression", &field("compression"));
    }
    // `$config['syslog']['nologlighttpd'] = empty($pconfig['loglighttpd'])`: false drops the element.
    flag(document.root.child_mut("syslog"), "nologlighttpd", !set("loglighttpd"));
    let sys = document.root.child_mut("system");
    put_or_remove(sys, "deployment", &field("deployment"), set("deployment"));
    {
        let webgui = sys.child_mut("webgui");
        flag(webgui, "ssl-hsts", set("ssl-hsts"));
        put_or_remove(webgui, "session_timeout", &field("session_timeout"), set("session_timeout"));
        flag(webgui, "disablehttpredirect", set("disablehttpredirect"));
        flag(webgui, "httpaccesslog", set("httpaccesslog"));
        flag(webgui, "quietlogin", set("quietlogin"));
    }
    flag(sys, "disableconsolemenu", set("disableconsolemenu"));
    flag(sys, "usevirtualterminal", set("usevirtualterminal"));
    put_or_remove(sys, "sudo_allow_wheel", &field("sudo_allow_wheel"), set("sudo_allow_wheel"));
    put_or_remove(sys, "serialspeed", &field("serialspeed"), legacy::is_numeric(&field("serialspeed")));
    flag(sys, "serialusb", set("serialusb"));
    put_or_remove(sys, "primaryconsole", &field("primaryconsole"), set("primaryconsole"));
    put_or_remove(sys, "secondaryconsole", &field("secondaryconsole"), set("secondaryconsole"));
    {
        let webgui = sys.child_mut("webgui");
        flag(webgui, "nodnsrebindcheck", set("nodnsrebindcheck"));
        flag(webgui, "nohttpreferercheck", set("nohttpreferercheck"));
        flag(webgui, "noroot", set("noroot"));
        put_or_remove(webgui, "althostnames", &field("althostnames"), set("althostnames"));
        let authmode = list(body, "authmode");
        put_or_remove(webgui, "authmode", &authmode.join(","), !authmode.is_empty());
    }
    put_or_remove(sys, "autologout", &field("autologout"), set("autologout"));
    {
        let ssh = sys.child_mut("ssh");
        // always store setting to prevent installer auto-start
        put(ssh, "noauto", "1");
        for (key, name) in [("sshinterfaces", "interfaces"), ("ssh-kex", "kex"), ("ssh-ciphers", "ciphers"), ("ssh-macs", "macs"), ("ssh-keys", "keys"), ("ssh-keysig", "keysig")] {
            // `= !empty(...) ? implode(',', ...) : null` (null is an empty element)
            put(ssh, name, &list(body, key).join(","));
        }
        put(ssh, "rekeylimit", if set("ssh-rekeylimit") { field("ssh-rekeylimit") } else { String::new() }.as_str());
        if set("enablesshd") {
            put(ssh, "enabled", "enabled");
        } else {
            remove(ssh, "enabled");
        }
    }
    put_or_remove(sys, "sudo_allow_group", &field("sudo_allow_group"), set("sudo_allow_group"));
    let tokens = list(body, "user_allow_gen_token");
    put_or_remove(sys, "user_allow_gen_token", &tokens.join(","), !tokens.is_empty());
    let ssh = sys.child_mut("ssh");
    flag(ssh, "passwordauth", set("sshpasswordauth"));
    put_or_remove(ssh, "port", &field("sshport"), set("sshport"));
    flag(ssh, "permitrootlogin", set("sshdpermitrootlogin"));
}

async fn set(app: &App, body: &Value) -> Value {
    let ciphers = if list(body, "ssl-ciphers").is_empty() { String::new() } else { configd_text(app, "system ssl ciphers").await };
    let outcome = {
        let _guard = app.inner.gate.lock().expect("lock");
        let Ok(mut document) = crate::load_config(app) else { return json!({"result": "failed"}) };
        let errors = validate(&document, body, &ciphers);
        if errors.is_empty() {
            let restart = restart_webgui(&document, body);
            write(&mut document, body);
            match crate::store_config(app, &document) {
                Ok(()) => Ok(restart),
                Err(message) => Err(vec![message]),
            }
        } else {
            Err(errors)
        }
    };
    let restart = match outcome {
        Ok(restart) => restart,
        Err(errors) => return json!({"result": "failed", "input_errors": errors}),
    };
    configd_text(app, "filter reload").await;
    configd_text(app, "service restart login").await;
    configd_text(app, "dns reload").await;
    legacy::exec("/usr/local/sbin/pluginctl", &["-c", "dns"]);
    legacy::exec("/usr/local/sbin/pluginctl", &["-c", "dhcp"]);
    configd_detached(app, "openssh restart").await;
    if restart {
        configd_detached(app, "webgui restart 3").await;
    }
    let document = crate::load_config(app).ok();
    let webgui = document.as_ref().and_then(system).and_then(|sys| sys.child("webgui"));
    json!({
        "result": "saved",
        "savemsg": SAVED,
        "restart_webgui": restart,
        "protocol": child_text(webgui, "protocol").unwrap_or_default(),
        "port": child_text(webgui, "port").unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fake_configd, send};

    const CIPHERS: &str = include_str!("../../../testdata/system/system_ssl_ciphers.txt");
    const SSH: &str = include_str!("../../../testdata/system/openssh_query.txt");

    fn reply_for(event: &str) -> &'static str {
        match event {
            "system ssl ciphers" => CIPHERS,
            "openssh query" => SSH,
            event if event.starts_with('&') => "6b3f5a2e-1c4d-4e8f-9a0b-1c2d3e4f5a6b\n",
            _ => "OK\n",
        }
    }

    const CONFIG: &str = r#"<opnsense><system><hostname>labgate</hostname><group><name>admins</name></group><webgui><protocol>https</protocol><ssl-certref>6af94c030ae05</ssl-certref></webgui><disableconsolemenu/><usevirtualterminal>1</usevirtualterminal><ssh><group>admins</group></ssh><authserver><name>lab-ldap</name><type>ldap</type></authserver></system><interfaces><lan><if>vtnet0</if><enable>1</enable><descr>LAN</descr></lan><opt9><if>lo1</if><enable>1</enable><virtual>1</virtual></opt9></interfaces><cert><refid>6af94c030ae05</refid><descr>Web GUI TLS certificate</descr><crt>x</crt><prv>y</prv></cert></opnsense>"#;

    fn full_post() -> Value {
        json!({"webguiproto": "https", "webguiport": "", "ssl-certref": "6af94c030ae05", "session_timeout": "", "compression": "", "webguiinterfaces": [],
            "ssl-ciphers": [], "deployment": "", "loglighttpd": "yes", "disableconsolemenu": "yes", "usevirtualterminal": "yes", "serialspeed": "115200",
            "primaryconsole": "video", "secondaryconsole": "", "sudo_allow_wheel": "", "sudo_allow_group": "", "althostnames": "", "authmode": [],
            "autologout": "", "enablesshd": "", "sshport": "", "sshinterfaces": [], "ssh-rekeylimit": "", "user_allow_gen_token": []})
    }

    #[tokio::test]
    async fn get_reads_pconfig_and_lists() {
        let (socket, _seen, _server) = fake_configd(reply_for, 8);
        let (app, dir) = super::super::testing::app_with(CONFIG, socket);
        let page = send(&app, "GET", "/api/core/system_advanced_admin/get", "").await;
        let p = &page["pconfig"];
        assert_eq!(p["webguiproto"], "https");
        assert_eq!(p["disableconsolemenu"], true, "an empty element is set (isset)");
        assert_eq!(p["usevirtualterminal"], true);
        assert_eq!(p["enablesshd"], Value::Null);
        assert_eq!(p["loglighttpd"], true);
        assert_eq!(p["ssh-rekeylimit"], "");
        let options = &page["options"];
        assert_eq!(options["certificates"], json!([["6af94c030ae05", "Web GUI TLS certificate"]]));
        assert_eq!(options["interfaces"], json!([["lan", "LAN"]]), "virtual interfaces are not listed");
        assert_eq!(options["authmode"], json!([["Local Database", "Local Database"], ["lab-ldap", "lab-ldap"]]));
        assert!(options["ssh_kex"].as_array().unwrap().iter().any(|kex| kex == "curve25519-sha256"));
        assert!(options["ssl_ciphers"].as_array().unwrap().iter().any(|item| item[0] == "TLS_AES_128_GCM_SHA256"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn invalid_posts_list_php_errors() {
        let (socket, _seen, _server) = fake_configd(reply_for, 8);
        let (app, dir) = super::super::testing::app_with(CONFIG, socket);
        let mut body = full_post();
        for (key, value) in [("webguiport", json!("99999")), ("webguiproto", json!("ftp")), ("althostnames", json!("ok bad_host! x")), ("sshport", json!("70000")),
            ("session_timeout", json!("-1")), ("autologout", json!("abc")), ("compression", json!("3")), ("authmode", json!(["nope"])),
            ("ssl-ciphers", json!(["TLS_AES_256_GCM_SHA384"])), ("ssh-rekeylimit", json!("2G 1h"))] {
            body[key] = value;
        }
        let failed = send(&app, "POST", "/api/core/system_advanced_admin/set", &body.to_string()).await;
        assert_eq!(failed["result"], "failed");
        assert_eq!(failed["input_errors"], json!([
            "You must specify a valid web GUI port number.",
            "You must specify a valid web GUI protocol.",
            "Alternate hostname bad_host! is not a valid hostname.",
            "You must specify a valid SSH port number.",
            "Session timeout must be an integer value.",
            "Inactivity timeout must be an integer value.",
            "Invalid compression value.",
            "Authentication server \"nope\" is invalid.",
            "Certificate Web GUI TLS certificate is not intended for server use.",
            "A TLS 1.3-compliant application MUST implement the TLS_AES_128_GCM_SHA256 according to RFC 8446.",
            "Invalid rekey limit option.",
        ]));
        assert_eq!(std::fs::read_to_string(dir.join("config.xml")).unwrap(), CONFIG);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_save_writes_like_php_and_sends_the_events() {
        let (socket, seen, _server) = fake_configd(reply_for, 16);
        let (app, dir) = super::super::testing::app_with(&CONFIG.replace("<crt>x</crt>", ""), socket);
        legacy::take_executed();
        let mut body = full_post();
        body["ssl-certref"] = json!("");
        let saved = send(&app, "POST", "/api/core/system_advanced_admin/set", &body.to_string()).await;
        assert_eq!(saved["result"], "saved", "{saved}");
        assert_eq!(saved["restart_webgui"], true, "the certificate changed");
        let xml = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        for part in ["<protocol>https</protocol>", "<port/>", "<ssl-certref/>", "<noauto>1</noauto>", "<group>admins</group>", "<disableconsolemenu>1</disableconsolemenu>",
            "<serialspeed>115200</serialspeed>", "<primaryconsole>video</primaryconsole>", "<kex/>", "<rekeylimit/>"] {
            assert!(xml.contains(part), "{part} in {xml}");
        }
        for gone in ["<syslog>\n    <nologlighttpd>", "<enabled>", "<secondaryconsole>", "<authmode>", "<sudo_allow_wheel>"] {
            assert!(!xml.contains(gone), "{gone} in {xml}");
        }
        let events = seen.lock().unwrap().clone();
        assert_eq!(events, ["filter reload", "service restart login", "dns reload", "&openssh restart", "&webgui restart 3"]);
        assert_eq!(legacy::take_executed(), ["/usr/local/sbin/pluginctl -c dns", "/usr/local/sbin/pluginctl -c dhcp"]);

        // The same post again changes nothing the web GUI uses: no restart.
        let again = send(&app, "POST", "/api/core/system_advanced_admin/set", &body.to_string()).await;
        assert_eq!(again["restart_webgui"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
