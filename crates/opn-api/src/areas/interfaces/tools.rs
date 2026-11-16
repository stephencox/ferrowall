//! Diagnostics tools under Interfaces: `PingController`, `TracerouteController`,
//! `DnsDiagnosticsController`, `PortprobeController`, `PacketCaptureController`
//! (26.7). Each is a `:memory:` model: `get` returns its defaults, `set`
//! validates the posted settings and then runs (or queues) the configd job.

use axum::http::header;
use axum::response::{IntoResponse, Response};
use opn_model::{Document, NodeValue};
use serde_json::{json, Map, Value};

use super::super::Request;
use super::mvc::{self, Mvc, Options};
use super::php::{self, J};
use super::options;
use crate::App;

struct Tool {
    model: &'static str,
    name: &'static str,
}

fn tool(controller: &str) -> Option<Tool> {
    let (model, name) = match controller {
        "ping" => ("OPNsense/Diagnostics/Ping.xml", "ping"),
        "traceroute" => ("OPNsense/Diagnostics/Traceroute.xml", "traceroute"),
        "dns_diagnostics" => ("OPNsense/Diagnostics/DnsDiagnostics.xml", "dns"),
        "portprobe" => ("OPNsense/Diagnostics/Portprobe.xml", "portprobe"),
        "packet_capture" => ("OPNsense/Diagnostics/PacketCapture.xml", "packetcapture"),
        _ => return None,
    };
    Some(Tool { model, name })
}

/// Where Ping and PacketCapture keep their job files.
fn job_dir(name: &str) -> std::path::PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("opn-interfaces-{name}"));
    }
    std::path::PathBuf::from(format!("/tmp/{name}"))
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "diagnostics" {
        return None;
    }
    let tool = tool(request.controller)?;
    let jobs = match request.controller {
        "ping" => Some("interface ping"),
        "packet_capture" => Some("interface capture"),
        _ => None,
    };
    let response = match (request.action, jobs) {
        ("get", _) => get(app, request, &tool).await,
        ("set", _) => set(app, request, &tool).await,
        ("start" | "stop" | "remove", Some(prefix)) => {
            if request.is_get {
                php::ok(json!({"status": "failed"}))
            } else {
                job_call(app, &format!("{prefix} {}", request.action), &[request.arg(0).unwrap_or("")]).await
            }
        }
        ("search_jobs", Some(prefix)) => {
            let data = php::configd_json(app, &format!("{prefix} list")).await;
            let jobs = data.and_then(|data| data.get("jobs").cloned()).filter(|jobs| !php::php_empty(Some(jobs)));
            let records: Vec<Map<String, Value>> = match jobs {
                Some(Value::Array(items)) => items.into_iter().filter_map(|item| item.as_object().cloned()).collect(),
                Some(Value::Object(map)) => map.into_iter().filter_map(|(_, item)| item.as_object().cloned()).collect(),
                _ => Vec::new(),
            };
            php::ok(php::search_recordset(records, request, None, &|_| true))
        }
        ("view", Some("interface capture")) => capture_view(app, request).await,
        ("mac_info", Some("interface capture")) => job_call(app, "interface capture macinfo", &[request.arg(0).unwrap_or("")]).await,
        ("download", Some("interface capture")) => capture_download(app, request).await,
        _ => return None,
    };
    Some(response)
}

async fn loaded(app: &App, tool: &Tool) -> Result<(Mvc, Options), Box<Response>> {
    let mvc = mvc::load(tool.model).map_err(|message| Box::new(php::ok(json!({"result": "failed", "errorMessage": message}))))?;
    let document = crate::load_config(app).unwrap_or_else(|_| Document::parse("<opnsense/>").expect("empty"));
    let options = options::for_model(app, &mvc, &document).await;
    Ok((mvc, options))
}

async fn get(app: &App, request: &Request<'_>, tool: &Tool) -> Response {
    if !request.is_get {
        return php::ok(json!([]));
    }
    let (mvc, options) = match loaded(app, tool).await {
        Ok(found) => found,
        Err(response) => return *response,
    };
    let bound = mvc.model.bind(&Document::parse("<opnsense/>").expect("empty"));
    php::ok_j(J::Obj(vec![(tool.name.to_string(), mvc.nodes(&mvc.model.items, &bound.nodes, &options))]))
}

