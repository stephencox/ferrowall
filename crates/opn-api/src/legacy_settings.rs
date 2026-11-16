//! Legacy system administration, miscellaneous, NTP, and OpenDNS pages.
//!
//! These screens write `config.xml` directly. Each save validates, leaves the
//! rest of the file in place, renders a short text file, then sends the same
//! configd events the PHP page sends. Nothing on this host is restarted.

use serde_json::{json, Map, Value};

use super::{
    configd, drop_system_child, hostname_ok, interface_names, ip_ok, json_text, load_config,
    put_system_text, store_config, write_render, App, Json,
};
use opn_model::Document;

const ADMIN_EVENTS: &[&str] = &[
    "filter reload",
    "service restart login",
    "dns reload",
    "plugins configure dns",
    "plugins configure dhcp",
    "openssh restart",
];
const MISC_EVENTS: &[&str] = &[
    "dns reload",
    "cron restart",
    "service restart powerd",
    "service restart kernel",
];
const NTP_EVENTS: &[&str] = &["service restart ntpd", "cron restart"];
const GPS_EVENTS: &[&str] = &["service restart ntpd"];
const OPENDNS_EVENTS: &[&str] = &["dns reload", "plugins configure dhcp"];
const OPENDNS_V4: &[&str] = &["208.67.222.222", "208.67.220.220"];
const OPENDNS_V6: &[&str] = &["2620:119:35::35", "2620:119:53::53"];
const POWER_MODES: &[&str] = &["hadp", "adp", "min", "max"];
const CRYPTO_MODULES: &[&str] = &[
    "aesni", "cryptodev", "padlock", "via", "safe", "hifn", "ubsec", "glxsb", "qat", "ccr",
];
const THERMAL_MODULES: &[&str] = &["coretemp", "amdtemp"];

pub fn administration_get(app: &App) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    Json(json!({"administration": administration_view(&document)}))
}

pub async fn administration_set(app: &App, body: Option<&Value>) -> Json<Value> {
    let Some(map) = object(body, "administration") else {
        return Json(json!({"result": "failed"}));
    };
    let (rendered, restart_web) = {
        let _guard = app.inner.gate.lock().expect("lock");
        let mut document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
        };
        let problems = administration_problems(map);
        if !problems.is_empty() {
            return Json(json!({"result": "failed", "validations": problems}));
        }
        let restart_web = webgui_changed(&document, map);
        apply_administration(&mut document, map);
        if let Err(message) = store_config(app, &document) {
            return Json(json!({"result": "failed", "errorMessage": message}));
        }
        (administration_render(&document), restart_web)
    };
    let mut events: Vec<&str> = ADMIN_EVENTS.to_vec();
    if restart_web {
        events.push("webgui restart 3");
    }
    commit(app, "administration.txt", &rendered, &events).await
}

pub fn miscellaneous_get(app: &App) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    Json(json!({"miscellaneous": miscellaneous_view(&document)}))
}

pub async fn miscellaneous_set(app: &App, body: Option<&Value>) -> Json<Value> {
    let Some(map) = object(body, "miscellaneous") else {
        return Json(json!({"result": "failed"}));
    };
    let rendered = {
        let _guard = app.inner.gate.lock().expect("lock");
        let mut document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
        };
        let problems = miscellaneous_problems(map);
        if !problems.is_empty() {
            return Json(json!({"result": "failed", "validations": problems}));
        }
        apply_miscellaneous(&mut document, map);
        if let Err(message) = store_config(app, &document) {
            return Json(json!({"result": "failed", "errorMessage": message}));
        }
        miscellaneous_render(&document)
    };
    commit(app, "miscellaneous.txt", &rendered, MISC_EVENTS).await
}

pub fn ntp_general_get(app: &App) -> Json<Value> {
    section_get(app, "ntpd", ntp_general_view)
}

