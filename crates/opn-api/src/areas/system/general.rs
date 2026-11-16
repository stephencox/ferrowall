//! System: Settings: General, the legacy `system_general.php`.
//!
//! `GET /api/core/system_general/get` is the page load: `pconfig` with the
//! keys PHP fills on GET, and the option lists the page renders (time zones,
//! languages, themes, gateways, interfaces). `POST /api/core/system_general/set`
//! takes the form fields PHP reads from `$_POST` (same names; multi-selects as
//! arrays; checkboxes as "yes"; the picture as base64 `picture` +
//! `picture_filename`, or `del_picture` "true") and answers
//! `{"result": "saved", "savemsg"}` or `{"result": "failed", "input_errors": [...]}`.
//! A save writes what PHP writes and then runs what PHP runs: stale DNS host
//! routes are deleted, `system_timezone_configure()` (copy the zone file to
//! /etc/localtime), `system_hostname_configure()` (`/bin/hostname`),
//! `system_resolver_configure()` (configd `dns reload`), `plugins_configure('dns')`
//! and `('dhcp')` (`pluginctl -c`), and `filter_configure()` (configd `filter reload`).

use std::net::IpAddr;

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::legacy::{self, child_text, flag, isset, list, php_empty, put, put_list, put_or_remove, remove, text};
use super::{configd_text, reply, Request};
use crate::App;

pub const SAVED: &str = "The changes have been applied successfully.";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if (request.module, request.controller) != ("core", "system_general") {
        return None;
    }
    let value = match request.action {
        "get" => get(app, &Lists::load(app).await),
        "set" if !request.is_get => {
            let body = request.body.cloned().unwrap_or(Value::Null);
            set(app, &body, &Lists::load(app).await).await
        }
        "set" => json!({"result": "failed"}),
        _ => return None,
    };
    Some(reply(value))
}

/// Ordered `{key: value}` of a configd JSON object (`serde_json::Map` sorts keys).
pub(super) fn ordered_pairs(text: &str) -> Vec<(String, String)> {
    struct Pairs(Vec<(String, String)>);
    impl<'de> serde::Deserialize<'de> for Pairs {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct Visit;
            impl<'de> serde::de::Visitor<'de> for Visit {
                type Value = Pairs;
                fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                    formatter.write_str("an object")
                }
                fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Pairs, A::Error> {
                    let mut out = Vec::new();
                    while let Some((key, value)) = map.next_entry::<String, Value>()? {
                        out.push((key, crate::areas::system::value_text(&value)));
                    }
                    Ok(Pairs(out))
                }
            }
            deserializer.deserialize_map(Visit)
        }
    }
    serde_json::from_str::<Pairs>(text.trim()).map(|pairs| pairs.0).unwrap_or_default()
}

/// The lists the page draws from the system.
pub(super) struct Lists {
    pub timezones: Vec<String>,
    pub locales: Vec<(String, String)>,
    pub themes: Vec<String>,
    pub ifconfig: Value,
    pub router: fn(&str, &str) -> Option<String>,
}

impl Lists {
    async fn load(app: &App) -> Self {
        let mut timezones: Vec<String> = ordered_pairs(&configd_text(app, "system list timezones").await).into_iter().map(|(key, _)| key).collect();
        timezones.sort_by(|left, right| crate::natural_cmp(left, right));
        let locales = ordered_pairs(&configd_text(app, "system list locales").await);
        let mut themes: Vec<String> = std::fs::read_dir("/usr/local/opnsense/www/themes")
            .map(|entries| entries.flatten().filter(|entry| entry.path().is_dir()).filter_map(|entry| entry.file_name().to_str().map(str::to_string)).collect())
            .unwrap_or_default();
        themes.sort();
        let ifconfig = super::decode(&configd_text(app, "interface list ifconfig").await).unwrap_or(Value::Null);
        Lists { timezones, locales, themes, ifconfig, router: super::routing::router_file }
    }
}

