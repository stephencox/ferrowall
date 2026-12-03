//! `www/system_advanced_admin.php`: System: Settings: Administration. The GET is the page's
//! `$pconfig` and the lists it draws; the POST is its validation in its order, its writes
//! to the web GUI, console, shell, authentication, deployment and SSH settings, then its
//! steps: the filter, the login settings, the resolver, DNS and DHCP, SSH restarted
//! detached, and the web GUI restarted detached when PHP's comparison says it changed.

use ferrowall_model::gettext::Catalog;
use ferrowall_model::{sprintf, Document, Element, Error};
use serde_json::{json, Map, Value};

use super::legacy::{isset, section, set, unset, Page, Saved, Step, Visit};
use super::legacy_util::{empty, is_hostname, list, text};

pub const PAGE: Page = Page {
    name: "system_advanced_admin.php",
    get,
    post,
    prefetch: &["system ssl ciphers"],
    reads: false,
};

/// The SSH rekey limits the page offers, by value.
const REKEY_LIMITS: [&str; 8] = [
    "",
    "default 60s",
    "default 600s",
    "512M 60s",
    "512M 600s",
    "512M 1h",
    "1G 60s",
    "1G 1h",
];

fn child<'a>(element: Option<&'a Element>, key: &str) -> Option<&'a Element> {
    element.and_then(|element| element.child(key))
}

fn value(element: Option<&Element>, key: &str) -> Option<String> {
    child(element, key).map(Element::text)
}

/// A set value: present, and not empty or "0".
fn filled(element: Option<&Element>, key: &str) -> Option<String> {
    value(element, key).filter(|value| !value.is_empty() && value != "0")
}

/// A setting split into a list, empty when unset or empty.
fn split(value: Option<String>, separator: char) -> Vec<String> {
    value
        .filter(|value| !value.is_empty() && value != "0")
        .map(|value| value.split(separator).map(String::from).collect())
        .unwrap_or_default()
}

fn configd_json(visit: &Visit, action: &str) -> Value {
    serde_json::from_str(&visit.configd(action)).unwrap_or(Value::Null)
}

/// `listServers('WebGui')`: the local database and every configured server with a type
/// and a name.
fn auth_servers(doc: &Document) -> Vec<String> {
    let mut servers = vec!["Local Database".to_string()];
    if let Some(system) = doc.root.child("system") {
        for server in system.children_named("authserver") {
            let kind = filled(Some(server), "type");
            let name = filled(Some(server), "name");
            if let (Some(_), Some(name)) = (kind, name) {
                if !servers.contains(&name) {
                    servers.push(name);
                }
            }
        }
    }
    servers
}

/// `get_configured_interface_with_descr()`: enabled, not virtual, by description.
fn interfaces(doc: &Document) -> Vec<Value> {
    let Some(interfaces) = doc.root.child("interfaces") else {
        return Vec::new();
    };
    interfaces
        .elements()
        .filter(|node| node.child("enable").is_some() && filled(Some(node), "virtual").is_none())
        .map(|node| {
            let descr = filled(Some(node), "descr").unwrap_or_else(|| node.name.to_uppercase());
            json!({"name": node.name, "descr": descr})
        })
        .collect()
}