pub async fn ntp_general_set(app: &App, body: Option<&Value>) -> Json<Value> {
    let Some(map) = object(body, "ntpd") else {
        return Json(json!({"result": "failed"}));
    };
    let rendered = {
        let _guard = app.inner.gate.lock().expect("lock");
        let mut document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
        };
        let problems = ntp_general_problems(map, &interface_names(&document));
        if !problems.is_empty() {
            return Json(json!({"result": "failed", "validations": problems}));
        }
        apply_ntp_general(&mut document, map);
        if let Err(message) = store_config(app, &document) {
            return Json(json!({"result": "failed", "errorMessage": message}));
        }
        ntp_render(&document)
    };
    commit(app, "ntpd-general.txt", &rendered, NTP_EVENTS).await
}

pub fn ntp_gps_get(app: &App) -> Json<Value> {
    section_get(app, "gps", |document| nested_view(document, "gps", &["port", "type", "speed", "stratum", "refid", "initcmd"]))
}

pub async fn ntp_gps_set(app: &App, body: Option<&Value>) -> Json<Value> {
    clock_set(app, body, "gps", &["port", "type", "speed", "stratum", "refid"], true).await
}

pub fn ntp_pps_get(app: &App) -> Json<Value> {
    section_get(app, "pps", |document| nested_view(document, "pps", &["port", "fudge1", "stratum", "refid"]))
}

pub async fn ntp_pps_set(app: &App, body: Option<&Value>) -> Json<Value> {
    clock_set(app, body, "pps", &["port", "fudge1", "stratum", "refid"], false).await
}

pub fn opendns_get(app: &App) -> Json<Value> {
    section_get(app, "opendns", opendns_view)
}

pub async fn opendns_set(app: &App, body: Option<&Value>) -> Json<Value> {
    let Some(map) = object(body, "opendns") else {
        return Json(json!({"result": "failed"}));
    };
    let rendered = {
        let _guard = app.inner.gate.lock().expect("lock");
        let mut document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
        };
        let problems = opendns_problems(map);
        if !problems.is_empty() {
            return Json(json!({"result": "failed", "validations": problems}));
        }
        apply_opendns(&mut document, map);
        if let Err(message) = store_config(app, &document) {
            return Json(json!({"result": "failed", "errorMessage": message}));
        }
        opendns_render(&document)
    };
    commit(app, "opendns.txt", &rendered, OPENDNS_EVENTS).await
}

fn section_get(app: &App, root: &str, view: fn(&Document) -> Value) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    Json(json!({ root: view(&document) }))
}

async fn clock_set(
    app: &App,
    body: Option<&Value>,
    name: &str,
    fields: &[&str],
    gps: bool,
) -> Json<Value> {
    let Some(map) = object(body, name) else {
        return Json(json!({"result": "failed"}));
    };
    let rendered = {
        let _guard = app.inner.gate.lock().expect("lock");
        let mut document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
        };
        let stratum = json_text(map.get("stratum"));
        if !stratum.is_empty() && !int_in(&stratum, 0, 16) {
            return Json(json!({
                "result": "failed",
                "validations": { format!("{name}.stratum"): "Clock stratum must be a number in the range 0..16" }
            }));
        }
        apply_clock(&mut document, name, map, fields, gps);
        if let Err(message) = store_config(app, &document) {
            return Json(json!({"result": "failed", "errorMessage": message}));
        }
        clock_render(&document, name)
    };
    commit(app, &format!("ntpd-{name}.txt"), &rendered, GPS_EVENTS).await
}

async fn commit(app: &App, file: &str, text: &str, events: &[&str]) -> Json<Value> {
    if let Err(message) = write_render(app, file, text) {
        return Json(json!({"result": "saved", "status": "failed", "status_msg": message}));
    }
    for event in events {
        if let Err(message) = configd::run(&app.inner.configd_socket, event).await {
            return Json(json!({
                "result": "saved",
                "status": "failed",
                "status_msg": message,
                "event": event
            }));
        }
    }
    Json(json!({
        "result": "saved",
        "status": "ok",
        "event": events.first().copied().unwrap_or("")
    }))
}