/// `gatewaysIndexedByName()` with its defaults: no disabled, loopback or inactive gateways.
fn gateways(document: &Document, router: fn(&str, &str) -> Option<String>) -> Vec<Map<String, Value>> {
    super::routing::gateways(document, &router)
        .into_iter()
        .filter(|gateway| php_empty(gateway.get("disabled")) && !php_empty(gateway.get("if")))
        .collect()
}

fn system(document: &Document) -> Option<&Element> {
    document.root.child("system")
}

fn get(app: &App, lists: &Lists) -> Value {
    let Ok(document) = crate::load_config(app) else { return json!({"result": "failed"}) };
    let sys = system(&document);
    let split = |name: &str, by: char| -> Vec<String> {
        child_text(sys, name).filter(|text| !text.is_empty()).map(|text| text.split(by).map(str::to_string).collect()).unwrap_or_default()
    };
    let mut pconfig = Map::new();
    pconfig.insert("dnsallowoverride".into(), json!(!php_empty(child_text(sys, "dnsallowoverride").map(Value::String).as_ref())));
    pconfig.insert("dnsallowoverride_exclude".into(), json!(split("dnsallowoverride_exclude", ',')));
    pconfig.insert("dnslocalhost".into(), json!(isset(sys, "dnslocalhost")));
    pconfig.insert("dnssearchdomain".into(), json!(split("dnssearchdomain", ',')));
    pconfig.insert("domain".into(), json!(child_text(sys, "domain")));
    pconfig.insert("hostname".into(), json!(child_text(sys, "hostname")));
    pconfig.insert("language".into(), json!(child_text(sys, "language")));
    pconfig.insert("prefer_ipv4".into(), json!(isset(sys, "prefer_ipv4")));
    pconfig.insert("theme".into(), json!(document.root.child("theme").map(Element::text).unwrap_or_default()));
    pconfig.insert("timezone".into(), json!(child_text(sys, "timezone").filter(|zone| !zone.is_empty()).unwrap_or_else(|| "Etc/UTC".into())));
    pconfig.insert("picture".into(), json!(child_text(sys, "picture")));
    pconfig.insert("picture_filename".into(), json!(child_text(sys, "picture_filename")));
    pconfig.insert("gw_switch_default".into(), json!(isset(sys, "gw_switch_default")));
    let servers: Vec<String> = sys.map(|sys| sys.children_named("dnsserver").map(Element::text).collect()).unwrap_or_default();
    for counter in 1..9 {
        let server = servers.get(counter - 1).filter(|server| !server.is_empty()).cloned();
        pconfig.insert(format!("dns{counter}"), json!(server));
        let gateway = child_text(sys, &format!("dns{counter}gw")).filter(|gw| !gw.is_empty()).unwrap_or_else(|| "none".into());
        pconfig.insert(format!("dns{counter}gw"), json!(gateway));
    }
    let gateway_options: Vec<Value> = gateways(&document, lists.router)
        .iter()
        .map(|gateway| {
            let field = |key: &str| gateway.get(key).map(super::value_text).unwrap_or_default();
            json!([field("name"), format!("{} - {} - {}", field("name"), field("interface"), field("gateway"))])
        })
        .collect();
    json!({
        "pconfig": pconfig,
        "options": {
            "timezones": lists.timezones,
            "languages": lists.locales.iter().map(|(code, label)| json!([code, label])).collect::<Vec<_>>(),
            "themes": lists.themes,
            "gateways": gateway_options,
            "interfaces": legacy::config_interfaces(&document, true).into_iter().map(|(name, descr)| json!([name, descr])).collect::<Vec<_>>(),
        },
    })
}

/// `gen_subnet()` + `/bits` of an interface address.
fn network(address: &str, bits: u32) -> Option<(IpAddr, u32)> {
    match address.parse::<IpAddr>().ok()? {
        IpAddr::V4(v4) => {
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits.min(32)) };
            Some((IpAddr::V4((u32::from(v4) & mask).into()), bits.min(32)))
        }
        IpAddr::V6(v6) => {
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits.min(128)) };
            Some((IpAddr::V6((u128::from(v6) & mask).into()), bits.min(128)))
        }
    }
}

