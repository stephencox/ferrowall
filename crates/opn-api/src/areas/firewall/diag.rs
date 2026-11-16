//! `Diagnostics\Api\FirewallController` (26.7): states, pfTop sessions, pf
//! statistics, the live filter log and its overview counts. Every read is
//! live from configd, as PHP does it.

use std::net::IpAddr;

use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};

use super::mvc::{self, ok};
use crate::areas::Request;
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "diagnostics" || request.controller != "firewall" {
        return None;
    }
    let params = mvc::query_and_body(request.uri, request.body);
    let post = !request.is_get;
    match request.action {
        "log" => Some(if post {
            null()
        } else {
            match log(app, &params).await {
                Value::Null => null(),
                value => reply(value),
            }
        }),
        "log_filters" => ok(log_filters(app)),
        "stats" => Some(if post { null() } else { reply(stats(app, &params).await) }),
        "query_states" => ok(if post { query_states(app, &params).await } else { empty_states() }),
        "query_pf_top" => Some(if post { reply(query_pf_top(app, &params).await) } else { null() }),
        "del_state" => {
            if !post {
                return ok(json!({"result": ""}));
            }
            let stateid = hexval(request.arg(0).unwrap_or(""));
            let creatorid = hexval(request.arg(1).unwrap_or(""));
            let response = mvc::configdp(app, "filter kill state", &[&stateid, &creatorid]).await;
            ok(json!({"result": response}))
        }
        "kill_states" => ok(if post { kill_states(app, &params).await } else { json!({"result": "failed"}) }),
        "list_rule_ids" => {
            if post {
                return ok(json!({"items": []}));
            }
            match mvc::configd_json(app, "filter list rule_ids").await {
                Some(items) if !items.is_null() => ok(json!({"items": items})),
                _ => ok(json!({"items": []})),
            }
        }
        "flush_states" => ok(if post {
            mvc::configd(app, "filter flush states").await;
            json!({"result": "ok"})
        } else {
            json!({"result": "failed"})
        }),
        "flush_sources" => ok(if post {
            mvc::configd(app, "filter flush sources").await;
            json!({"result": "ok"})
        } else {
            json!({"result": "failed"})
        }),
        "pf_statistics" => {
            let section = request.arg(0).unwrap_or("");
            let out = mvc::configdp(app, "filter diag info", &[section]).await;
            // json_decode/json_encode keep configd's key order (and whole floats print as integers).
            Some(match crate::areas::interfaces::php::decode_ordered(&out) {
                Some(value) if !matches!(value, crate::areas::interfaces::php::J::Null) => crate::areas::interfaces::php::ok_j(value),
                _ => null(),
            })
        }
        "pf_states" => ok(pf_states(&mvc::configd(app, "filter diag state_size").await)),
        _ => None,
    }
}

fn reply(value: Value) -> Response {
    Json(value).into_response()
}

/// PHP `return null;` from an API action renders as an empty body.
fn null() -> Response {
    ().into_response()
}

fn param(params: &Value, key: &str) -> String {
    mvc::request_str(params, key)
}

fn param_int(params: &Value, key: &str, default: i64) -> i64 {
    match params.get(key) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(default),
        Some(Value::String(s)) => {
            let digits: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '-' || *c == '+').collect();
            digits.parse().unwrap_or(0)
        }
        _ => default,
    }
}

/// `SanitizeFilter::filter_hexval` (alphanumerics only).
/// `firewall_rule_lookup.php`: the PHP page builds the full rule set with the
/// filter plugin system (core, plugins and user rules) and redirects to the
/// `#ref` of the rule whose label is `rid`. That rule set only exists in PHP,
/// so the same four calls run through the guest's `php` CLI; the redirect
/// logic is ported here and points into this UI's hash routes.
const RULE_LOOKUP_PHP: &str = r#"<?php
require_once("config.inc");
require_once("util.inc");
require_once("interfaces.inc");
require_once("filter.inc");
require_once("system.inc");
$rid = base64_decode('@RID@');
$fw = filter_core_get_initialized_plugin_system();
filter_core_bootstrap($fw);
plugins_firewall($fw);
filter_core_rules_user($fw);
foreach ($fw->iterateFilterRules() as $rule) {
    if (!empty($rule->getRef()) && $rid == $rule->getLabel()) {
        echo json_encode(['ref' => $rule->getRef()]);
        exit;
    }
}
echo json_encode(null);
"#;

