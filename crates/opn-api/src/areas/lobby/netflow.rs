//! Reporting: NetFlow and Reporting: Insight.
//!
//! Ported from the OPNsense 26.7 controllers `Diagnostics/Api/NetflowController`
//! (`isEnabled`, `getconfig`, `setconfig`, `reconfigure`, `status`,
//! `cacheStats`, `reset`), `Diagnostics/Api/NetworkinsightController`
//! (`timeserie`, `top`, `getMetadata`, `getInterfaces`, `getProtocols`,
//! `getServices`, `export`) and `DnsController::reverseLookup`, which the
//! Insight page calls for its "Reverse lookup" switch.
//!
//! Phalcon dispatches `cache_stats`, `cacheStats` and `cachestats` to the same
//! method, so actions are matched without underscores and case.
//! `Backend::configdRun` answers `''` for a failed or `Execute error` call;
//! `configd_text` does the same.

mod insight;
mod ordered;

use axum::response::{IntoResponse, Response};
use serde_json::{json, Map, Value};

use super::super::Request;
use crate::{configd, App, ContainerSpec, Json};
use ordered::J;

const MODEL: &str = "OPNsense/Diagnostics/Netflow.xml";
/// What `setconfig` adds to the destinations when local capture is on.
const LOCAL_TARGET: &str = "127.0.0.1:2056";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "diagnostics" {
        return None;
    }
    let action = request.action.replace('_', "").to_ascii_lowercase();
    match request.controller {
        "netflow" => netflow(app, request, &action).await,
        "networkinsight" => insight::answer(app, request, &action).await,
        "dns" if action == "reverselookup" => Some(insight::reverse_lookup(request).await),
        _ => None,
    }
}

fn spec() -> ContainerSpec {
    ContainerSpec { model: MODEL, name: "netflow", sections: None }
}

async fn netflow(app: &App, request: &Request<'_>, action: &str) -> Option<Response> {
    let response = match action {
        "isenabled" => reply(is_enabled(&stored(app))),
        "getconfig" => {
            if request.is_get {
                get_config(app).into_response()
            } else {
                reply(json!([]))
            }
        }
        "setconfig" => {
            if request.is_get {
                reply(json!({"result": "failed"}))
            } else {
                reply(set_config(app, request.body).await)
            }
        }
        "reconfigure" => {
            if request.is_get {
                reply(json!({"status": "error"}))
            } else {
                reply(reconfigure(app).await)
            }
        }
        "status" => reply(status(&configd_text(app, "netflow status").await)),
        "cachestats" => cache_stats(&configd_text(app, "netflow cache stats json").await).into_response(),
        "reset" => {
            if request.is_get {
                reply(json!({"status": "failed"}))
            } else {
                reply(json!({"status": configd_text(app, "netflow flush").await}))
            }
        }
        _ => return None,
    };
    Some(response)
}

fn reply(value: Value) -> Response {
    Json(value).into_response()
}

/// `Backend::configdRun`: the reply text, `''` when the call fails.
async fn configd_text(app: &App, event: &str) -> String {
    match configd::run(&app.inner.configd_socket, event).await {
        Ok(text) => text,
        Err(text) if text.trim_start().starts_with("Action not allowed or missing") => text,
        Err(_) => String::new(),
    }
}

/// The stored NetFlow settings with model defaults, as flat strings.
fn stored(app: &App) -> Value {
    crate::container_get(app, &spec()).0.get("netflow").cloned().unwrap_or_else(|| json!({}))
}

fn leaf(values: &Value, path: &str) -> String {
    let mut cursor = values;
    for part in path.split('.') {
        match cursor.get(part) {
            Some(next) => cursor = next,
            None => return String::new(),
        }
    }
    match cursor {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(true) => "1".into(),
        _ => String::new(),
    }
}

/// `isEnabledAction`.
fn is_enabled(values: &Value) -> Value {
    let mut result = json!({"netflow": 0, "local": 0});
    if !leaf(values, "capture.targets").is_empty() && !leaf(values, "capture.interfaces").is_empty() {
        result["netflow"] = json!(1);
        if leaf(values, "collect.enable") == "1" {
            result["local"] = json!(1);
        }
    }
    result
}