fn in_network(address: &str, (net, bits): (IpAddr, u32)) -> bool {
    match (address.split('%').next().unwrap_or("").parse::<IpAddr>(), net) {
        (Ok(IpAddr::V4(a)), IpAddr::V4(n)) => {
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
            u32::from(a) & mask == u32::from(n) & mask
        }
        (Ok(IpAddr::V6(a)), IpAddr::V6(n)) => {
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
            u128::from(a) & mask == u128::from(n) & mask
        }
        _ => false,
    }
}

/// Directly attached networks (`legacy_interfaces_details()`) plus static route networks.
fn direct_networks(document: &Document, ifconfig: &Value) -> Vec<(IpAddr, u32)> {
    let mut out = Vec::new();
    if let Some(interfaces) = ifconfig.as_object() {
        for details in interfaces.values() {
            for family in ["ipv4", "ipv6"] {
                for address in details.get(family).and_then(Value::as_array).into_iter().flatten() {
                    let ip = address.get("ipaddr").map(super::value_text).unwrap_or_default();
                    let bits = address.get("subnetbits").and_then(|bits| bits.as_u64().or_else(|| super::value_text(bits).parse().ok())).unwrap_or(0) as u32;
                    if let Some(net) = network(&ip, bits) {
                        out.push(net);
                    }
                }
            }
        }
    }
    // get_staticroutes(true): the configured route networks.
    for routes in document.root.children_named("staticroutes") {
        for route in routes.children_named("route") {
            let net = route.child("network").map(Element::text).unwrap_or_default();
            if let Some((ip, bits)) = net.split_once('/') {
                if let Some(parsed) = bits.parse().ok().and_then(|bits| network(ip, bits)) {
                    out.push(parsed);
                }
            }
        }
    }
    out
}

/// `do_input_validation()`'s control character check over every posted string.
pub(super) fn control_characters(body: &Value, names: &[(&str, &str)], errors: &mut Vec<String>) {
    if let Some(map) = body.as_object() {
        for (key, value) in map {
            if let Value::String(text) = value {
                if text.chars().any(|c| matches!(c as u32, 0x00..=0x08 | 0x0b | 0x0c | 0x0e..=0x1f)) {
                    let label = names.iter().find(|(name, _)| name == key).map(|(_, label)| *label).unwrap_or(key);
                    errors.push(format!("The field {label} contains invalid characters."));
                }
            }
        }
    }
}