fn object<'a>(body: Option<&'a Value>, key: &str) -> Option<&'a Map<String, Value>> {
    body.and_then(|value| value.get(key)).and_then(Value::as_object)
}

fn administration_view(document: &Document) -> Value {
    let proto = text_at(document, &["system", "webgui"], "protocol");
    let proto = if proto.is_empty() { "https".to_string() } else { proto };
    json!({
        "webguiproto": proto,
        "webguiport": text_at(document, &["system", "webgui"], "port"),
        "session_timeout": text_at(document, &["system", "webgui"], "session_timeout"),
        "althostnames": text_at(document, &["system", "webgui"], "althostnames"),
        "compression": text_at(document, &["system", "webgui"], "compression"),
        "sshport": text_at(document, &["system", "ssh"], "port"),
        "enablesshd": if text_at(document, &["system", "ssh"], "enabled").is_empty() { "0" } else { "1" },
        "sshpasswordauth": flag_text(text_at(document, &["system", "ssh"], "passwordauth")),
        "permitrootlogin": flag_text(text_at(document, &["system", "ssh"], "permitrootlogin")),
        "autologout": text_at(document, &["system"], "autologout"),
    })
}

fn administration_problems(map: &Map<String, Value>) -> Map<String, Value> {
    let mut problems = Map::new();
    let proto = json_text(map.get("webguiproto"));
    if proto != "http" && proto != "https" {
        problems.insert(
            "administration.webguiproto".into(),
            json!("You must specify a valid web GUI protocol."),
        );
    }
    let port = json_text(map.get("webguiport"));
    if !port.is_empty() && !port_ok(&port) {
        problems.insert(
            "administration.webguiport".into(),
            json!("You must specify a valid web GUI port number."),
        );
    }
    let sshport = json_text(map.get("sshport"));
    if !sshport.is_empty() && !port_ok(&sshport) {
        problems.insert(
            "administration.sshport".into(),
            json!("You must specify a valid SSH port number."),
        );
    }
    for (field, message) in [
        ("session_timeout", "Session timeout must be an integer value."),
        ("autologout", "Inactivity timeout must be an integer value."),
    ] {
        let value = json_text(map.get(field));
        if !value.is_empty() && !positive_int(&value) {
            problems.insert(format!("administration.{field}"), json!(message));
        }
    }
    let hosts = json_text(map.get("althostnames"));
    if hosts.split_whitespace().any(|host| !hostname_ok(host)) {
        problems.insert(
            "administration.althostnames".into(),
            json!("Alternate hostname is not a valid hostname."),
        );
    }
    let compression = json_text(map.get("compression"));
    if !compression.is_empty() && !matches!(compression.as_str(), "1" | "5" | "9") {
        problems.insert("administration.compression".into(), json!("Invalid compression value."));
    }
    problems
}

fn webgui_changed(document: &Document, map: &Map<String, Value>) -> bool {
    text_at(document, &["system", "webgui"], "protocol") != json_text(map.get("webguiproto"))
        || text_at(document, &["system", "webgui"], "port") != json_text(map.get("webguiport"))
}