pub async fn rule_lookup(app: &App, rid: &str) -> Response {
    let rid = rid.to_string();
    let reference = if rid.is_empty() {
        None
    } else if let Some(reference) = mvc_filter_ref(app, &rid) {
        lookup_location(&reference, &rid)
    } else {
        tokio::task::spawn_blocking(move || {
            let script = RULE_LOOKUP_PHP.replace("@RID@", &base64(rid.as_bytes()));
            let reference = run_php(&script).and_then(|value| value.get("ref").and_then(Value::as_str).map(str::to_string));
            reference.and_then(|reference| lookup_location(&reference, &rid))
        })
        .await
        .ok()
        .flatten()
    };
    match reference {
        Some(location) => (axum::http::StatusCode::FOUND, [(axum::http::header::LOCATION, ui_location(&location))]).into_response(),
        // "close when not found"
        None => ([(axum::http::header::CONTENT_TYPE, "text/html; charset=UTF-8")], "<script>\n    // close when not found\n    window.close();\n</script>\n").into_response(),
    }
}

/// `pf.inc` labels MVC filter rules with their uuid and sets `#ref` to
/// `ui/firewall/filter#<uuid>`; those are answered from config.xml directly.
fn mvc_filter_ref(app: &App, rid: &str) -> Option<String> {
    let doc = mvc::load_doc(app).ok()?;
    let rules = doc.root.child("OPNsense")?.child("Firewall")?.child("Filter")?.child("rules")?;
    let found = rules.children_named("rule").any(|rule| rule.attr("uuid") == Some(rid));
    found.then(|| format!("ui/firewall/filter#{rid}"))
}

/// The `Location` PHP sends for a rule `#ref`, or `None` when it sends none.
pub fn lookup_location(reference: &str, rid: &str) -> Option<String> {
    if reference.contains("?if=") {
        let (before, fragment) = match reference.split_once('#') {
            Some((before, fragment)) => (before, fragment),
            None => (reference, ""),
        };
        let (path, query) = before.split_once('?').unwrap_or((before, ""));
        let param = |name: &str| query.split('&').find_map(|pair| pair.split_once('=').filter(|(key, _)| *key == name).map(|(_, value)| value.to_string()).or_else(|| (pair == name).then(String::new)));
        let interface = param("if").unwrap_or_default();
        if !fragment.is_empty() {
            return Some(format!("/{}?if={}#{}", urlencode(path), urlencode(&interface), urlencode(fragment)));
        }
        if !interface.is_empty() {
            if let Some(id) = param("id") {
                return Some(format!("/{}?if={}&id={}", urlencode(path), urlencode(&interface), urlencode(&id)));
            }
        }
        return None;
    }
    let base = reference.split('#').next().unwrap_or("");
    Some(format!("/{base}#search={}", urlencode(rid)))
}

/// A PHP page location as this UI's hash route (`#` of the page becomes `!`).
pub fn ui_location(location: &str) -> String {
    format!("/#{}", location.replacen('#', "!", 1))
}

/// PHP `urlencode`.
fn urlencode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(byte as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn base64(bytes: &[u8]) -> String {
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

fn run_php(script: &str) -> Option<Value> {
    use std::io::Write;
    let mut child = std::process::Command::new("php")
        .arg("--")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    stdin.write_all(script.as_bytes()).ok()?;
    drop(stdin);
    // Building the rule set takes about a second; give up (and reap) after 30.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let output = child.wait_with_output().ok()?;
    serde_json::from_slice(&output.stdout).ok()
}

pub fn hexval(input: &str) -> String {
    input.chars().filter(char::is_ascii_alphanumeric).collect()
}

/// `SanitizeFilter::filter_query`.
pub fn query_filter(input: &str) -> String {
    input.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, ',' | ' ' | '*' | '-' | '_' | '.' | '#')).collect()
}