/// The page's `$pconfig`, as its GET builds it.
fn pconfig(doc: &Document) -> Map<String, Value> {
    let system = doc.root.child("system");
    let webgui = child(system, "webgui");
    let ssh = child(system, "ssh");
    let isset_in = |element: Option<&Element>, key: &str| element.is_some_and(|e| isset(e, key));
    let mut p = Map::new();
    p.insert(
        "webguiinterfaces".into(),
        json!(split(value(webgui, "interfaces"), ',')),
    );
    p.insert(
        "authmode".into(),
        json!(split(value(webgui, "authmode"), ',')),
    );
    p.insert(
        "session_timeout".into(),
        json!(filled(webgui, "session_timeout")),
    );
    p.insert("webguiproto".into(), json!(value(webgui, "protocol")));
    p.insert("webguiport".into(), json!(value(webgui, "port")));
    p.insert("ssl-certref".into(), json!(value(webgui, "ssl-certref")));
    p.insert("compression".into(), json!(value(webgui, "compression")));
    p.insert(
        "ssl-ciphers".into(),
        json!(split(value(webgui, "ssl-ciphers"), ':')),
    );
    for key in [
        "ssl-hsts",
        "disablehttpredirect",
        "httpaccesslog",
        "nodnsrebindcheck",
        "nohttpreferercheck",
        "noroot",
        "quietlogin",
    ] {
        p.insert(key.into(), json!(isset_in(webgui, key)));
    }
    p.insert(
        "disableconsolemenu".into(),
        json!(isset_in(system, "disableconsolemenu")),
    );
    p.insert(
        "usevirtualterminal".into(),
        json!(isset_in(system, "usevirtualterminal")),
    );
    p.insert(
        "sudo_allow_wheel".into(),
        json!(value(system, "sudo_allow_wheel")),
    );
    p.insert(
        "sudo_allow_group".into(),
        json!(value(system, "sudo_allow_group")),
    );
    let tokens: Vec<String> = value(system, "user_allow_gen_token")
        .map(|v| v.split(',').map(String::from).collect())
        .unwrap_or_default();
    p.insert("user_allow_gen_token".into(), json!(tokens));
    p.insert("althostnames".into(), json!(value(webgui, "althostnames")));
    p.insert("serialspeed".into(), json!(value(system, "serialspeed")));
    p.insert(
        "serialusb".into(),
        json!(filled(system, "serialusb").is_some()),
    );
    p.insert(
        "primaryconsole".into(),
        json!(value(system, "primaryconsole")),
    );
    p.insert(
        "secondaryconsole".into(),
        json!(value(system, "secondaryconsole")),
    );
    p.insert("autologout".into(), json!(value(system, "autologout")));
    ssh_pconfig(ssh, &mut p);
    p.insert(
        "deployment".into(),
        json!(value(system, "deployment").unwrap_or_default()),
    );
    let syslog = doc.root.child("syslog");
    p.insert(
        "loglighttpd".into(),
        json!(filled(syslog, "nologlighttpd").is_none()),
    );
    p
}