fn apply_administration(document: &mut Document, map: &Map<String, Value>) {
    put_nested(document, &["system", "webgui"], "protocol", &json_text(map.get("webguiproto")));
    set_or_drop_nested(document, &["system", "webgui"], "port", &json_text(map.get("webguiport")));
    set_or_drop_nested(
        document,
        &["system", "webgui"],
        "session_timeout",
        &json_text(map.get("session_timeout")),
    );
    set_or_drop_nested(
        document,
        &["system", "webgui"],
        "althostnames",
        &json_text(map.get("althostnames")),
    );
    set_or_drop_nested(
        document,
        &["system", "webgui"],
        "compression",
        &json_text(map.get("compression")),
    );
    set_or_drop(document, "autologout", &json_text(map.get("autologout")));
    if json_text(map.get("enablesshd")) == "1" {
        put_nested(document, &["system", "ssh"], "enabled", "enabled");
    } else {
        drop_nested(document, &["system", "ssh"], "enabled");
    }
    set_or_drop_nested(document, &["system", "ssh"], "port", &json_text(map.get("sshport")));
    set_flag_nested(document, &["system", "ssh"], "passwordauth", json_text(map.get("sshpasswordauth")) == "1");
    set_flag_nested(document, &["system", "ssh"], "permitrootlogin", json_text(map.get("permitrootlogin")) == "1");
}

fn administration_render(document: &Document) -> String {
    let view = administration_view(document);
    format!(
        "# administration\nprotocol {}\nport {}\n",
        json_text(view.get("webguiproto")),
        json_text(view.get("webguiport"))
    )
}

fn miscellaneous_view(document: &Document) -> Value {
    let system = document.root.child("system");
    let text = |name: &str| {
        system.and_then(|node| node.child(name)).map(|node| node.text()).unwrap_or_default()
    };
    let mode = |name: &str| {
        let value = text(name);
        if value.is_empty() { "hadp".into() } else { value }
    };
    json!({
        "powerd_enable": flag_text(text("powerd_enable")),
        "powerd_ac_mode": mode("powerd_ac_mode"),
        "powerd_battery_mode": mode("powerd_battery_mode"),
        "powerd_normal_mode": mode("powerd_normal_mode"),
        "crypto_hardware": text("crypto_hardware"),
        "thermal_hardware": text("thermal_hardware"),
        "use_mfs_var": flag_text(text("use_mfs_var")),
        "max_mfs_var": text("max_mfs_var"),
        "use_mfs_tmp": flag_text(text("use_mfs_tmp")),
        "max_mfs_tmp": text("max_mfs_tmp"),
        "use_swap_file": if text("use_swap_file").is_empty() { "0" } else { "1" },
        "disablebeep": flag_text(text("disablebeep")),
    })
}

fn miscellaneous_problems(map: &Map<String, Value>) -> Map<String, Value> {
    let mut problems = Map::new();
    for field in ["powerd_ac_mode", "powerd_battery_mode", "powerd_normal_mode"] {
        let value = json_text(map.get(field));
        if !value.is_empty() && !POWER_MODES.contains(&value.as_str()) {
            problems.insert(
                format!("miscellaneous.{field}"),
                json!("Please select a valid power mode."),
            );
        }
    }
    let crypto = json_text(map.get("crypto_hardware"));
    if crypto.split(',').map(str::trim).filter(|part| !part.is_empty()).any(|part| !CRYPTO_MODULES.contains(&part)) {
        problems.insert(
            "miscellaneous.crypto_hardware".into(),
            json!("Please select a valid Cryptographic Accelerator."),
        );
    }
    let thermal = json_text(map.get("thermal_hardware"));
    if !thermal.is_empty() && !THERMAL_MODULES.contains(&thermal.as_str()) {
        problems.insert(
            "miscellaneous.thermal_hardware".into(),
            json!("Please select a valid Thermal Hardware Sensor."),
        );
    }
    for field in ["max_mfs_var", "max_mfs_tmp"] {
        let value = json_text(map.get(field));
        if !value.is_empty() && !int_in(&value, 0, 100) {
            problems.insert(
                format!("miscellaneous.{field}"),
                json!("Memory usage percentage out of bounds."),
            );
        }
    }
    problems
}