/// `getconfigAction`: `$mdlNetflow->getNodes()`, where list fields are the
/// option maps the form widgets read (`{"lan": {"value": "LAN", "selected": 1}}`).
fn get_config(app: &App) -> J {
    let values = stored(app);
    let interfaces = {
        let _guard = app.inner.gate.lock().expect("lock");
        crate::load_config(app).map(|document| interface_options(&document.root)).unwrap_or_default()
    };
    let mut capture = J::obj();
    capture.set("interfaces", option_map(&interfaces, &leaf(&values, "capture.interfaces")));
    capture.set("egress_only", option_map(&interfaces, &leaf(&values, "capture.egress_only")));
    let versions = [("v5".to_string(), "v5".to_string()), ("v9".to_string(), "v9".to_string())];
    capture.set("version", option_map(&versions, &leaf(&values, "capture.version")));
    capture.set("targets", csv_map(&leaf(&values, "capture.targets")));
    let mut collect = J::obj();
    collect.set("enable", J::str(leaf(&values, "collect.enable")));
    let mut netflow = J::obj();
    netflow.set("capture", capture);
    netflow.set("collect", collect);
    netflow.set("activeTimeout", J::str(leaf(&values, "activeTimeout")));
    netflow.set("inactiveTimeout", J::str(leaf(&values, "inactiveTimeout")));
    let mut result = J::obj();
    result.set("netflow", netflow);
    result
}

/// `BaseListField::getNodeData` for an option list.
fn option_map(options: &[(String, String)], value: &str) -> J {
    let picked: Vec<&str> = value.split(',').collect();
    let mut map = J::obj();
    for (key, label) in options {
        let mut entry = J::obj();
        entry.set("value", J::str(label.clone()));
        entry.set("selected", J::int(i64::from(picked.contains(&key.as_str()))));
        map.set(key, entry);
    }
    map
}

/// `IPPortField` with `AsList`: every stored item, selected.
fn csv_map(value: &str) -> J {
    let mut map = J::obj();
    for item in value.split(',') {
        let mut entry = J::obj();
        entry.set("value", J::str(item));
        entry.set("selected", J::int(1));
        map.set(item, entry);
    }
    map
}

/// `InterfaceField` options for the NetFlow model: no dynamic interfaces,
/// filter `enable` on `/^(?!0).*$/` (a missing tag counts as "0"), labelled
/// by description or the upper-cased key, then `natcasesort`.
fn interface_options(root: &opn_model::Element) -> Vec<(String, String)> {
    let Some(interfaces) = root.child("interfaces") else {
        return Vec::new();
    };
    let mut options: Vec<(String, String)> = Vec::new();
    for element in interfaces.element_children() {
        let text = |name: &str| element.child(name).map(|node| node.text());
        let dynamic = text("internal_dynamic").unwrap_or_default();
        if !dynamic.is_empty() && dynamic != "0" {
            continue;
        }
        let enable = text("enable").unwrap_or_else(|| "0".into());
        if enable.starts_with('0') {
            continue;
        }
        let descr = text("descr").unwrap_or_default();
        let label = if descr.is_empty() { element.name.to_uppercase() } else { descr };
        match options.iter_mut().find(|(key, _)| *key == element.name) {
            Some(entry) => entry.1 = label,
            None => options.push((element.name.clone(), label)),
        }
    }
    options.sort_by(|a, b| natcase(&a.1, &b.1));
    options
}

/// `strnatcasecmp`: digit runs compare as numbers, the rest without case.
fn natcase(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(text: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for ch in text.chars() {
            let digit = ch.is_ascii_digit();
            match out.last_mut() {
                Some((kind, chunk)) if *kind == digit => chunk.push(ch),
                _ => out.push((digit, ch.to_string())),
            }
        }
        out
    }
    let (left, right) = (chunks(a), chunks(b));
    for (x, y) in left.iter().zip(right.iter()) {
        let order = match (x.0, y.0) {
            (true, true) => {
                let (xs, ys) = (x.1.trim_start_matches('0'), y.1.trim_start_matches('0'));
                xs.len().cmp(&ys.len()).then_with(|| xs.cmp(ys))
            }
            _ => x.1.to_lowercase().cmp(&y.1.to_lowercase()),
        };
        if order.is_ne() {
            return order;
        }
    }
    left.len().cmp(&right.len())
}