/// The SSH half of `$pconfig`.
fn ssh_pconfig(ssh: Option<&Element>, p: &mut Map<String, Value>) {
    let isset_in = |element: Option<&Element>, key: &str| element.is_some_and(|e| isset(e, key));
    p.insert("enablesshd".into(), json!(value(ssh, "enabled")));
    p.insert("sshport".into(), json!(value(ssh, "port")));
    p.insert(
        "sshinterfaces".into(),
        json!(split(value(ssh, "interfaces"), ',')),
    );
    for (field, key) in [
        ("ssh-kex", "kex"),
        ("ssh-ciphers", "ciphers"),
        ("ssh-macs", "macs"),
        ("ssh-keys", "keys"),
        ("ssh-keysig", "keysig"),
    ] {
        p.insert(field.into(), json!(split(value(ssh, key), ',')));
    }
    p.insert(
        "ssh-rekeylimit".into(),
        json!(filled(ssh, "rekeylimit").unwrap_or_default()),
    );
    p.insert(
        "sshpasswordauth".into(),
        json!(isset_in(ssh, "passwordauth")),
    );
    p.insert(
        "sshdpermitrootlogin".into(),
        json!(isset_in(ssh, "permitrootlogin")),
    );
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let doc: &Document = visit.doc;
    let mut p = pconfig(doc);
    let certs: Vec<Value> = doc
        .root
        .children_named("cert")
        .map(|cert| json!({"refid": value(Some(cert), "refid"), "descr": value(Some(cert), "descr")}))
        .collect();
    // Without a certificate, or a protocol, the page offers HTTP.
    let webgui = child(doc.root.child("system"), "webgui");
    if certs.is_empty() || filled(webgui, "protocol").is_none() {
        p.insert("webguiproto".into(), json!("http"));
    }
    let groups: Vec<String> = doc
        .root
        .child("system")
        .map(|system| {
            system
                .children_named("group")
                .filter_map(|group| value(Some(group), "name"))
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({
        "pconfig": p,
        "interfaces": interfaces(doc),
        "certs": certs,
        "authmodes": auth_servers(doc),
        "ciphers": configd_json(visit, "system ssl ciphers"),
        "ssh": configd_json(visit, "openssh query"),
        "groups": groups,
        "rekey_limits": REKEY_LIMITS,
    }))
}

/// `is_port()` (`Util::isPort($port, false)`): 1 to 65535, or a service's name.
fn is_port(visit: &Visit, port: &str) -> bool {
    if port.is_empty() {
        return false;
    }
    let numeric = port.bytes().all(|byte| byte.is_ascii_digit())
        && port
            .parse::<u32>()
            .is_ok_and(|number| (1..=65535).contains(&number));
    numeric
        || visit.state.system.services().lines().any(|line| {
            let line = line.split('#').next().unwrap_or("");
            let mut words = line.split_whitespace();
            let name = words.next();
            let aliases: Vec<&str> = words.skip(1).collect();
            name == Some(port) || aliases.contains(&port)
        })
}

/// `is_numeric($value) && $value > 0`.
fn positive_number(text: &str) -> bool {
    text.trim()
        .parse::<f64>()
        .is_ok_and(|number| number.is_finite() && number > 0.0)
}

/// `cert_get_purpose($crt)['server']`: whether the certificate is for TLS servers.
fn for_servers(crt: &str) -> bool {
    // base64_decode() as PHP reads it: whitespace and line breaks in the stored value
    // are skipped.
    let Some(pem) = crate::php::base64_decode(crt) else {
        return false;
    };
    let Ok((_, pem)) = x509_parser::pem::parse_x509_pem(&pem) else {
        return false;
    };
    let Ok(cert) = pem.parse_x509() else {
        return false;
    };
    cert.extended_key_usage()
        .ok()
        .flatten()
        .is_some_and(|usage| usage.value.server_auth)
}

/// The certificate check: the chosen certificate must be for servers.
fn check_certificate(doc: &Document, catalog: &Catalog, certref: &str, errors: &mut Vec<String>) {
    for cert in doc.root.children_named("cert") {
        if value(Some(cert), "refid").as_deref() == Some(certref) {
            if !for_servers(&value(Some(cert), "crt").unwrap_or_default()) {
                // 26.7.10: the message translated, then formatted.
                errors.push(sprintf(
                    catalog.gettext("Certificate %s is not intended for server use."),
                    &[&value(Some(cert), "descr").unwrap_or_default()],
                ));
            }
            return;
        }
    }
}

/// The TLS 1.3 check: choosing any TLS 1.3 cipher needs TLS_AES_128_GCM_SHA256 too.
fn misses_aes128(visit: &Visit, chosen: &[String]) -> bool {
    let Value::Object(ciphers) = configd_json(visit, "system ssl ciphers") else {
        return false;
    };
    let tls13 = ciphers.iter().any(|(cipher, settings)| {
        settings.get("version").and_then(Value::as_str) == Some("TLSv1.3")
            && chosen.contains(cipher)
    });
    tls13
        && !chosen
            .iter()
            .any(|cipher| cipher == "TLS_AES_128_GCM_SHA256")
}

fn validate(visit: &Visit, post: &Value) -> Vec<String> {
    let catalog = visit.catalog;
    let mut errors: Vec<String> = Vec::new();
    let has = |name: &str| !empty(post.get(name));
    if has("webguiport") && !is_port(visit, &text(post, "webguiport")) {
        errors.push(
            catalog
                .gettext("You must specify a valid web GUI port number.")
                .into(),
        );
    }
    let proto = text(post, "webguiproto");
    if !has("webguiproto") || !["http", "https"].contains(&proto.as_str()) {
        errors.push(
            catalog
                .gettext("You must specify a valid web GUI protocol.")
                .into(),
        );
    }
    if has("althostnames") {
        for host in text(post, "althostnames").split(' ') {
            if !is_hostname(host) {
                errors.push(sprintf(
                    catalog.gettext("Alternate hostname %s is not a valid hostname."),
                    &[&crate::mvc::response::htmlspecialchars_quotes(host)],
                ));
            }
        }
    }
    if has("sshport") && !is_port(visit, &text(post, "sshport")) {
        errors.push(
            catalog
                .gettext("You must specify a valid SSH port number.")
                .into(),
        );
    }
    if has("session_timeout") && !positive_number(&text(post, "session_timeout")) {
        errors.push(
            catalog
                .gettext("Session timeout must be an integer value.")
                .into(),
        );
    }
    if has("autologout") && !positive_number(&text(post, "autologout")) {
        errors.push(
            catalog
                .gettext("Inactivity timeout must be an integer value.")
                .into(),
        );
    }
    if has("compression") && !["1", "5", "9"].contains(&text(post, "compression").as_str()) {
        errors.push(catalog.gettext("Invalid compression value.").into());
    }
    let servers = auth_servers(visit.doc);
    for mode in list(post, "authmode") {
        if !servers.contains(&mode) {
            errors.push(sprintf(
                catalog.gettext("Authentication server \"%s\" is invalid."),
                &[&mode],
            ));
        }
    }
    if has("ssl-certref") {
        check_certificate(
            visit.doc,
            visit.catalog,
            &text(post, "ssl-certref"),
            &mut errors,
        );
    }
    let chosen = list(post, "ssl-ciphers");
    if !chosen.is_empty() && misses_aes128(visit, &chosen) {
        errors.push(
            catalog
                .gettext("A TLS 1.3-compliant application MUST implement the TLS_AES_128_GCM_SHA256 according to RFC 8446.")
                .into(),
        );
    }
    if has("ssh-rekeylimit") && !REKEY_LIMITS.contains(&text(post, "ssh-rekeylimit").as_str()) {
        errors.push(catalog.gettext("Invalid rekey limit option.").into());
    }
    errors
}

/// `$a != $b` for a config value and a posted one: missing is null, and null equals "".
fn differs(config: Option<String>, posted: Option<String>) -> bool {
    config.unwrap_or_default() != posted.unwrap_or_default()
}

/// `$restart_webgui`: PHP's comparison of the web GUI settings before the writes.
fn restart_needed(doc: &Document, post: &Value, ciphers: &str, interfaces: &str) -> bool {
    let text_of = |name: &str| post.get(name).map(crate::php::string);
    let system = doc.root.child("system");
    let webgui = child(system, "webgui");
    let syslog = doc.root.child("syslog");
    let on = |element: Option<&Element>, key: &str| filled(element, key).is_some();
    let posted = |name: &str| !empty(post.get(name));
    differs(value(webgui, "protocol"), text_of("webguiproto"))
        || differs(value(webgui, "session_timeout"), text_of("session_timeout"))
        || differs(value(webgui, "port"), text_of("webguiport"))
        || differs(value(webgui, "ssl-certref"), text_of("ssl-certref"))
        || differs(value(webgui, "compression"), text_of("compression"))
        || differs(value(webgui, "ssl-ciphers"), Some(ciphers.to_string()))
        || differs(value(webgui, "interfaces"), Some(interfaces.to_string()))
        || on(webgui, "noroot") != posted("noroot")
        || posted("httpaccesslog") != on(webgui, "httpaccesslog")
        || posted("ssl-hsts") != on(webgui, "ssl-hsts")
        || posted("disablehttpredirect") != on(webgui, "disablehttpredirect")
        || differs(value(system, "deployment"), text_of("deployment"))
        || on(syslog, "nologlighttpd") == posted("loglighttpd")
}

/// `!empty($pconfig[$name])` sets `$element[$key] = true`, else unsets it.
fn flag(element: &mut Element, post: &Value, name: &str, key: &str) {
    if empty(post.get(name)) {
        unset(element, key);
    } else {
        set(element, key, "1");
    }
}

/// `!empty($pconfig[$name])` sets `$element[$key]` to the posted value, else unsets it.
fn setting(element: &mut Element, post: &Value, name: &str, key: &str) {
    if empty(post.get(name)) {
        unset(element, key);
    } else {
        set(element, key, &text(post, name));
    }
}

/// The section `key` inside `parent`, made at its end when missing.
fn inner<'a>(parent: &'a mut Element, key: &str) -> &'a mut Element {
    if parent.child(key).is_none() {
        parent.append_element(key);
    }
    parent.child_mut(key).expect("made above")
}