/// `htmlspecialchars($s, ENT_QUOTES | ENT_HTML401)`.
pub fn html_escape(input: &str) -> String {
    input.replace('&', "&amp;").replace('"', "&quot;").replace('\'', "&#039;").replace('<', "&lt;").replace('>', "&gt;")
}

fn php_empty(value: &str) -> bool {
    value.is_empty() || value == "0"
}

/// `logAction`: `filter read log <limit> <digest>`.
async fn log(app: &App, params: &Value) -> Value {
    let digest = param(params, "digest");
    let digest = if php_empty(&digest) || digest == "null" { String::new() } else { digest };
    let limit = param(params, "limit");
    let limit = if php_empty(&limit) || limit == "null" { "1000".to_string() } else { limit };
    let out = mvc::configdp(app, "filter read log", &[&limit, &digest]).await;
    serde_json::from_str(out.trim()).unwrap_or(Value::Null)
}

/// `logFiltersAction`.
fn log_filters(app: &App) -> Value {
    let mut names: Vec<String> = Vec::new();
    if let Ok(doc) = mvc::load_doc(app) {
        for (key, node) in mvc::interfaces(&doc) {
            if node.child("type").map(|t| t.text()).as_deref() == Some("group") {
                continue;
            }
            if node.child("if").map(|t| t.text()).as_deref() == Some("openvpn") {
                continue;
            }
            let descr = node.child("descr").map(|d| d.text()).unwrap_or_default();
            names.push(if descr.is_empty() { key } else { descr });
        }
    }
    names.sort_by(|a, b| mvc::natcmp(a, b));
    json!({"action": ["pass", "block", "rdr", "nat", "binat"], "interface_name": names, "dir": ["in", "out"]})
}

/// Device -> description (`descr`, else the interface key), plus `lo0` = loopback.
fn device_labels(app: &App) -> Vec<(String, String)> {
    let mut labels = vec![("lo0".to_string(), "loopback".to_string())];
    if let Ok(doc) = mvc::load_doc(app) {
        for (key, node) in mvc::interfaces(&doc) {
            let device = node.child("if").map(|d| d.text()).unwrap_or_default();
            let descr = node.child("descr").map(|d| d.text()).unwrap_or_default();
            let label = if descr.is_empty() { key } else { descr };
            match labels.iter_mut().find(|(dev, _)| *dev == device) {
                Some(slot) => slot.1 = label,
                None => labels.push((device, label)),
            }
        }
    }
    labels
}

/// `statsAction`: last `limit` log lines counted by `group_by`, top ten plus `other`.
async fn stats(app: &App, params: &Value) -> Value {
    let limit = param(params, "limit");
    let limit = if php_empty(&limit) { "5000".to_string() } else { limit };
    let group_by = param(params, "group_by");
    let group_by = if php_empty(&group_by) { "interface".to_string() } else { group_by };
    let out = mvc::configdp(app, "filter read log", &[&limit]).await;
    let records: Value = serde_json::from_str(out.trim()).unwrap_or(Value::Null);
    let labels = if group_by == "interface" { device_labels(app) } else { Vec::new() };
    tally(&records, &group_by, &labels)
}

pub fn tally(records: &Value, group_by: &str, labels: &[(String, String)]) -> Value {
    let rows: Vec<&Value> = match records {
        Value::Array(items) => items.iter().collect(),
        Value::Object(map) => map.values().collect(),
        _ => Vec::new(),
    };
    if rows.is_empty() {
        return json!([]);
    }
    let mut counts: Vec<(String, i64)> = Vec::new();
    for row in &rows {
        let key = match row.get(group_by) {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Number(number)) => number.to_string(),
            Some(Value::Bool(flag)) => if *flag { "1".into() } else { String::new() },
            _ => continue,
        };
        match counts.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 += 1,
            None => counts.push((key, 1)),
        }
    }
    // PHP 8 arsort is stable: ties keep first-seen order.
    counts.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    let total = rows.len() as i64;
    let mut response = Vec::new();
    let mut top = 0;
    for (recno, (key, value)) in counts.into_iter().enumerate() {
        if recno < 10 {
            let label = labels.iter().find(|(dev, _)| *dev == key).map(|(_, l)| l.clone()).filter(|l| !php_empty(l));
            let label = match label {
                Some(label) => json!(label),
                // PHP array keys that look like integers come back as numbers
                None => key.parse::<i64>().ok().filter(|n| n.to_string() == key).map(|n| json!(n)).unwrap_or_else(|| json!(key)),
            };
            response.push(json!({"label": label, "value": value}));
            top += value;
        } else {
            response.push(json!({"label": "other", "value": total - top}));
            break;
        }
    }
    Value::Array(response)
}