fn apply_miscellaneous(document: &mut Document, map: &Map<String, Value>) {
    set_flag(document, "powerd_enable", json_text(map.get("powerd_enable")) == "1");
    for field in ["powerd_ac_mode", "powerd_battery_mode", "powerd_normal_mode"] {
        let value = json_text(map.get(field));
        let stored = if value.is_empty() { "hadp" } else { value.as_str() };
        put_system_text(document, field, stored);
    }
    set_or_drop(document, "crypto_hardware", &json_text(map.get("crypto_hardware")));
    set_or_drop(document, "thermal_hardware", &json_text(map.get("thermal_hardware")));
    set_flag(document, "use_mfs_var", json_text(map.get("use_mfs_var")) == "1");
    set_or_drop(document, "max_mfs_var", &json_text(map.get("max_mfs_var")));
    set_flag(document, "use_mfs_tmp", json_text(map.get("use_mfs_tmp")) == "1");
    set_or_drop(document, "max_mfs_tmp", &json_text(map.get("max_mfs_tmp")));
    if json_text(map.get("use_swap_file")) == "1" {
        put_system_text(document, "use_swap_file", "2048");
    } else {
        drop_system_child(document, "use_swap_file");
    }
    set_flag(document, "disablebeep", json_text(map.get("disablebeep")) == "1");
}

fn miscellaneous_render(document: &Document) -> String {
    let view = miscellaneous_view(document);
    format!(
        "# miscellaneous\npowerd {}\nswap {}\n",
        json_text(view.get("powerd_ac_mode")),
        json_text(view.get("use_swap_file"))
    )
}

fn ntp_general_view(document: &Document) -> Value {
    json!({
        "timeservers": text_at(document, &["system"], "timeservers"),
        "orphan": text_at(document, &["ntpd"], "orphan"),
        "maxclock": text_at(document, &["ntpd"], "maxclock"),
        "interface": text_at(document, &["ntpd"], "interface"),
    })
}

fn ntp_general_problems(map: &Map<String, Value>, interfaces: &[String]) -> Map<String, Value> {
    let mut problems = Map::new();
    let orphan = json_text(map.get("orphan"));
    if !orphan.is_empty() && !int_in(&orphan, 0, 15) {
        problems.insert("ntpd.orphan".into(), json!("Orphan mode must be a value between 0..15"));
    }
    let maxclock = json_text(map.get("maxclock"));
    if !maxclock.is_empty() && !int_in(&maxclock, 2, 99) {
        problems.insert("ntpd.maxclock".into(), json!("Maxclock value must be a value between 2..99"));
    }
    let servers = json_text(map.get("timeservers"));
    if servers.split_whitespace().any(|host| !super::domain_ok(host) && !ip_ok(host)) {
        problems.insert("ntpd.timeservers".into(), json!("A time server must be a hostname or an IP address."));
    }
    let listed = json_text(map.get("interface"));
    if listed.split(',').map(str::trim).filter(|part| !part.is_empty()).any(|part| !interfaces.iter().any(|name| name == part)) {
        problems.insert("ntpd.interface".into(), json!("Choose a configured interface."));
    }
    problems
}

fn apply_ntp_general(document: &mut Document, map: &Map<String, Value>) {
    set_or_drop(document, "timeservers", &json_text(map.get("timeservers")));
    set_or_drop_nested(document, &["ntpd"], "orphan", &json_text(map.get("orphan")));
    set_or_drop_nested(document, &["ntpd"], "maxclock", &json_text(map.get("maxclock")));
    set_or_drop_nested(document, &["ntpd"], "interface", &json_text(map.get("interface")));
}

fn ntp_render(document: &Document) -> String {
    let view = ntp_general_view(document);
    format!(
        "# ntpd\nserver {}\norphan {}\n",
        json_text(view.get("timeservers")),
        json_text(view.get("orphan"))
    )
}

fn nested_view(document: &Document, name: &str, fields: &[&str]) -> Value {
    let node = document.root.child("ntpd").and_then(|ntpd| ntpd.child(name));
    let mut out = Map::new();
    for field in fields {
        let mut value = node
            .and_then(|element| element.child(field))
            .map(|child| child.text())
            .unwrap_or_default();
        if *field == "initcmd" && !value.is_empty() {
            value = b64_decode(&value).unwrap_or(value);
        }
        out.insert((*field).to_string(), Value::String(value));
    }
    Value::Object(out)
}