pub(super) fn validate(document: &Document, body: &Value, lists: &Lists, gateways: &[Map<String, Value>]) -> Vec<String> {
    let mut errors = Vec::new();
    let picture = text(body, "picture");
    if !picture.is_empty() && picture.len() / 4 * 3 > 10 * 1024 * 1024 {
        errors.push("The image file is too large. Please upload something smaller than 10MB.".into());
    }
    control_characters(body, &[("hostname", "Hostname"), ("domain", "Domain")], &mut errors);
    for (field, label) in [("hostname", "Hostname"), ("domain", "Domain")] {
        if php_empty(body.get(field)) {
            errors.push(format!("The field {label} is required."));
        }
    }
    let hostname = text(body, "hostname");
    if !php_empty(body.get("hostname")) && !legacy::is_hostname(&hostname) {
        errors.push("The hostname may only contain the characters a-z, 0-9 and '-'.".into());
    }
    let domain = text(body, "domain");
    if !php_empty(body.get("domain")) && !legacy::is_domain(&domain, false) {
        errors.push("The domain may only contain the characters a-z, 0-9, '-' and '.'.".into());
    }
    for search in list(body, "dnssearchdomain") {
        if !legacy::is_domain(&search, true) {
            errors.push("A search domain may only contain the characters a-z, 0-9, '-' and '.'.".into());
        }
    }
    if !lists.timezones.contains(&text(body, "timezone")) {
        errors.push("The selected time zone is invalid.".into());
    }
    let networks = direct_networks(document, &lists.ifconfig);
    for counter in 1..9 {
        let server = text(body, &format!("dns{counter}"));
        let gateway = text(body, &format!("dns{counter}gw"));
        if !php_empty(body.get(format!("dns{counter}").as_str())) && !legacy::is_ip(&server) {
            errors.push(format!("A valid IP address must be specified for DNS server \"{counter}\"."));
            continue;
        }
        if gateway.is_empty() || gateway == "none" {
            continue;
        }
        if legacy::is_ip(&server) {
            let protocol = gateways.iter().find(|item| item.get("name").map(super::value_text).as_deref() == Some(gateway.as_str())).and_then(|item| item.get("ipprotocol")).map(super::value_text).unwrap_or_default();
            if legacy::is_ipv4(&server) && protocol != "inet" {
                errors.push(format!("You can not specify IPv6 gateway '{gateway}' for IPv4 DNS server '{server}'"));
                continue;
            }
            if legacy::is_ipv6(&server) && protocol != "inet6" {
                errors.push(format!("You can not specify IPv4 gateway '{gateway}' for IPv6 DNS server '{server}'"));
                continue;
            }
        } else {
            errors.push(format!("A valid IP address must be specified for DNS server \"{counter}\"."));
            continue;
        }
        if networks.iter().any(|net| in_network(&server, *net)) {
            errors.push(format!("You can not assign a gateway to DNS server \"{server}\" which is on a directly connected network."));
        }
    }
    errors
}

async fn set(app: &App, body: &Value, lists: &Lists) -> Value {
    let (stale, errors) = {
        let _guard = app.inner.gate.lock().expect("lock");
        let Ok(mut document) = crate::load_config(app) else { return json!({"result": "failed"}) };
        let gateway_list = gateways(&document, lists.router);
        let errors = validate(&document, body, lists, &gateway_list);
        if !errors.is_empty() {
            (Vec::new(), errors)
        } else {
            let stale = write(&mut document, body);
            if let Err(message) = crate::store_config(app, &document) {
                return json!({"result": "failed", "input_errors": [message]});
            }
            (stale, errors)
        }
    };
    if !errors.is_empty() {
        return json!({"result": "failed", "input_errors": errors});
    }
    let document = crate::load_config(app).ok();
    let sys = document.as_ref().and_then(system);
    for route in stale {
        // system_host_route($staleroute, null): an explicit delete.
        let family = if legacy::is_ipv4(&route) { "-inet" } else { "-inet6" };
        legacy::exec("/sbin/route", &["delete", "-host", family, &route]);
    }
    // system_timezone_configure()
    let zone = child_text(sys, "timezone").unwrap_or_default();
    let zone = if zone.is_empty() || !lists.timezones.contains(&zone) { "Etc/UTC".to_string() } else { zone };
    legacy::copy(&format!("/usr/share/zoneinfo/{zone}"), "/etc/localtime");
    // system_hostname_configure()
    let fqdn = format!("{}.{}", child_text(sys, "hostname").unwrap_or_default(), child_text(sys, "domain").unwrap_or_default());
    legacy::exec("/bin/hostname", &[&fqdn]);
    // system_resolver_configure()
    configd_text(app, "dns reload").await;
    legacy::exec("/usr/local/sbin/pluginctl", &["-c", "dns"]);
    legacy::exec("/usr/local/sbin/pluginctl", &["-c", "dhcp"]);
    // filter_configure()
    configd_text(app, "filter reload").await;
    json!({"result": "saved", "savemsg": SAVED})
}