fn empty_states() -> Value {
    json!({"rows": [], "rowCount": 0, "total": 0, "current": 0})
}

/// `queryStatesAction`: `filter list states <search> <limit> <offset> <rule> <sort>`.
async fn query_states(app: &App, params: &Value) -> Value {
    let per_page = param_int(params, "rowCount", 9999);
    let current = param_int(params, "current", 1);
    let rule = param(params, "ruleid");
    let rule = if rule.is_empty() { String::new() } else { query_filter(&rule) };
    let phrase = param(params, "searchPhrase");
    let phrase = if phrase.is_empty() { String::new() } else { html_escape(&phrase) };
    let sort = mvc::request_sort(params).map(|(key, desc)| format!("{key} {}", if desc { "desc" } else { "asc" })).unwrap_or_default();
    let out = mvc::configdp(
        app,
        "filter list states",
        &[&phrase, &per_page.to_string(), &((current - 1) * per_page).to_string(), &rule, &sort],
    )
    .await;
    let labels = device_labels(app);
    states_page(&out, &labels, current)
}

pub fn states_page(out: &str, labels: &[(String, String)], current: i64) -> Value {
    let Ok(Value::Object(mut response)) = serde_json::from_str::<Value>(out.trim()) else {
        return empty_states();
    };
    let mut rows = match response.shift_remove("details") {
        Some(Value::Array(rows)) => rows,
        _ => Vec::new(),
    };
    for row in &mut rows {
        if let Value::Object(map) = row {
            let iface = map.get("iface").and_then(Value::as_str).unwrap_or("").to_string();
            let label = labels.iter().find(|(dev, _)| *dev == iface).map(|(_, l)| l.clone()).filter(|l| !l.is_empty()).unwrap_or(iface);
            map.insert("interface".into(), Value::String(label));
        }
    }
    let total = response.get("total_entries").cloned().unwrap_or(Value::Null);
    json!({"rows": rows, "rowCount": rows.len(), "total": total, "current": current})
}

/// `killStatesAction`: a filter phrase and/or a rule id is required.
async fn kill_states(app: &App, params: &Value) -> Value {
    let filter = param(params, "filter");
    let filter = (!php_empty(&filter)).then(|| query_filter(&filter));
    let ruleid = param(params, "ruleid");
    let ruleid = (!php_empty(&ruleid)).then(|| hexval(&ruleid));
    if filter.is_none() && ruleid.is_none() {
        return json!({"result": "failed"});
    }
    let out = mvc::configdp(app, "filter kill states", &[filter.as_deref().unwrap_or(""), ruleid.as_deref().unwrap_or("")]).await;
    match serde_json::from_str::<Value>(out.trim()) {
        Ok(Value::Object(map)) => json!({"result": "ok", "dropped_states": map.get("dropped_states").cloned().unwrap_or(Value::Null)}),
        _ => json!({"result": "failed"}),
    }
}

/// `pfStatesAction`: the two lines `current entries` and the states hard limit.
pub fn pf_states(out: &str) -> Value {
    let text = out.trim();
    if text.is_empty() {
        return json!({"result": "failed"});
    }
    let lines: Vec<&str> = text.lines().collect();
    let second_word = |line: Option<&&str>| line.and_then(|l| l.split(' ').nth(1)).map(|w| Value::String(w.to_string())).unwrap_or(Value::Null);
    json!({"current": second_word(lines.first()), "limit": second_word(lines.get(1))})
}