fn apply_clock(document: &mut Document, name: &str, map: &Map<String, Value>, fields: &[&str], gps: bool) {
    let parent = document.root.child_mut("ntpd").child_mut(name);
    parent.retain_elements(|_| false);
    for field in fields {
        let value = json_text(map.get(*field));
        if value.is_empty() {
            continue;
        }
        parent.append_element(field).set_text(&value);
    }
    if gps {
        let init = b64_encode(&json_text(map.get("initcmd")));
        if !init.is_empty() {
            parent.append_element("initcmd").set_text(&init);
        }
    }
}

fn clock_render(document: &Document, name: &str) -> String {
    let node = document.root.child("ntpd").and_then(|ntpd| ntpd.child(name));
    let text = |field: &str| {
        node.and_then(|element| element.child(field)).map(|child| child.text()).unwrap_or_default()
    };
    format!("# ntpd {name}\nstratum {}\nport {}\n", text("stratum"), text("port"))
}

fn opendns_view(document: &Document) -> Value {
    let node = document.root.child("opendns");
    let text = |name: &str| {
        node.and_then(|element| element.child(name)).map(|child| child.text()).unwrap_or_default()
    };
    json!({
        "enable": flag_text(text("enable")),
        "standalone": flag_text(text("standalone")),
        "username": text("username"),
        "password": text("password"),
        "host": text("host"),
    })
}

fn opendns_problems(map: &Map<String, Value>) -> Map<String, Value> {
    let mut problems = Map::new();
    if json_text(map.get("username")).is_empty() {
        problems.insert("opendns.username".into(), json!("The username cannot be empty."));
    }
    let host = json_text(map.get("host"));
    let enabled = json_text(map.get("enable")) == "1";
    if (enabled && host.is_empty()) || (!host.is_empty() && !super::domain_ok(&host)) {
        problems.insert("opendns.host".into(), json!("The host name contains invalid characters."));
    }
    if enabled && json_text(map.get("password")).is_empty() {
        problems.insert("opendns.password".into(), json!("The password cannot be empty."));
    }
    problems
}

fn apply_opendns(document: &mut Document, map: &Map<String, Value>) {
    let enabled = json_text(map.get("enable")) == "1";
    let standalone = json_text(map.get("standalone")) == "1";
    put_root(document, "opendns", "enable", if enabled { "1" } else { "0" });
    put_root(document, "opendns", "standalone", if standalone { "1" } else { "0" });
    put_root(document, "opendns", "username", &json_text(map.get("username")));
    put_root(document, "opendns", "password", &json_text(map.get("password")));
    put_root(document, "opendns", "host", &json_text(map.get("host")));
    if standalone {
        return;
    }
    drop_system_child(document, "dnsserver");
    if enabled {
        let prefer_v4 = document
            .root
            .child("system")
            .and_then(|system| system.child("prefer_ipv4"))
            .is_some();
        let servers: Vec<&str> = if prefer_v4 {
            OPENDNS_V4.iter().copied().chain(OPENDNS_V6.iter().copied()).collect()
        } else {
            OPENDNS_V6.iter().copied().chain(OPENDNS_V4.iter().copied()).collect()
        };
        for server in servers {
            document.root.child_mut("system").append_element("dnsserver").set_text(server);
        }
        put_system_text(document, "dnsallowoverride", "0");
    } else {
        document.root.child_mut("system").append_element("dnsserver").set_text("");
        put_system_text(document, "dnsallowoverride", "1");
    }
}

fn opendns_render(document: &Document) -> String {
    let view = opendns_view(document);
    format!(
        "# opendns\nhost {}\nenable {}\n",
        json_text(view.get("host")),
        json_text(view.get("enable"))
    )
}