/// The `$config` writes of a valid post; returns the stale DNS host routes.
fn write(document: &mut Document, body: &Value) -> Vec<String> {
    let picture = text(body, "picture");
    let picture_filename = text(body, "picture_filename");
    let theme = text(body, "theme");
    put(&mut document.root, "theme", &theme);
    let sys = document.root.child_mut("system");
    if !php_empty(body.get("picture")) && !php_empty(body.get("picture_filename")) {
        put(sys, "picture", &picture);
        put(sys, "picture_filename", &picture_filename);
    } else if text(body, "del_picture") == "true" {
        remove(sys, "picture");
        remove(sys, "picture_filename");
    }
    put(sys, "domain", &text(body, "domain"));
    put(sys, "hostname", &text(body, "hostname"));
    put(sys, "language", &text(body, "language"));
    put(sys, "timezone", &text(body, "timezone"));
    flag(sys, "prefer_ipv4", !php_empty(body.get("prefer_ipv4")));
    put(sys, "dnsallowoverride", if php_empty(body.get("dnsallowoverride")) { "0" } else { "1" });
    put(sys, "dnsallowoverride_exclude", &list(body, "dnsallowoverride_exclude").join(","));
    // `$pconfig['dnslocalhost'] == 'yes'` (true compares equal too)
    let localhost = body.get("dnslocalhost").is_some_and(|value| value == "yes" || value == &Value::Bool(true));
    flag(sys, "dnslocalhost", localhost);
    let search = list(body, "dnssearchdomain");
    put_or_remove(sys, "dnssearchdomain", &search.join(","), !search.is_empty());
    flag(sys, "gw_switch_default", !php_empty(body.get("gw_switch_default")));

    let old_servers: Vec<String> = sys.children_named("dnsserver").map(Element::text).collect();
    let mut servers = Vec::new();
    let mut out_counter = 0;
    let mut stale = Vec::new();
    for counter in 1..9 {
        let gw_name = format!("dns{counter}gw");
        let old_gw = child_text(Some(sys), &gw_name).filter(|gw| !gw.is_empty()).unwrap_or_else(|| "none".into());
        let this_gw = text(body, &gw_name);
        let server = text(body, &format!("dns{counter}"));
        if !php_empty(body.get(format!("dns{counter}").as_str())) {
            servers.push(server.clone());
        }
        put(sys, &gw_name, "none");
        if !php_empty(body.get(gw_name.as_str())) {
            out_counter += 1;
            put(sys, &format!("dns{out_counter}gw"), &this_gw);
        }
        let old_server = old_servers.get(counter - 1).cloned().unwrap_or_default();
        if old_gw != "none" && (old_gw != this_gw || old_server != server) {
            stale.push(old_server);
        }
    }
    put_list(sys, "dnsserver", &servers);
    stale
}