/// The web GUI's settings, in the order the page assigns them.
fn write_webgui(system: &mut Element, post: &Value, ciphers: &str, interfaces: &str) {
    let webgui = inner(system, "webgui");
    set(webgui, "protocol", &text(post, "webguiproto"));
    set(webgui, "port", &text(post, "webguiport"));
    set(webgui, "ssl-certref", &text(post, "ssl-certref"));
    set(webgui, "ssl-ciphers", ciphers);
    set(webgui, "interfaces", interfaces);
    set(webgui, "compression", &text(post, "compression"));
}

/// Deployment, HSTS and the console and shell settings, in the page's order.
fn write_system(system: &mut Element, post: &Value) {
    setting(system, post, "deployment", "deployment");
    let webgui = inner(system, "webgui");
    flag(webgui, post, "ssl-hsts", "ssl-hsts");
    setting(webgui, post, "session_timeout", "session_timeout");
    flag(webgui, post, "disablehttpredirect", "disablehttpredirect");
    flag(webgui, post, "httpaccesslog", "httpaccesslog");
    flag(webgui, post, "quietlogin", "quietlogin");
    flag(system, post, "disableconsolemenu", "disableconsolemenu");
    flag(system, post, "usevirtualterminal", "usevirtualterminal");
    setting(system, post, "sudo_allow_wheel", "sudo_allow_wheel");
    let speed = text(post, "serialspeed");
    if speed.trim().parse::<f64>().is_ok() {
        set(system, "serialspeed", &speed);
    } else {
        unset(system, "serialspeed");
    }
    flag(system, post, "serialusb", "serialusb");
    setting(system, post, "primaryconsole", "primaryconsole");
    setting(system, post, "secondaryconsole", "secondaryconsole");
    let webgui = inner(system, "webgui");
    flag(webgui, post, "nodnsrebindcheck", "nodnsrebindcheck");
    flag(webgui, post, "nohttpreferercheck", "nohttpreferercheck");
    flag(webgui, post, "noroot", "noroot");
    setting(webgui, post, "althostnames", "althostnames");
    let modes = list(post, "authmode");
    if modes.is_empty() {
        unset(webgui, "authmode");
    } else {
        set(webgui, "authmode", &modes.join(","));
    }
    setting(system, post, "autologout", "autologout");
}

