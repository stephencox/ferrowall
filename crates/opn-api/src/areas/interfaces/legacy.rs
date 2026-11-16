//! Legacy pages without an MVC API in 26.7, served as JSON for the React
//! page: `interfaces_ppps.php` / `interfaces_ppps_edit.php` (config `ppps/ppp`)
//! and `interfaces_wireless.php` / `interfaces_wireless_edit.php` (config
//! `wireless/clone`). Rows are addressed by their index, as the PHP pages do.
//!
//! - `GET  /api/interfaces/ppp_settings/search_item`, `get_item[/{id}]`
//! - `POST /api/interfaces/ppp_settings/set_item[/{id}]`, `del_item/{id}`
//! - the same four under `wireless_settings`.

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::super::Request;
use super::php;
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "interfaces" {
        return None;
    }
    let response = match (request.controller, request.action) {
        ("ppp_settings", "search_item") => ppp_search(app),
        ("ppp_settings", "get_item") => ppp_get(app, request.arg(0)).await,
        ("ppp_settings", "set_item") | ("ppp_settings", "add_item") => ppp_set(app, request).await,
        ("ppp_settings", "del_item") => ppp_del(app, request),
        ("ppp_settings", "service_providers") => {
            let query = |name: &str| request.query(name).map(|value| php::url_decode(&value));
            let answer = super::providers::Providers::load(super::providers::CONTRIB)
                .map(|providers| providers.answer(query("country").as_deref(), query("provider").as_deref(), query("plan").as_deref()))
                .unwrap_or_else(|| json!({}));
            php::ok(answer)
        }
        ("wireless_settings", "search_item") => wireless_search(app),
        ("wireless_settings", "get_item") => wireless_get(app, request.arg(0)).await,
        ("wireless_settings", "set_item") | ("wireless_settings", "add_item") => wireless_set(app, request).await,
        ("wireless_settings", "del_item") => wireless_del(app, request),
        _ => return None,
    };
    Some(response)
}

fn rows(document: &Document, outer: &str, inner: &str) -> Vec<Element> {
    document.root.child(outer).map(|node| node.children_named(inner).cloned().collect()).unwrap_or_default()
}

fn index(arg: Option<&str>, len: usize) -> Option<usize> {
    arg.and_then(|text| text.parse::<usize>().ok()).filter(|index| *index < len)
}

fn text(element: &Element, name: &str) -> String {
    php::text(element, name)
}

/// Replace all `inner` children of `outer` with `items` (order kept).
fn store_rows(document: &mut Document, outer: &str, inner: &str, items: Vec<Element>) {
    let section = document.root.child_mut(outer);
    section.retain_elements(|element| element.name != inner);
    for item in items {
        let slot = section.append_element(inner);
        *slot = item;
    }
}

fn failed(errors: Vec<String>) -> Response {
    php::ok(json!({"result": "failed", "input_errors": errors}))
}

// ---------------------------------------------------------------- PPP

/// The port list beside each row: ports that are interface keys show the description.
fn ppp_search(app: &App) -> Response {
    let Ok(document) = crate::load_config(app) else {
        return php::ok(json!({"rows": []}));
    };
    let interfaces = php::interfaces(&document);
    let mut out = Vec::new();
    for (id, ppp) in rows(&document, "ppps", "ppp").iter().enumerate() {
        let ports: Vec<String> = text(ppp, "ports")
            .split(',')
            .map(|port| match interfaces.iter().find(|(key, _)| key == port) {
                Some((key, element)) if text(ppp, "type") != "ppp" => php::describe(key, element),
                _ => port.to_string(),
            })
            .collect();
        out.push(json!({"id": id.to_string(), "if": text(ppp, "if"), "ports": ports.join(","), "descr": text(ppp, "descr"), "type": text(ppp, "type")}));
    }
    php::ok(json!({"rows": out, "total": out.len()}))
}