/// `system_general.php?getpic=true`: the dashboard picture as PHP sends it
/// (`Content-Disposition: inline`, `image/<extension>`, the decoded bytes; an
/// empty body when no picture is stored).
pub(crate) fn picture(app: &App) -> Response {
    use axum::http::header;
    use axum::response::IntoResponse;
    let document = crate::load_config(app).ok();
    let system = document.as_ref().and_then(|document| document.root.child("system"));
    let field = |name: &str| child_text(system, name).unwrap_or_default();
    let filename = field("picture_filename");
    // explode(".", $filename)[1]
    let kind = filename.split('.').nth(1).unwrap_or("").to_string();
    let stored = field("picture");
    let data = if stored.is_empty() { Vec::new() } else { legacy::base64_decode(&stored) };
    (
        [
            (header::CONTENT_DISPOSITION, format!("inline; filename=\"{filename}\"")),
            (header::CONTENT_TYPE, format!("image/{kind}")),
            // session_start()'s nocache limiter, which every PHP page answers with.
            (header::EXPIRES, "Thu, 19 Nov 1981 08:52:00 GMT".to_string()),
            (header::CACHE_CONTROL, "no-store, no-cache, must-revalidate".to_string()),
            (header::PRAGMA, "no-cache".to_string()),
        ],
        data,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fake_configd, send};

    const TIMEZONES: &str = r#"{"Europe\/Amsterdam":"Europe\/Amsterdam","Etc\/UTC":"Etc\/UTC","Pacific\/Auckland":"Pacific\/Auckland"}"#;
    const LOCALES: &str = include_str!("../../../testdata/system/system_list_locales.txt");
    const IFCONFIG: &str = include_str!("../../../testdata/system/interface_list_ifconfig.txt");

    fn reply_for(event: &str) -> &'static str {
        match event {
            "system list timezones" => TIMEZONES,
            "system list locales" => LOCALES,
            "interface list ifconfig" => IFCONFIG,
            _ => "OK\n",
        }
    }

    const CONFIG: &str = r#"<opnsense><theme>opnsense</theme><system><hostname>labgate</hostname><domain>internal</domain><dnsallowoverride>1</dnsallowoverride><dnsallowoverride_exclude/><timezone>Etc/UTC</timezone><dnsserver>192.0.2.53</dnsserver><dns1gw>WAN_GW</dns1gw><webgui><protocol>https</protocol></webgui></system><interfaces><lan><if>vtnet0</if><enable>1</enable><descr>LAN</descr><ipaddr>10.0.2.15</ipaddr><subnet>24</subnet></lan><wan><if>vtnet1</if><enable>1</enable><ipaddr>dhcp</ipaddr></wan></interfaces><gateways><gateway_item uuid="0b3c8f4a-5a43-4f3c-9d53-1f6a2b7f0f01"><interface>lan</interface><gateway>10.0.2.2</gateway><name>LAN_GW</name><ipprotocol>inet</ipprotocol></gateway_item></gateways></opnsense>"#;

    #[tokio::test]
    async fn get_reads_the_php_pconfig_and_option_lists() {
        let (socket, _seen, _server) = fake_configd(reply_for, 8);
        let (app, dir) = super::super::testing::app_with(CONFIG, socket);
        let page = send(&app, "GET", "/api/core/system_general/get", "").await;
        let pconfig = &page["pconfig"];
        assert_eq!(pconfig["hostname"], "labgate");
        assert_eq!(pconfig["dnsallowoverride"], true);
        assert_eq!(pconfig["dnsallowoverride_exclude"], json!([]));
        assert_eq!(pconfig["dns1"], "192.0.2.53");
        assert_eq!(pconfig["dns2"], Value::Null);
        assert_eq!(pconfig["dns1gw"], "WAN_GW");
        assert_eq!(pconfig["dns2gw"], "none");
        assert_eq!(pconfig["theme"], "opnsense");
        assert_eq!(page["options"]["timezones"], json!(["Etc/UTC", "Europe/Amsterdam", "Pacific/Auckland"]));
        assert_eq!(page["options"]["languages"][0], json!(["en_US", "English"]), "configd order is kept");
        assert_eq!(page["options"]["gateways"][0], json!(["LAN_GW", "LAN_GW - lan - 10.0.2.2"]));
        assert_eq!(page["options"]["interfaces"], json!([["lan", "LAN"], ["wan", "WAN"]]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn invalid_posts_are_refused_with_php_messages() {
        let (socket, _seen, _server) = fake_configd(reply_for, 8);
        let (app, dir) = super::super::testing::app_with(CONFIG, socket);
        let body = json!({"hostname": "-bad", "domain": "", "timezone": "Mars/Base", "dnssearchdomain": ["ok.example", "bad_x"], "dns1": "10.0.2.9", "dns1gw": "LAN_GW", "dns2": "nope", "dns2gw": "none", "dns3": "2001:db8::1", "dns3gw": "LAN_GW"});
        let failed = send(&app, "POST", "/api/core/system_general/set", &body.to_string()).await;
        assert_eq!(failed["result"], "failed");
        let errors: Vec<&str> = failed["input_errors"].as_array().unwrap().iter().map(|e| e.as_str().unwrap()).collect();
        assert_eq!(errors, [
            "The field Domain is required.",
            "The hostname may only contain the characters a-z, 0-9 and '-'.",
            "A search domain may only contain the characters a-z, 0-9, '-' and '.'.",
            "The selected time zone is invalid.",
            "You can not assign a gateway to DNS server \"10.0.2.9\" which is on a directly connected network.",
            "A valid IP address must be specified for DNS server \"2\".",
            "You can not specify IPv4 gateway 'LAN_GW' for IPv6 DNS server '2001:db8::1'",
        ]);
        assert_eq!(std::fs::read_to_string(dir.join("config.xml")).unwrap(), CONFIG);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_save_writes_like_php_and_runs_the_configure_hooks() {
        let (socket, seen, _server) = fake_configd(reply_for, 16);
        let (app, dir) = super::super::testing::app_with(CONFIG, socket);
        legacy::take_executed();
        let body = json!({"hostname": "labgate", "domain": "internal", "timezone": "Europe/Amsterdam", "language": "en_US", "theme": "opnsense-dark",
            "prefer_ipv4": "yes", "dns1": "198.51.100.53", "dns1gw": "none", "dns2": "", "dns2gw": "none", "dns3": "192.0.2.10", "dns3gw": "none",
            "dnssearchdomain": ["lab.example"], "dnsallowoverride": "", "dnsallowoverride_exclude": ["wan"], "dnslocalhost": "yes", "gw_switch_default": "yes",
            "picture": "iVBORw0KGgo=", "picture_filename": "logo.png"});
        let saved = send(&app, "POST", "/api/core/system_general/set", &body.to_string()).await;
        assert_eq!(saved, json!({"result": "saved", "savemsg": SAVED}));
        let xml = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        for part in ["<theme>opnsense-dark</theme>", "<timezone>Europe/Amsterdam</timezone>", "<prefer_ipv4>1</prefer_ipv4>", "<dnsallowoverride>0</dnsallowoverride>",
            "<dnsallowoverride_exclude>wan</dnsallowoverride_exclude>", "<dnslocalhost>1</dnslocalhost>", "<dnssearchdomain>lab.example</dnssearchdomain>",
            "<gw_switch_default>1</gw_switch_default>", "<dnsserver>198.51.100.53</dnsserver>", "<dnsserver>192.0.2.10</dnsserver>", "<dns1gw>none</dns1gw>",
            "<dns8gw>none</dns8gw>", "<picture>iVBORw0KGgo=</picture>", "<picture_filename>logo.png</picture_filename>"] {
            assert!(xml.contains(part), "{part} in {xml}");
        }
        let run = legacy::take_executed();
        assert_eq!(run, [
            "/sbin/route delete -host -inet 192.0.2.53",
            "copy /usr/share/zoneinfo/Europe/Amsterdam /etc/localtime",
            "/bin/hostname labgate.internal",
            "/usr/local/sbin/pluginctl -c dns",
            "/usr/local/sbin/pluginctl -c dhcp",
        ]);
        let events = seen.lock().unwrap().clone();
        let tail: Vec<&str> = events.iter().map(String::as_str).filter(|event| !event.starts_with("system list") && *event != "interface list ifconfig").collect();
        assert_eq!(tail, ["dns reload", "filter reload"]);

        // An unchecked prefer_ipv4 and an empty search domain list remove the elements; del_picture drops the picture.
        let body = json!({"hostname": "labgate", "domain": "internal", "timezone": "Etc/UTC", "del_picture": "true", "dns1gw": "none"});
        assert_eq!(send(&app, "POST", "/api/core/system_general/set", &body.to_string()).await["result"], "saved");
        let xml = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        for gone in ["prefer_ipv4", "dnssearchdomain", "picture", "dnslocalhost", "gw_switch_default"] {
            assert!(!xml.contains(&format!("<{gone}>")), "{gone} in {xml}");
        }
        assert!(xml.contains("<dnsserver/>"), "{xml}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