/// The SSH settings and the two that sit between them in the page, in its order.
fn write_ssh(system: &mut Element, post: &Value) {
    let ssh = inner(system, "ssh");
    // Always stored, so the installer doesn't start on its own.
    set(ssh, "noauto", "1");
    // `= !empty(...) ? implode(...) : null`: a null is an empty element.
    for (name, key) in [
        ("sshinterfaces", "interfaces"),
        ("ssh-kex", "kex"),
        ("ssh-ciphers", "ciphers"),
        ("ssh-macs", "macs"),
        ("ssh-keys", "keys"),
        ("ssh-keysig", "keysig"),
    ] {
        set(ssh, key, &list(post, name).join(","));
    }
    set(ssh, "rekeylimit", &text(post, "ssh-rekeylimit"));
    if empty(post.get("enablesshd")) {
        unset(ssh, "enabled");
    } else {
        set(ssh, "enabled", "enabled");
    }
    setting(system, post, "sudo_allow_group", "sudo_allow_group");
    let tokens = list(post, "user_allow_gen_token");
    if tokens.is_empty() {
        unset(system, "user_allow_gen_token");
    } else {
        set(system, "user_allow_gen_token", &tokens.join(","));
    }
    let ssh = inner(system, "ssh");
    flag(ssh, post, "sshpasswordauth", "passwordauth");
    setting(ssh, post, "sshport", "port");
    flag(ssh, post, "sshdpermitrootlogin", "permitrootlogin");
}