fn text_at(document: &Document, path: &[&str], name: &str) -> String {
    let mut cursor = &document.root;
    for part in path {
        let Some(next) = cursor.child(part) else {
            return String::new();
        };
        cursor = next;
    }
    cursor.child(name).map(|node| node.text()).unwrap_or_default()
}

fn put_nested(document: &mut Document, path: &[&str], name: &str, value: &str) {
    let mut cursor = &mut document.root;
    for part in path {
        cursor = cursor.child_mut(part);
    }
    cursor.child_mut(name).set_text(value);
}

fn drop_nested(document: &mut Document, path: &[&str], name: &str) {
    let mut cursor = &mut document.root;
    for part in path {
        cursor = cursor.child_mut(part);
    }
    cursor.retain_elements(|element| element.name != name);
}

fn set_or_drop_nested(document: &mut Document, path: &[&str], name: &str, value: &str) {
    if value.is_empty() {
        drop_nested(document, path, name);
    } else {
        put_nested(document, path, name, value);
    }
}

fn set_or_drop(document: &mut Document, name: &str, value: &str) {
    if value.is_empty() {
        drop_system_child(document, name);
    } else {
        put_system_text(document, name, value);
    }
}

fn set_flag(document: &mut Document, name: &str, on: bool) {
    if on {
        put_system_text(document, name, "1");
    } else {
        drop_system_child(document, name);
    }
}

fn set_flag_nested(document: &mut Document, path: &[&str], name: &str, on: bool) {
    if on {
        put_nested(document, path, name, "1");
    } else {
        drop_nested(document, path, name);
    }
}

fn put_root(document: &mut Document, section: &str, name: &str, value: &str) {
    document.root.child_mut(section).child_mut(name).set_text(value);
}

fn flag_text(value: String) -> &'static str {
    if value.is_empty() || value == "0" { "0" } else { "1" }
}

fn port_ok(value: &str) -> bool {
    int_in(value, 1, 65535)
}

fn positive_int(value: &str) -> bool {
    int_in(value, 1, i64::MAX)
}

fn int_in(value: &str, min: i64, max: i64) -> bool {
    if value.is_empty() || (value.len() > 1 && value.starts_with('0')) || value.starts_with('+') {
        return false;
    }
    value.parse::<i64>().ok().is_some_and(|number| (min..=max).contains(&number))
}

fn b64_encode(input: &str) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = input.as_bytes();
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let number = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8) | bytes[index + 2] as u32;
        out.push(TABLE[((number >> 18) & 63) as usize] as char);
        out.push(TABLE[((number >> 12) & 63) as usize] as char);
        out.push(TABLE[((number >> 6) & 63) as usize] as char);
        out.push(TABLE[(number & 63) as usize] as char);
        index += 3;
    }
    if index < bytes.len() {
        let mut number = (bytes[index] as u32) << 16;
        out.push(TABLE[((number >> 18) & 63) as usize] as char);
        if index + 1 < bytes.len() {
            number |= (bytes[index + 1] as u32) << 8;
            out.push(TABLE[((number >> 12) & 63) as usize] as char);
            out.push(TABLE[((number >> 6) & 63) as usize] as char);
            out.push('=');
        } else {
            out.push(TABLE[((number >> 12) & 63) as usize] as char);
            out.push('=');
            out.push('=');
        }
    }
    out
}

fn b64_decode(input: &str) -> Option<String> {
    fn value(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        let pad = chunk.iter().filter(|byte| **byte == b'=').count();
        let mut number = 0u32;
        for (index, byte) in chunk.iter().enumerate() {
            if *byte == b'=' {
                continue;
            }
            number |= u32::from(value(*byte)?) << (18 - 6 * index);
        }
        out.push((number >> 16) as u8);
        if pad < 2 {
            out.push((number >> 8) as u8);
        }
        if pad < 1 {
            out.push(number as u8);
        }
    }
    String::from_utf8(out).ok()
}