/// `Util::isSubnet` (address/prefix with a valid prefix length).
fn parse_subnet(text: &str) -> Option<(IpAddr, u32)> {
    let (addr, bits) = text.split_once('/')?;
    let addr: IpAddr = addr.parse().ok()?;
    let bits: u32 = bits.parse().ok()?;
    let max = if addr.is_ipv4() { 32 } else { 128 };
    (bits <= max).then_some((addr, bits))
}

fn as_u128(addr: IpAddr) -> (u128, u32) {
    match addr {
        IpAddr::V4(v4) => (u128::from(u32::from(v4)), 32),
        IpAddr::V6(v6) => (u128::from(v6), 128),
    }
}

/// `Util::isIPInCIDR`.
pub fn ip_in_cidr(ip: &str, cidr: &str) -> bool {
    let (Ok(ip), Some((net, bits))) = (ip.parse::<IpAddr>(), parse_subnet(cidr)) else {
        return false;
    };
    if ip.is_ipv4() != net.is_ipv4() {
        return false;
    }
    let (ip, width) = as_u128(ip);
    let (net, _) = as_u128(net);
    if bits == 0 {
        return true;
    }
    let shift = width - bits;
    (ip >> shift) == (net >> shift)
}

/// `queryPfTopAction`: pftop rows, labelled by rule, filtered by networks and words.
async fn query_pf_top(app: &App, params: &Value) -> Value {
    let out = mvc::configd(app, "filter diag top").await;
    pf_top_page(&out, params)
}