/// Serial ports (`/dev/cua?[0-9]{,.[0-9]}`) for PPP.
fn serial_devices() -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir("/dev")
        .map(|dir| {
            dir.filter_map(Result::ok)
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| {
                    let Some(rest) = name.strip_prefix("cua") else {
                        return false;
                    };
                    let mut chars = rest.chars();
                    let _kind = chars.next();
                    let tail: String = chars.collect();
                    let (num, sub) = tail.split_once('.').unwrap_or((&tail, ""));
                    num.len() == 1 && num.chars().all(|ch| ch.is_ascii_digit()) && (sub.is_empty() || (sub.len() == 1 && sub.chars().all(|ch| ch.is_ascii_digit())))
                })
                .map(|name| format!("/dev/{name}"))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

async fn ppp_get(app: &App, arg: Option<&str>) -> Response {
    let Ok(document) = crate::load_config(app) else {
        return php::ok(json!({}));
    };
    let list = rows(&document, "ppps", "ppp");
    let id = index(arg, list.len());
    let item = id.map(|id| list[id].clone()).unwrap_or_else(|| Element::new("ppp"));
    let mut config = Map::new();
    for field in ["ptpid", "type", "username", "idletimeout", "uptime", "descr", "simpin", "pin-wait", "apn", "apnum", "phone", "connect-timeout", "provider", "hostuniq"] {
        config.insert(field.into(), item.child(field).map(|node| Value::String(node.text())).unwrap_or(Value::Null));
    }
    for field in ["mtu", "mru", "mrru", "bandwidth", "localip", "gateway", "subnet", "ports"] {
        let value = item.child(field).map(|node| node.text().split(',').map(|part| Value::String(part.to_string())).collect()).unwrap_or_default();
        config.insert(field.into(), Value::Array(value));
    }
    for field in ["ondemand", "shortseq", "acfcomp", "protocomp", "vjcomp", "tcpmssfix"] {
        config.insert(field.into(), Value::Bool(item.child(field).is_some()));
    }
    for field in ["password", "initstr"] {
        let decoded = item.child(field).map(|node| Value::String(b64_decode(&node.text()))).unwrap_or(Value::Null);
        config.insert(field.into(), decoded);
    }
    if config.get("ptpid").is_none_or(|value| value.is_null() || value == "") {
        let used: Vec<String> = list.iter().map(|ppp| text(ppp, "ptpid")).collect();
        let next = (0..).find(|candidate: &usize| !used.contains(&candidate.to_string())).unwrap_or(0);
        config.insert("ptpid".into(), Value::String(next.to_string()));
    }
    // Link interface choices: serial ports, then devices, assigned interfaces and VLANs.
    let mut ports: Vec<Value> = serial_devices().into_iter().map(|port| json!({"value": port, "label": port, "type": "serial"})).collect();
    let ifconfig = php::configd_ordered(app, "interface list ifconfig").await;
    for (device, details) in ifconfig.as_ref().map(|value| value.entries().to_vec()).unwrap_or_default() {
        if details.get("is_physical").is_some_and(|flag| !flag.is_empty_php()) {
            let mac = details.get("macaddr").map(|mac| mac.text()).unwrap_or_default();
            ports.push(json!({"value": device, "label": format!("{device} ({mac})"), "type": "interface"}));
        }
    }
    for (key, _) in php::interfaces(&document) {
        if !ports.iter().any(|port| port["value"] == key) {
            ports.push(json!({"value": key, "label": key, "type": "interface"}));
        }
    }
    for vlan in rows(&document, "vlans", "vlan") {
        let name = text(&vlan, "vlanif");
        if !ports.iter().any(|port| port["value"] == name) {
            ports.push(json!({"value": name, "label": name, "type": "interface"}));
        }
    }
    php::ok(json!({"id": id.map(|id| id.to_string()), "ppp": config, "ports": ports}))
}

fn b64_decode(input: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bits = 0u32;
    let mut count = 0;
    let mut out = Vec::new();
    for byte in input.bytes() {
        let Some(value) = TABLE.iter().position(|item| *item == byte) else {
            continue;
        };
        bits = (bits << 6) | value as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn b64_encode(input: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = input.as_bytes();
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(TABLE[((n >> (18 - 6 * index)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn list_of(posted: &Map<String, Value>, key: &str) -> Vec<String> {
    match posted.get(key) {
        Some(Value::Array(items)) => items.iter().map(php::scalar).collect(),
        Some(Value::String(text)) if !text.is_empty() => text.split(',').map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

fn is_int(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `is_domain`: dot-separated labels of letters, digits and hyphens.
fn is_domain(text: &str) -> bool {
    !text.is_empty()
        && text.trim_end_matches('.').split('.').all(|label| {
            !label.is_empty() && label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-') && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        })
}

/// `interfaces_ppps_edit.php` POST.
async fn ppp_set(app: &App, request: &Request<'_>) -> Response {
    if request.is_get {
        return php::ok(json!({"result": "failed"}));
    }
    let posted = request.body.and_then(|body| body.get("ppp")).and_then(Value::as_object).cloned().unwrap_or_default();
    let get = |key: &str| posted.get(key).map(php::scalar).unwrap_or_default();
    let flag = |key: &str| !php::php_empty(posted.get(key));
    let ports = list_of(&posted, "ports");
    let mut errors = Vec::new();
    let required = |fields: &[(&str, &str)], errors: &mut Vec<String>| {
        for (field, label) in fields {
            let missing = if *field == "ports" { ports.is_empty() } else if ["localip", "subnet", "gateway"].contains(field) { list_of(&posted, field).iter().all(String::is_empty) } else { get(field).is_empty() };
            if missing {
                errors.push(format!("The field {label} is required."));
            }
        }
    };
    let ondemand = flag("ondemand");
    match get("type").as_str() {
        "ppp" => required(&[("ports", "Link Interface(s)"), ("phone", "Phone Number")], &mut errors),
        "pppoe" => {
            let mut fields = vec![("ports", "Link Interface(s)"), ("username", "Username"), ("password", "Password")];
            if ondemand {
                fields.push(("ondemand", "Dial on demand"));
            }
            required(&fields, &mut errors);
        }
        "l2tp" | "pptp" => {
            let mut fields = vec![
                ("ports", "Link Interface(s)"),
                ("username", "Username"),
                ("password", "Password"),
                ("localip", "Local IP address"),
                ("subnet", "Subnet"),
                ("gateway", "Remote IP address"),
            ];
            if ondemand {
                fields.push(("ondemand", "Dial on demand"));
                fields.push(("idletimeout", "Idle timeout value"));
            }
            required(&fields, &mut errors);
        }
        _ => errors.push("Please choose a Link Type.".into()),
    }
    if get("type") == "ppp" && ports.len() > 1 {
        errors.push("Multilink connections (MLPPP) using the PPP link type is not currently supported. Please select only one Link Interface.".into());
    }
    if !get("provider").is_empty() && !is_domain(&get("provider")) {
        errors.push("The Service name contains invalid characters.".into());
    }
    if !get("idletimeout").is_empty() && !is_int(&get("idletimeout")) {
        errors.push("The idle timeout value must be an integer.".into());
    }
    if get("username").contains(['\n', '\r']) {
        errors.push("The username contains invalid characters.".into());
    }
    let per_port = |key: &str| list_of(&posted, key);
    let (localip, gateway, bandwidth, mtu, mru) = (per_port("localip"), per_port("gateway"), per_port("bandwidth"), per_port("mtu"), per_port("mru"));
    for (index, port) in ports.iter().enumerate() {
        let at = |list: &Vec<String>| list.get(index).cloned().unwrap_or_default();
        if !at(&localip).is_empty() && !php::is_ip(&at(&localip)) {
            errors.push(format!("A valid local IP address must be specified for {port}."));
        }
        if !at(&gateway).is_empty() && !php::is_ip(&at(&gateway)) {
            errors.push(format!("A valid gateway IP address must be specified for {port}."));
        }
        if !at(&bandwidth).is_empty() && !is_int(&at(&bandwidth)) {
            errors.push(format!("The bandwidth value for {port} must be an integer."));
        }
        if !at(&mtu).is_empty() && at(&mtu).parse::<f64>().unwrap_or(0.0) < 576.0 {
            errors.push(format!("The MTU for {port} must be greater than 576 bytes."));
        }
        if !at(&mru).is_empty() && at(&mru).parse::<f64>().unwrap_or(0.0) < 576.0 {
            errors.push(format!("The MRU for {port} must be greater than 576 bytes."));
        }
    }
    if !errors.is_empty() {
        return failed(errors);
    }
    let kind = get("type");
    let ptpid = get("ptpid");
    let device = format!("{kind}{ptpid}");
    let mut ppp = Element::new("ppp");
    let mut put = |name: &str, value: &str| ppp.append_element(name).set_text(value);
    put("ptpid", &ptpid);
    put("type", &kind);
    put("if", &device);
    put("ports", &ports.join(","));
    put("username", &get("username"));
    put("password", &b64_encode(&get("password")));
    let mut bools: Vec<&str> = Vec::new();
    if ondemand {
        bools.push("ondemand");
    }
    if !get("idletimeout").is_empty() && get("idletimeout") != "0" {
        put("idletimeout", &get("idletimeout"));
    }
    if flag("uptime") {
        bools.push("uptime");
    }
    if !get("descr").is_empty() {
        put("descr", &get("descr"));
    }
    let port_data = |key: &str| -> String {
        let list = list_of(&posted, key);
        ports.iter().enumerate().filter_map(|(index, _)| list.get(index).cloned()).collect::<Vec<_>>().join(",")
    };
    match kind.as_str() {
        "ppp" => {
            if !get("initstr").is_empty() {
                put("initstr", &b64_encode(&get("initstr")));
            }
            if !get("simpin").is_empty() {
                put("simpin", &get("simpin"));
                put("pin-wait", &get("pin-wait"));
            }
            if !get("apn").is_empty() {
                put("apn", &get("apn"));
                put("apnum", &get("apnum"));
            }
            put("phone", &get("phone"));
            put("localip", &port_data("localip"));
            put("gateway", &port_data("gateway"));
            if !get("connect-timeout").is_empty() {
                put("connect-timeout", &get("connect-timeout"));
            }
        }
        "pppoe" => {
            put("provider", &get("provider"));
            if !get("hostuniq").is_empty() {
                put("hostuniq", &get("hostuniq"));
            }
        }
        _ => {
            put("localip", &port_data("localip"));
            put("subnet", &port_data("subnet"));
            put("gateway", &port_data("gateway"));
        }
    }
    for name in ["shortseq", "acfcomp", "protocomp", "vjcomp", "tcpmssfix"] {
        if flag(name) {
            bools.push(name);
        }
    }
    for name in bools {
        put(name, "1");
    }
    for name in ["bandwidth", "mtu", "mru", "mrru"] {
        put(name, &port_data(name));
    }
    let assigned: Vec<String>;
    {
        let _guard = app.inner.gate.lock().expect("lock");
        let Ok(mut document) = crate::load_config(app) else {
            return failed(vec!["config.xml could not be read".into()]);
        };
        let mut list = rows(&document, "ppps", "ppp");
        match index(request.arg(0), list.len()) {
            Some(id) => list[id] = ppp,
            None => list.push(ppp),
        }
        store_rows(&mut document, "ppps", "ppp", list);
        if let Err(message) = crate::store_config(app, &document) {
            return failed(vec![message]);
        }
        assigned = php::interfaces(&document).into_iter().filter(|(_, element)| text(element, "if") == device).map(|(key, _)| key).collect();
    }
    // interface_ppps_configure() for every interface on this link.
    for key in assigned {
        let _ = php::configd_run(app, &php::configdp("interface reconfigure", &[&key])).await;
    }
    php::ok(json!({"result": "saved"}))
}

fn ppp_del(app: &App, request: &Request<'_>) -> Response {
    if request.is_get {
        return php::ok(json!({"result": "failed"}));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else {
        return failed(vec!["config.xml could not be read".into()]);
    };
    let mut list = rows(&document, "ppps", "ppp");
    let Some(id) = index(request.arg(0), list.len()) else {
        return php::ok(json!({"result": "not found"}));
    };
    // ppp_inuse() in 26.7 only looks when `ppps/ppp` is not an array, so it never refuses.
    list.remove(id);
    store_rows(&mut document, "ppps", "ppp", list);
    match crate::store_config(app, &document) {
        Ok(()) => php::ok(json!({"result": "deleted"})),
        Err(message) => failed(vec![message]),
    }
}

// ---------------------------------------------------------------- wireless

const WLAN_MODES: [(&str, &str); 3] = [("bss", "Infrastructure (BSS)"), ("adhoc", "Ad-hoc (IBSS)"), ("hostap", "Access Point")];

fn mode_label(mode: &str) -> String {
    WLAN_MODES.iter().find(|(key, _)| *key == mode).map(|(_, label)| label.to_string()).unwrap_or_default()
}

fn wireless_search(app: &App) -> Response {
    let Ok(document) = crate::load_config(app) else {
        return php::ok(json!({"rows": []}));
    };
    let out: Vec<Value> = rows(&document, "wireless", "clone")
        .iter()
        .enumerate()
        .map(|(id, clone)| json!({"id": id.to_string(), "cloneif": text(clone, "cloneif"), "mode": mode_label(&text(clone, "mode")), "descr": text(clone, "descr")}))
        .collect();
    php::ok(json!({"rows": out, "total": out.len()}))
}

/// `legacy_interface_listget('wlan')`: `net.wlan.devices`.
async fn wlan_devices(app: &App) -> Vec<String> {
    let reply = php::configd_json(app, "system sysctl values net.wlan.devices").await;
    reply
        .and_then(|value| value.get("net.wlan.devices").map(php::scalar))
        .map(|text| text.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

async fn wireless_get(app: &App, arg: Option<&str>) -> Response {
    let Ok(document) = crate::load_config(app) else {
        return php::ok(json!({}));
    };
    let list = rows(&document, "wireless", "clone");
    let id = index(arg, list.len());
    let clone = match id {
        Some(id) => json!({"if": text(&list[id], "if"), "cloneif": text(&list[id], "cloneif"), "mode": text(&list[id], "mode"), "descr": text(&list[id], "descr")}),
        None => json!({"if": "", "cloneif": "", "mode": "bss", "descr": ""}),
    };
    php::ok(json!({"id": id.map(|id| id.to_string()), "clone": clone, "parents": wlan_devices(app).await}))
}

/// An interface name `ifconfig` can take as one argument (`[A-Za-z0-9_.]`, at most IFNAMSIZ-1).
pub fn valid_ifname(name: &str) -> bool {
    !name.is_empty() && name.len() < 16 && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.')
}

/// `interface_get_wireless_base()`.
pub fn wireless_base(name: &str) -> &str {
    name.find("_wlan").map(|at| &name[..at]).unwrap_or(name)
}

/// The first free `<if>_wlan<n>` (n from 1) among the configured clones.
pub fn next_clone_name(parent: &str, existing: &[String]) -> String {
    let mut id = 1;
    loop {
        let candidate = format!("{parent}_wlan{id}");
        if !existing.contains(&candidate) {
            return candidate;
        }
        id += 1;
    }
}

/// `_interfaces_wlan_clone()`'s decision: given the current `ifconfig <device>`
/// output (None when the device does not exist), the ifconfig argument lists
/// to run, or an empty list when the device already runs in that mode.
pub fn wlan_clone_plan(device: &str, parent: &str, mode: &str, current: Option<&str>) -> Option<Vec<Vec<String>>> {
    let base = wireless_base(parent);
    if !valid_ifname(device) || !valid_ifname(base) || !["bss", "adhoc", "hostap"].contains(&mode) {
        return None;
    }
    let needs_clone = match current {
        None => true,
        Some(text) => {
            let text = text.to_lowercase();
            (mode == "hostap" && !text.contains("hostap")) || (mode == "adhoc" && !text.contains("adhoc")) || (mode == "bss" && (text.contains("hostap") || text.contains("adhoc")))
        }
    };
    if !needs_clone {
        return Some(Vec::new());
    }
    let mut create = vec!["wlan".to_string(), "create".into(), "wlandev".into(), base.to_string()];
    if mode == "adhoc" || mode == "hostap" {
        create.push("wlanmode".into());
        create.push(mode.to_string());
    }
    create.extend(["bssid".to_string(), "name".into(), device.to_string()]);
    Some(vec![vec![device.to_string(), "destroy".into()], create])
}

const IFCONFIG: &str = "/sbin/ifconfig";

pub fn ifconfig(args: &[String]) -> Option<String> {
    let output = std::process::Command::new(IFCONFIG).args(args).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `_interfaces_wlan_clone($device, $clone)` with `/sbin/ifconfig`; false when the clone fails.
pub fn wlan_clone(device: &str, parent: &str, mode: &str) -> bool {
    let exists = valid_ifname(device) && ifconfig(&["-l".to_string()]).is_some_and(|list| list.split_whitespace().any(|name| name == device));
    let current = if exists { ifconfig(&[device.to_string()]) } else { None };
    let Some(plan) = wlan_clone_plan(device, parent, mode, if exists { Some(current.as_deref().unwrap_or("")) } else { None }) else {
        return false;
    };
    if plan.is_empty() {
        return true;
    }
    // legacy_interface_destroy() ignores its result.
    let _ = ifconfig(&plan[0]);
    if ifconfig(&plan[1]).is_none() {
        return false;
    }
    let mac = ifconfig(&[device.to_string()])
        .and_then(|text| text.lines().find_map(|line| line.trim().strip_prefix("ether ").map(|rest| rest.split_whitespace().next().unwrap_or("").to_string())))
        .unwrap_or_default();
    let _ = std::fs::write(format!("/tmp/{device}_oldmac"), mac);
    true
}

/// `interfaces_wireless_edit.php` POST.
async fn wireless_set(app: &App, request: &Request<'_>) -> Response {
    if request.is_get {
        return php::ok(json!({"result": "failed"}));
    }
    let posted = request.body.and_then(|body| body.get("clone")).and_then(Value::as_object).cloned().unwrap_or_default();
    let get = |key: &str| posted.get(key).map(php::scalar).unwrap_or_default();
    let mut errors = Vec::new();
    for (field, label) in [("if", "Parent interface"), ("mode", "Mode")] {
        if get(field).is_empty() {
            errors.push(format!("The field {label} is required."));
        }
    }
    if !errors.is_empty() {
        return failed(errors);
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else {
        return failed(vec!["config.xml could not be read".into()]);
    };
    let mut list = rows(&document, "wireless", "clone");
    let id = index(request.arg(0), list.len());
    let (parent, mode, descr) = (get("if"), get("mode"), get("descr"));
    let mut cloneif = id.filter(|id| text(&list[*id], "if") == parent).map(|id| text(&list[id], "cloneif")).unwrap_or_default();
    if cloneif.is_empty() {
        let existing: Vec<String> = list.iter().map(|clone| text(clone, "cloneif")).collect();
        cloneif = next_clone_name(&parent, &existing);
    }
    if let Some(id) = id {
        let old_if = text(&list[id], "cloneif");
        if php::interfaces(&document).iter().any(|(_, element)| text(element, "if") == old_if) {
            if parent != text(&list[id], "if") {
                errors.push("This wireless clone cannot be modified because it is still assigned as an interface.".to_string());
            } else if mode != text(&list[id], "mode") {
                errors.push("Use the configuration page for the assigned interface to change the mode.".to_string());
            }
        }
    }
    if !errors.is_empty() {
        return failed(errors);
    }
    if !wlan_clone(&cloneif, &parent, &mode) {
        return failed(vec![format!(
            "Error creating interface with mode {}. The {parent} interface may not support creating more clones with the selected mode.",
            mode_label(&mode)
        )]);
    }
    let mut clone = Element::new("clone");
    for (name, value) in [("if", parent.as_str()), ("mode", mode.as_str()), ("descr", descr.as_str()), ("cloneif", cloneif.as_str())] {
        clone.append_element(name).set_text(value);
    }
    match id {
        Some(id) => {
            if parent != text(&list[id], "if") {
                let old = text(&list[id], "cloneif");
                if valid_ifname(&old) {
                    let _ = ifconfig(&[old, "destroy".to_string()]);
                }
            }
            list[id] = clone;
        }
        None => list.push(clone),
    }
    list.sort_by(|a, b| php::strnatcasecmp(&text(a, "cloneif"), &text(b, "cloneif")));
    store_rows(&mut document, "wireless", "clone", list);
    match crate::store_config(app, &document) {
        Ok(()) => php::ok(json!({"result": "saved"})),
        Err(message) => failed(vec![message]),
    }
}

fn wireless_del(app: &App, request: &Request<'_>) -> Response {
    if request.is_get {
        return php::ok(json!({"result": "failed"}));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else {
        return failed(vec!["config.xml could not be read".into()]);
    };
    let mut list = rows(&document, "wireless", "clone");
    let Some(id) = index(request.arg(0), list.len()) else {
        return php::ok(json!({"result": "not found"}));
    };
    let cloneif = text(&list[id], "cloneif");
    if let Some((key, _)) = php::interfaces(&document).into_iter().find(|(_, element)| text(element, "if") == cloneif) {
        return failed(vec![format!("This wireless clone cannot be deleted because it is assigned to interface '{key}'.")]);
    }
    list.remove(id);
    store_rows(&mut document, "wireless", "clone", list);
    match crate::store_config(app, &document) {
        Ok(()) => php::ok(json!({"result": "deleted"})),
        Err(message) => failed(vec![message]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wireless_clone_runs_the_ifconfig_calls_php_makes() {
        assert_eq!(next_clone_name("ath0", &["ath0_wlan1".into(), "ath0_wlan2".into(), "run0_wlan3".into()]), "ath0_wlan3");
        assert_eq!(wireless_base("ath0_wlan2"), "ath0");
        let create = wlan_clone_plan("ath0_wlan1", "ath0", "hostap", None).unwrap();
        assert_eq!(create[0], ["ath0_wlan1", "destroy"]);
        assert_eq!(create[1], ["wlan", "create", "wlandev", "ath0", "wlanmode", "hostap", "bssid", "name", "ath0_wlan1"]);
        let bss = wlan_clone_plan("ath0_wlan1", "ath0", "bss", Some("ath0_wlan1: flags=8843<UP>\n\tssid x channel 1\n")).unwrap();
        assert!(bss.is_empty(), "an existing bss clone is kept");
        let switched = wlan_clone_plan("ath0_wlan1", "ath0", "bss", Some("media: IEEE 802.11 Wireless Ethernet autoselect mode 11g <hostap>")).unwrap();
        assert_eq!(switched[1], ["wlan", "create", "wlandev", "ath0", "bssid", "name", "ath0_wlan1"]);
        assert!(wlan_clone_plan("ath0_wlan1", "ath0", "bss", Some("<adhoc>")).unwrap().len() == 2);
        assert!(wlan_clone_plan("ath0 ; reboot", "ath0", "bss", None).is_none());
        assert!(wlan_clone_plan("ath0_wlan1", "ath0", "monitor", None).is_none());
        assert!(wlan_clone_plan("ath0_wlan1", "-ath0", "bss", None).is_none());
    }

    #[test]
    fn base64_round_trip() {
        assert_eq!(b64_encode("secret-pass"), "c2VjcmV0LXBhc3M=");
        assert_eq!(b64_decode("c2VjcmV0LXBhc3M="), "secret-pass");
        assert_eq!(b64_encode("ab"), "YWI=");
        assert!(is_domain("isp.example") && !is_domain("bad name"));
    }
}