/// `ApiMutableModelControllerBase::setAction` on the `:memory:` model, then the tool's own step.
async fn set(app: &App, request: &Request<'_>, tool: &Tool) -> Response {
    if request.is_get {
        return php::ok(json!({"result": "failed"}));
    }
    let (mvc, options) = match loaded(app, tool).await {
        Ok(found) => found,
        Err(response) => return *response,
    };
    let document = Document::parse("<opnsense/>").expect("empty");
    let mut bound = mvc.model.bind(&document);
    if let Some(Value::Object(posted)) = request.body.and_then(|body| body.get(tool.name)) {
        if let Err(message) = set_tree(&mvc, &mut bound.nodes, posted) {
            return php::user_exception(&message, "");
        }
    }
    let validations = mvc::group(mvc.model_validations(&document, &bound, tool.name, &options));
    if !validations.is_empty() {
        return php::ok(json!({"result": "failed", "validations": validations}));
    }
    let settings: Vec<(String, String)> = match bound.nodes.iter().find(|(name, _)| name == "settings") {
        Some((_, NodeValue::Container(children))) => children
            .iter()
            .filter_map(|(name, value)| match value {
                NodeValue::Leaf(text) => Some((name.clone(), text.clone())),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let get = |name: &str| settings.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone()).unwrap_or_default();
    match request.controller {
        "ping" | "packet_capture" => {
            let uuid = new_uuid(&mvc);
            let dir = job_dir(if request.controller == "ping" { "ping" } else { "captures" });
            let _ = std::fs::create_dir(&dir);
            let nodes = J::Obj(settings.iter().map(|(key, value)| (key.clone(), J::Str(value.clone()))).collect());
            let _ = std::fs::write(dir.join(format!("{uuid}.json")), serde_json::to_string(&nodes).unwrap_or_default());
            php::ok(json!({"result": "ok", "uuid": uuid}))
        }
        "traceroute" => {
            let event = php::configdp("interface traceroute", &[&get("hostname"), &get("ipproto"), &get("source_address"), &get("protocol")]);
            let response = php::configd_ordered(app, &event).await.unwrap_or(J::Null);
            php::ok_j(J::obj(vec![("result", J::str("ok")), ("response", response)]))
        }
        "dns_diagnostics" => {
            let event = php::configdp("dns query", &[&get("server"), &get("hostname")]);
            let response = php::configd_ordered(app, &event).await.unwrap_or(J::Null);
            php::ok_j(J::obj(vec![("result", J::str("ok")), ("response", response)]))
        }
        _ => {
            let event = php::configdp(
                "interface portprobe",
                &[&get("hostname"), &get("port"), &get("ipproto"), &get("source_address"), &get("source_port"), &get("showtext")],
            );
            let response = php::configd_ordered(app, &event).await.unwrap_or(J::str(""));
            php::ok_j(J::obj(vec![("result", J::str("ok")), ("response", response)]))
        }
    }
}

fn set_tree(mvc: &Mvc, nodes: &mut [(String, NodeValue)], posted: &Map<String, Value>) -> Result<(), String> {
    for (key, value) in posted {
        let Some(schema) = mvc.model.items.iter().find(|node| &node.name == key) else {
            continue;
        };
        let (opn_model::NodeKind::Container { children }, Value::Object(inner)) = (&schema.kind, value) else {
            continue;
        };
        if let Some((_, NodeValue::Container(slot))) = nodes.iter_mut().find(|(name, _)| name == key) {
            mvc::set_nodes(children, slot, inner)?;
        }
    }
    Ok(())
}

/// `BaseField::generateUUID`.
fn new_uuid(mvc: &Mvc) -> String {
    mvc.model.new_item("settings").map(|(uuid, _)| uuid).unwrap_or_else(|_| fallback_uuid())
}

fn fallback_uuid() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut words = [0u64; 2];
    for (index, word) in words.iter_mut().enumerate() {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_usize(index);
        hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_nanos()).unwrap_or(0));
        *word = hasher.finish();
    }
    let hex = format!("{:016x}{:016x}", words[0], words[1]);
    format!("{}-{}-4{}-a{}-{}", &hex[0..8], &hex[8..12], &hex[13..16], &hex[17..20], &hex[20..32])
}

/// start/stop/remove/macinfo: the decoded reply, or `{"status": "failed"}`.
async fn job_call(app: &App, event: &str, params: &[&str]) -> Response {
    let payload = php::configd_ordered(app, &php::configdp(event, params)).await;
    match payload.filter(|value| !value.is_empty_php()) {
        Some(value) => php::ok_j(value),
        None => php::ok(json!({"status": "failed"})),
    }
}

async fn capture_view(app: &App, request: &Request<'_>) -> Response {
    let jobid = request.arg(0).unwrap_or("");
    let detail = request.arg(1).unwrap_or("normal");
    let payload = php::configd_ordered(app, &php::configdp("interface capture view", &[jobid, detail])).await;
    let Some(mut result) = payload.filter(|value| !value.is_empty_php()) else {
        return php::ok(json!({"status": "failed"}));
    };
    if let Some(J::Obj(interfaces)) = result.get("interfaces").cloned() {
        let names: Vec<(String, String)> = match crate::load_config(app) {
            Ok(document) => {
                let mut out: Vec<(String, String)> = Vec::new();
                for (key, element) in php::interfaces(&document) {
                    let device = php::text(&element, "if");
                    let name = php::describe(&key, &element);
                    match out.iter_mut().find(|(dev, _)| dev == &device) {
                        Some(slot) => slot.1 = name,
                        None => out.push((device, name)),
                    }
                }
                out
            }
            Err(_) => Vec::new(),
        };
        let mut updated = Vec::new();
        for (device, mut data) in interfaces {
            data.set("name", J::Str(php::lookup(&names, &device).unwrap_or("").to_string()));
            updated.push((device, data));
        }
        result.set("interfaces", J::Obj(updated));
    }
    php::ok_j(result)
}

async fn capture_download(app: &App, request: &Request<'_>) -> Response {
    let jobid = request.arg(0).unwrap_or("");
    let payload = php::configd_json(app, &php::configdp("interface capture archive", &[jobid])).await;
    let filename = payload.and_then(|payload| payload.get("filename").map(php::scalar)).filter(|name| !name.is_empty());
    let Some(filename) = filename else {
        return axum::http::StatusCode::OK.into_response();
    };
    match std::fs::read(&filename) {
        Ok(bytes) => {
            let base = std::path::Path::new(&filename).file_name().and_then(|name| name.to_str()).unwrap_or("capture").to_string();
            (
                [
                    (header::CONTENT_TYPE, "application/octet-stream".to_string()),
                    (header::CONTENT_DISPOSITION, format!("attachment; filename={base}")),
                    (header::PRAGMA, "no-cache".to_string()),
                    (header::EXPIRES, "0".to_string()),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => axum::http::StatusCode::OK.into_response(),
    }
}