/// `setconfigAction`: apply the posted `netflow` values, add the local
/// collector as a destination when "Capture local" is on, validate, save.
/// Nothing is sent to configd; "Apply" (`reconfigure`) does that.
async fn set_config(app: &App, body: Option<&Value>) -> Value {
    let Some(Value::Object(posted)) = body.and_then(|body| body.get("netflow")) else {
        return json!({"result": "failed"});
    };
    let mut posted = posted.clone();
    let current = stored(app);
    let posted_leaf = |posted: &Map<String, Value>, section: &str, key: &str| {
        posted.get(section).and_then(|value| value.get(key)).map(|value| match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(true) => "1".into(),
            _ => String::new(),
        })
    };
    let enable = posted_leaf(&posted, "collect", "enable").unwrap_or_else(|| leaf(&current, "collect.enable"));
    if enable == "1" {
        let targets = posted_leaf(&posted, "capture", "targets").unwrap_or_else(|| leaf(&current, "capture.targets"));
        if !targets.contains(LOCAL_TARGET) {
            let mut list: Vec<&str> = if targets.is_empty() { Vec::new() } else { targets.split(',').collect() };
            list.push(LOCAL_TARGET);
            let joined = list.join(",");
            let capture = posted.entry("capture").or_insert_with(|| json!({}));
            if !capture.is_object() {
                *capture = json!({});
            }
            capture["targets"] = Value::String(joined);
        }
    }
    let body = json!({"netflow": Value::Object(posted)});
    let mut result = crate::container_set(app, &spec(), Some(&body)).await.0;
    if let Some(object) = result.as_object_mut() {
        if object.get("result").and_then(Value::as_str) == Some("saved") {
            return json!({"result": "saved"});
        }
        object.shift_remove("errorMessage");
    }
    result
}

/// `reconfigureAction`. Every reply is ignored except the collector status.
async fn reconfigure(app: &App) -> Value {
    for event in ["template reload OPNsense/Netflow", "netflow stop", "netflow start"] {
        configd_text(app, event).await;
    }
    if leaf(&stored(app), "collect.enable") == "1" {
        let response = configd_text(app, "netflow collect status").await;
        if response.find("not running").is_some_and(|position| position > 0) {
            configd_text(app, "netflow collect start").await;
        }
        configd_text(app, "netflow aggregate restart").await;
    } else {
        configd_text(app, "netflow collect stop").await;
        configd_text(app, "netflow aggregate stop").await;
    }
    json!({"status": "ok"})
}

/// `statusAction`: `netflow is active (flows : 2)` gives two collectors.
fn status(reply: &str) -> Value {
    let status = reply.trim();
    if status.contains("netflow is active") {
        let after = status.split(':').nth(1).unwrap_or("");
        let collectors = after.split(')').next().unwrap_or("").trim();
        json!({"status": "active", "collectors": collectors})
    } else {
        json!({"status": "inactive"})
    }
}

/// `cacheStatsAction`: the decoded reply, or `[]` when PHP's `$stats != null` fails.
fn cache_stats(reply: &str) -> J {
    match ordered::decode(reply) {
        Some(stats) if !php_loose_null(&stats) => stats,
        _ => J::Arr(Vec::new()),
    }
}