/// The address the page sends the browser to after a web GUI restart.
fn reload_url(host: &str, protocol: &str, port: &str) -> String {
    let host = if host.contains(']') {
        let parts: Vec<&str> = host.split(']').collect();
        let kept = if parts.len() > 1 {
            &parts[..parts.len() - 1]
        } else {
            &parts[..]
        };
        format!("[{}]", kept.join(":").replace(['[', ']'], ""))
    } else {
        host.split(':').next().unwrap_or("").to_string()
    };
    if port.is_empty() {
        format!("{protocol}://{host}/system_advanced_admin.php")
    } else {
        format!("{protocol}://{host}:{port}/system_advanced_admin.php")
    }
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let errors = validate(visit, post);
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let interfaces = list(post, "webguiinterfaces").join(",");
    let ciphers = list(post, "ssl-ciphers").join(":");
    let restart = restart_needed(visit.doc, post, &ciphers, &interfaces);
    write_webgui(section(visit.doc, "system"), post, &ciphers, &interfaces);
    let syslog = section(visit.doc, "syslog");
    // `= empty(...)`: true is written as 1, false not at all.
    if empty(post.get("loglighttpd")) {
        set(syslog, "nologlighttpd", "1");
    } else {
        unset(syslog, "nologlighttpd");
    }
    let system = section(visit.doc, "system");
    write_system(system, post);
    write_ssh(system, post);
    let restart_url = restart.then(|| {
        let webgui = system.child("webgui");
        reload_url(
            visit.host,
            &value(webgui, "protocol").unwrap_or_default(),
            &value(webgui, "port").unwrap_or_default(),
        )
    });
    let mut steps = vec![
        Step::configd("filter reload", &[]),
        // 26.7.10: configd's actions, no longer the PHP functions.
        Step::configd("service restart login", &[]),
        Step::configd("dns reload", &[]),
        Step::configd("plugins configure dns", &[]),
        Step::configd("plugins configure dhcp", &[]),
        Step::detached("openssh restart"),
    ];
    if restart {
        steps.push(Step::detached("webgui restart 3"));
    }
    let (message, args) = std_save_message(visit.doc);
    Saved::Done {
        message,
        args,
        steps,
        extra: Map::from_iter([("restart_url".to_string(), json!(restart_url))]),
    }
}

/// `get_std_save_message()`: with an HA peer, a reminder to update it.
pub fn std_save_message(doc: &Document) -> (&'static str, Vec<String>) {
    let peer = filled(doc.root.child("hasync"), "synchronizetoip").is_some();
    if peer {
        (
            "The changes have been applied successfully, remember to update your backup server in %sSystem: High availability: status%s",
            vec!["<a href=\"/ui/core/hasync_status\">".into(), "</a>".into()],
        )
    } else {
        ("The changes have been applied successfully.", Vec::new())
    }
}