pub fn pf_top_page(out: &str, params: &Value) -> Value {
    let pftop: Value = serde_json::from_str(out.trim()).unwrap_or_else(|_| json!({}));
    let mut clauses = Vec::new();
    let mut networks = Vec::new();
    for item in param(params, "searchPhrase").split_whitespace() {
        if item.is_empty() || item == "0" {
            continue;
        } else if parse_subnet(item).is_some() {
            networks.push(item.to_string());
        } else if item.parse::<IpAddr>().is_ok() {
            networks.push(format!("{item}/{}", if item.contains(':') { 128 } else { 32 }));
        } else {
            clauses.push(vec![item.to_string()]);
        }
    }
    let ruleid = param(params, "ruleid");
    let labels = pftop.get("metadata").and_then(|m| m.get("labels")).cloned().unwrap_or_else(|| json!({}));
    let records: Vec<Map<String, Value>> = match pftop.get("details") {
        Some(Value::Array(rows)) => rows.iter().filter_map(|row| row.as_object().cloned()).collect(),
        Some(Value::Object(rows)) => rows.values().filter_map(|row| row.as_object().cloned()).collect(),
        _ => Vec::new(),
    };
    let mut filter = |row: &mut Map<String, Value>| {
        let rule = row.get("rule").map(|r| match r {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        });
        if let Some(found) = rule.as_ref().and_then(|rule| labels.get(rule)) {
            row.insert("label".into(), found.get("rid").cloned().unwrap_or(Value::Null));
            row.insert("descr".into(), found.get("descr").cloned().unwrap_or(Value::Null));
        }
        if !php_empty(&ruleid) {
            let label = row.get("label").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if label != ruleid {
                return false;
            }
        }
        if networks.is_empty() {
            return true;
        }
        ["dst_addr", "src_addr", "gw_addr"].iter().any(|key| {
            let addr = row.get(*key).and_then(Value::as_str).unwrap_or("");
            networks.iter().any(|net| ip_in_cidr(addr, net))
        })
    };
    mvc::recordset_search(records, params, None, &mut filter, Some(clauses))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::firewall::mvc::tests::test_app;
    use crate::tests::{fake_configd, send};

    const STATES: &str = include_str!("../../../testdata/firewall/diag/list_states.json");
    const PFTOP: &str = include_str!("../../../testdata/firewall/diag/pftop.json");

    #[tokio::test]
    async fn rule_lookup_answers_mvc_filter_rules_from_the_config() {
        use tower::ServiceExt;
        let dir = std::env::temp_dir().join(format!("opn-rid-{}", crate::tests::uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(&config, r#"<opnsense><OPNsense><Firewall><Filter version="1.0.0"><rules><rule uuid="bcd9faf6-262d-4add-abc2-7f66113b4fb9"><description>Default allow LAN to any rule</description></rule></rules></Filter></Firewall></OPNsense></opnsense>"#).unwrap();
        let app = crate::App::new(config, opn_model::Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap());
        let request = axum::http::Request::builder().uri("/firewall_rule_lookup.php?rid=bcd9faf6-262d-4add-abc2-7f66113b4fb9").body(axum::body::Body::empty()).unwrap();
        let response = app.router().oneshot(request).await.unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::FOUND);
        assert_eq!(response.headers()["location"], "/#/ui/firewall/filter!search=bcd9faf6-262d-4add-abc2-7f66113b4fb9");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rule_lookup_redirects_like_the_php_page() {
        let rid = "ab12cd34ab12cd34ab12cd34ab12cd34";
        assert_eq!(lookup_location("ui/firewall/filter#0b6c1a3e-5f1d-4f37-9c8e-0c2b3f1a9e77", rid).as_deref(), Some("/ui/firewall/filter#search=ab12cd34ab12cd34ab12cd34ab12cd34"));
        assert_eq!(lookup_location("system_advanced_firewall.php#no_sshlockout", "x y").as_deref(), Some("/system_advanced_firewall.php#search=x+y"));
        assert_eq!(lookup_location("interfaces.php?if=wan#blockbogons", rid).as_deref(), Some("/interfaces.php?if=wan#blockbogons"));
        assert_eq!(lookup_location("firewall_rules.php?if=lan&id=3", rid).as_deref(), Some("/firewall_rules.php?if=lan&id=3"));
        assert_eq!(lookup_location("firewall_rules.php?if=lan", rid), None, "no id and no fragment: PHP sends no Location");
        assert_eq!(ui_location("/ui/firewall/filter#search=abc"), "/#/ui/firewall/filter!search=abc");
        assert_eq!(base64(b"ab"), "YWI=");
    }

    #[test]
    fn states_are_labelled_with_interface_descriptions() {
        let labels = vec![("lo0".to_string(), "loopback".to_string()), ("vtnet0".to_string(), "lan".to_string())];
        let page = states_page(STATES, &labels, 1);
        let rows = page["rows"].as_array().unwrap();
        assert!(!rows.is_empty(), "{page}");
        assert_eq!(page["rowCount"], rows.len());
        assert!(page["total"].as_i64().unwrap() >= rows.len() as i64);
        for row in rows {
            let iface = row["iface"].as_str().unwrap();
            let expect = labels.iter().find(|(d, _)| d == iface).map(|(_, l)| l.as_str()).unwrap_or(iface);
            assert_eq!(row["interface"], expect, "{row}");
        }
        assert_eq!(states_page("not json", &labels, 3), json!({"rows": [], "rowCount": 0, "total": 0, "current": 0}));
    }

    #[test]
    fn pftop_matches_networks_words_and_rule_labels() {
        let all = pf_top_page(PFTOP, &json!({"current": 1, "rowCount": -1}));
        let total = all["total"].as_u64().unwrap();
        assert!(total > 0, "{all}");
        let first = &all["rows"][0];
        assert!(first.get("descr").is_some(), "{first}");
        let src = first["src_addr"].as_str().unwrap().to_string();
        let by_net = pf_top_page(PFTOP, &json!({"searchPhrase": src}));
        assert!(by_net["total"].as_u64().unwrap() >= 1);
        let none = pf_top_page(PFTOP, &json!({"searchPhrase": "198.51.100.0/24"}));
        assert_eq!(none["total"], 0);
        let word = pf_top_page(PFTOP, &json!({"searchPhrase": "no-such-word-anywhere"}));
        assert_eq!(word["total"], 0);
        let rid = first["label"].as_str().unwrap_or("").to_string();
        if !rid.is_empty() {
            let by_rule = pf_top_page(PFTOP, &json!({"ruleid": rid}));
            assert!(by_rule["rows"].as_array().unwrap().iter().all(|r| r["label"] == first["label"]));
        }
    }

    #[test]
    fn cidr_and_sanitizers_follow_php() {
        assert!(ip_in_cidr("10.0.2.2", "10.0.2.0/24"));
        assert!(!ip_in_cidr("10.0.3.2", "10.0.2.0/24"));
        assert!(ip_in_cidr("fe80::1", "fe80::/10"));
        assert!(!ip_in_cidr("10.0.2.2", "fe80::/10"));
        assert_eq!(query_filter("a;b|c 1.2*#_-"), "abc 1.2*#_-");
        assert_eq!(hexval("ab/cd;"), "abcd");
        assert_eq!(pf_states("1 12\nstates 400000\n"), json!({"current": "12", "limit": "400000"}));
        assert_eq!(pf_states(""), json!({"result": "failed"}));
    }

    #[test]
    fn overview_counts_top_ten_and_other() {
        let records: Vec<Value> = (0..14).map(|i| json!({"dstport": format!("{}", 1000 + i % 12), "interface": "vtnet0"})).collect();
        let out = tally(&Value::Array(records.clone()), "dstport", &[]);
        assert_eq!(out.as_array().unwrap().len(), 11);
        assert_eq!(out[0], json!({"label": 1000, "value": 2}));
        assert_eq!(out[10], json!({"label": "other", "value": 2}));
        let by_if = tally(&Value::Array(records), "interface", &[("vtnet0".into(), "lan".into())]);
        assert_eq!(by_if, json!([{"label": "lan", "value": 14}]));
    }

    #[tokio::test]
    async fn actions_send_php_configd_events() {
        fn reply(event: &str) -> &'static str {
            if event.starts_with("filter list states") {
                r#"{"details":[{"iface":"vtnet0","id":"ab/cd"}],"total_entries":1}"#
            } else if event.starts_with("filter kill states") {
                r#"{"dropped_states":0}"#
            } else if event.starts_with("filter list rule_ids") {
                r#"[{"id":"abc","descr":"rule"}]"#
            } else if event.starts_with("filter diag state_size") {
                "12 34\nstates 400000\n"
            } else {
                "OK"
            }
        }
        let (socket, seen, thread) = fake_configd(reply, 5);
        let (app, dir) = test_app();
        let app = crate::App::with_socket(app.inner.config_path.clone(), app.inner.model.clone(), socket);
        let states = send(&app, "POST", "/api/diagnostics/firewall/query_states", r#"{"current":2,"rowCount":10,"searchPhrase":"a<b","ruleid":"x;y","sort":{"proto":"desc"}}"#).await;
        assert_eq!(states["rows"][0]["interface"], "lan", "{states}");
        assert_eq!(states["current"], 2);
        let refused = send(&app, "POST", "/api/diagnostics/firewall/kill_states", "{}").await;
        assert_eq!(refused, json!({"result": "failed"}));
        let killed = send(&app, "POST", "/api/diagnostics/firewall/kill_states", r#"{"filter":"agent-firewall-test"}"#).await;
        assert_eq!(killed, json!({"result": "ok", "dropped_states": 0}));
        let ids = send(&app, "GET", "/api/diagnostics/firewall/list_rule_ids", "").await;
        assert_eq!(ids["items"][0]["id"], "abc");
        let size = send(&app, "GET", "/api/diagnostics/firewall/pf_states", "").await;
        assert_eq!(size, json!({"current": "34", "limit": "400000"}));
        let dropped = send(&app, "POST", "/api/diagnostics/firewall/del_state/ab;12/cd", "{}").await;
        assert_eq!(dropped, json!({"result": "OK"}));
        let get = send(&app, "GET", "/api/diagnostics/firewall/flush_states", "").await;
        assert_eq!(get, json!({"result": "failed"}));
        thread.join().unwrap();
        let events = seen.lock().unwrap().clone();
        assert_eq!(events[0], "filter list states 'a&lt;b' '10' '10' 'xy' 'proto desc'");
        assert_eq!(events[1], "filter kill states 'agent-firewall-test' ''");
        assert_eq!(events[2], "filter list rule_ids");
        assert_eq!(events[3], "filter diag state_size");
        assert_eq!(events[4], "filter kill state 'ab12' 'cd'");
        let _ = std::fs::remove_dir_all(dir);
    }
}