/// `$value == null` in PHP: null, false, 0, "" and empty arrays.
pub(super) fn php_loose_null(value: &J) -> bool {
    match value {
        J::Str(text) => text.is_empty(),
        other => other.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fake_configd, send, uuid_nonce};

    const GUEST_INTERFACES: &str = "<interfaces><lan><enable>1</enable><if>vtnet0</if><ipaddr>192.168.1.1</ipaddr></lan><lo0><internal_dynamic>1</internal_dynamic><descr>Loopback</descr><enable>1</enable><if>lo0</if><virtual>1</virtual></lo0></interfaces>";

    fn netflow_app(netflow: &str, socket: Option<std::path::PathBuf>) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-lobby-netflow-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            format!("<opnsense><system><hostname>fw</hostname></system>{GUEST_INTERFACES}<OPNsense>{netflow}</OPNsense></opnsense>"),
        )
        .unwrap();
        let model = opn_model::Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap();
        let socket = socket.unwrap_or_else(|| dir.join("missing.sock"));
        (App::with_socket(config.clone(), model, socket), dir)
    }

    /// The guest's stored section (`/conf/config.xml`, 26.7).
    const GUEST_NETFLOW: &str = r#"<Netflow version="1.0.1"><capture><interfaces/><egress_only/><version>v9</version><targets/></capture><collect><enable>0</enable></collect><activeTimeout>1800</activeTimeout><inactiveTimeout>15</inactiveTimeout></Netflow>"#;

    async fn text(app: &App, method: &str, uri: &str) -> String {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let response = app
            .clone()
            .router()
            .oneshot(axum::http::Request::builder().method(method).uri(uri).body(axum::body::Body::empty()).unwrap())
            .await
            .unwrap();
        String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
    }

    #[tokio::test]
    async fn getconfig_matches_the_php_body_and_both_spellings_route() {
        let (app, dir) = netflow_app(GUEST_NETFLOW, None);
        // Captured from the stock 26.7 GUI on the guest.
        let php = r#"{"netflow":{"capture":{"interfaces":{"lan":{"value":"LAN","selected":0}},"egress_only":{"lan":{"value":"LAN","selected":0}},"version":{"v5":{"value":"v5","selected":0},"v9":{"value":"v9","selected":1}},"targets":{"":{"value":"","selected":1}}},"collect":{"enable":"0"},"activeTimeout":"1800","inactiveTimeout":"15"}}"#;
        assert_eq!(text(&app, "GET", "/api/diagnostics/netflow/getconfig").await, php);
        assert_eq!(text(&app, "GET", "/api/diagnostics/netflow/get_config").await, php);
        assert_eq!(text(&app, "POST", "/api/diagnostics/netflow/getconfig").await, "[]");
        assert_eq!(send(&app, "GET", "/api/diagnostics/netflow/is_enabled", "").await, json!({"netflow": 0, "local": 0}));
        assert_eq!(send(&app, "GET", "/api/diagnostics/netflow/isEnabled", "").await, json!({"netflow": 0, "local": 0}));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn setconfig_validates_adds_the_local_target_and_round_trips() {
        let (app, dir) = netflow_app(GUEST_NETFLOW, None);
        assert_eq!(send(&app, "GET", "/api/diagnostics/netflow/setconfig", "").await, json!({"result": "failed"}));
        assert_eq!(send(&app, "POST", "/api/diagnostics/netflow/setconfig", "{}").await, json!({"result": "failed"}));
        let bad = send(
            &app,
            "POST",
            "/api/diagnostics/netflow/setconfig",
            r#"{"netflow":{"activeTimeout":"0","capture":{"interfaces":"wan","version":"v7","targets":"not-a-target"}}}"#,
        )
        .await;
        assert_eq!(bad["result"], "failed", "{bad}");
        let validations = bad["validations"].as_object().unwrap();
        for key in ["netflow.activeTimeout", "netflow.capture.interfaces", "netflow.capture.version", "netflow.capture.targets"] {
            assert!(validations.contains_key(key), "{key}: {bad}");
        }
        assert_eq!(
            validations["netflow.activeTimeout"],
            json!("Active timeout needs to be an integer value between 1 and 86400.")
        );
        let before = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(before.contains("<activeTimeout>1800</activeTimeout>"));

        let saved = send(
            &app,
            "POST",
            "/api/diagnostics/netflow/setconfig",
            r#"{"netflow":{"capture":{"interfaces":"lan","egress_only":"","version":"v5","targets":"192.0.2.10:2055"},"collect":{"enable":"1"},"activeTimeout":"600","inactiveTimeout":"15"}}"#,
        )
        .await;
        assert_eq!(saved, json!({"result": "saved"}));
        let after = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(after.contains("<targets>192.0.2.10:2055,127.0.0.1:2056</targets>"), "{after}");
        assert!(after.contains("<interfaces>lan</interfaces>") && after.contains("<version>v5</version>"), "{after}");
        assert_eq!(send(&app, "GET", "/api/diagnostics/netflow/is_enabled", "").await, json!({"netflow": 1, "local": 1}));
        let got = text(&app, "GET", "/api/diagnostics/netflow/getconfig").await;
        assert!(got.contains(r#""interfaces":{"lan":{"value":"LAN","selected":1}}"#), "{got}");
        assert!(got.contains(r#""targets":{"192.0.2.10:2055":{"value":"192.0.2.10:2055","selected":1},"127.0.0.1:2056":{"value":"127.0.0.1:2056","selected":1}}"#), "{got}");
        // A second save with local capture keeps one local target.
        let again = send(&app, "POST", "/api/diagnostics/netflow/setconfig", r#"{"netflow":{"collect":{"enable":"1"}}}"#).await;
        assert_eq!(again, json!({"result": "saved"}));
        let after = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert_eq!(after.matches("127.0.0.1:2056").count(), 1, "{after}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn reconfigure_with_capture_off_stops_collector_and_aggregator() {
        let (socket, seen, thread) = fake_configd(|_| "OK", 5);
        let (app, dir) = netflow_app(GUEST_NETFLOW, Some(socket));
        assert_eq!(send(&app, "GET", "/api/diagnostics/netflow/reconfigure", "").await, json!({"status": "error"}));
        assert_eq!(send(&app, "POST", "/api/diagnostics/netflow/reconfigure", "{}").await, json!({"status": "ok"}));
        thread.join().unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            ["template reload OPNsense/Netflow", "netflow stop", "netflow start", "netflow collect stop", "netflow aggregate stop"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn reconfigure_with_capture_on_starts_a_stopped_collector() {
        // `flowd is not running.` is the guest's `netflow collect status` reply.
        let (socket, seen, thread) = fake_configd(|event| if event == "netflow collect status" { "flowd is not running.\n" } else { "OK" }, 6);
        let section = GUEST_NETFLOW.replace("<enable>0</enable>", "<enable>1</enable>");
        let (app, dir) = netflow_app(&section, Some(socket));
        assert_eq!(send(&app, "POST", "/api/diagnostics/netflow/reconfigure", "{}").await, json!({"status": "ok"}));
        thread.join().unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "template reload OPNsense/Netflow",
                "netflow stop",
                "netflow start",
                "netflow collect status",
                "netflow collect start",
                "netflow aggregate restart"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn status_cache_stats_and_reset_follow_configd() {
        // Guest replies: `netflow status` and `netflow cache stats json` with capture off.
        let (socket, seen, thread) = fake_configd(
            |event| match event {
                "netflow status" => "netflow is not active\n",
                "netflow cache stats json" => "{}\n",
                _ => "OK\n",
            },
            3,
        );
        let (app, dir) = netflow_app(GUEST_NETFLOW, Some(socket));
        assert_eq!(send(&app, "GET", "/api/diagnostics/netflow/status", "").await, json!({"status": "inactive"}));
        assert_eq!(text(&app, "GET", "/api/diagnostics/netflow/cache_stats").await, "[]");
        assert_eq!(send(&app, "GET", "/api/diagnostics/netflow/reset", "").await, json!({"status": "failed"}));
        assert_eq!(send(&app, "POST", "/api/diagnostics/netflow/reset", "{}").await, json!({"status": "OK\n"}));
        thread.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), ["netflow status", "netflow cache stats json", "netflow flush"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn insight_routes_take_six_arguments_and_build_the_php_events() {
        // Guest replies with capture off (`netflow aggregate ...`).
        let (socket, seen, thread) = fake_configd(
            |event| {
                if event.starts_with("netflow aggregate fetch") {
                    "{\"1794600000\":{},\"1794600030\":{}}\n"
                } else if event.starts_with("netflow aggregate top") {
                    "[]\n"
                } else if event.starts_with("netflow aggregate metadata") {
                    "{\"last_sync\":0.0,\"aggregators\":{\"FlowInterfaceTotals\":{\"resolutions\":[30,300,3600,86400]},\"FlowDstPortTotals\":{\"resolutions\":[300,3600,86400]}}}\n"
                } else {
                    "\n\n"
                }
            },
            5,
        );
        let (app, dir) = netflow_app(GUEST_NETFLOW, Some(socket));
        assert_eq!(
            text(&app, "GET", "/api/diagnostics/networkinsight/timeserie/FlowInterfaceTotals/bps/1794600000/1794607200/30/if,direction").await,
            "[]"
        );
        assert_eq!(
            text(&app, "GET", "/api/diagnostics/networkinsight/top/FlowDstPortTotals/1794600000/1794607200/dst_port,protocol/octets/25/?filter_field=if&filter_value=vtnet0").await,
            "[]"
        );
        assert_eq!(
            text(&app, "GET", "/api/diagnostics/networkinsight/top/FlowSourceAddrDetails/1794600000/1794607200/service_port,protocol,if,src_addr,dst_addr/octets/100/?filter_field=if%2Cservice_port&filter_value=vtnet0%2C443").await,
            "[]"
        );
        assert_eq!(
            text(&app, "GET", "/api/diagnostics/networkinsight/get_metadata").await,
            r#"{"last_sync":0,"aggregators":{"FlowInterfaceTotals":{"resolutions":[30,300,3600,86400]},"FlowDstPortTotals":{"resolutions":[300,3600,86400]}}}"#
        );
        assert_eq!(text(&app, "POST", "/api/diagnostics/networkinsight/get_metadata").await, "[]");
        use tower::ServiceExt;
        let response = app
            .clone()
            .router()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/diagnostics/networkinsight/export/FlowInterfaceTotals/1794600000/1794686399/30")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.headers()["content-type"], "application/octet-stream");
        assert_eq!(response.headers()["content-disposition"], "attachment; filename=FlowInterfaceTotals.csv");
        assert_eq!(text(&app, "GET", "/api/diagnostics/networkinsight/export/FlowInterfaceTotals").await, "");
        thread.join().unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "netflow aggregate fetch FlowInterfaceTotals 1794600000 1794607200 30 if,direction",
                "netflow aggregate top FlowDstPortTotals 1794600000 1794607200 dst_port,protocol octets 'if=vtnet0' 25",
                "netflow aggregate top FlowSourceAddrDetails 1794600000 1794607200 service_port,protocol,if,src_addr,dst_addr octets 'if=vtnet0,service_port=443' 100",
                "netflow aggregate metadata json",
                "netflow aggregate export FlowInterfaceTotals 1794600000 1794686399 30",
            ]
        );
        assert_eq!(text(&app, "GET", "/api/diagnostics/networkinsight/get_interfaces").await, r#"{"vtnet0":"lan","lo0":"Loopback"}"#);
        assert_eq!(text(&app, "GET", "/api/diagnostics/dns/reverse_lookup?address%5B%5D=bogus&address%5B%5D=not-an-ip").await, r#"{"bogus":"bogus","not-an-ip":"not-an-ip"}"#);
        assert_eq!(text(&app, "GET", "/api/diagnostics/dns/reverse_lookup").await, "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn status_counts_collectors_and_cache_stats_keep_order() {
        // `netflow_status` in /usr/local/etc/rc.d/netflow on 26.7.
        assert_eq!(status("netflow is active (flows : 2)\n"), json!({"status": "active", "collectors": "2"}));
        assert_eq!(status(""), json!({"status": "inactive"}));
        let stats = cache_stats(r#"{"netflow_vtnet0":{"if":"vtnet0","SrcIPaddresses":3,"DstIPaddresses":4,"Pkts":120}}"#);
        assert_eq!(stats.to_text(), r#"{"netflow_vtnet0":{"if":"vtnet0","SrcIPaddresses":3,"DstIPaddresses":4,"Pkts":120}}"#);
        assert_eq!(cache_stats("").to_text(), "[]");
    }

    #[test]
    fn interface_options_skip_dynamic_and_disabled_and_sort_naturally() {
        let document = opn_model::Document::parse(
            "<opnsense><interfaces><opt10><enable>1</enable><descr>dmz10</descr></opt10><opt2><enable>1</enable><descr>DMZ2</descr></opt2><wan><enable>0</enable></wan><lan><enable>1</enable></lan><opt3/><lo0><internal_dynamic>1</internal_dynamic><enable>1</enable></lo0></interfaces></opnsense>",
        )
        .unwrap();
        let options = interface_options(&document.root);
        assert_eq!(
            options,
            [("opt2".into(), "DMZ2".into()), ("opt10".into(), "dmz10".into()), ("lan".into(), "LAN".into())]
        );
    }
}
