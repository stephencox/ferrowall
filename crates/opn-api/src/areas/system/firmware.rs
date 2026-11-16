//! `Core\Api\FirmwareController` (System: Firmware) and the crash reporter
//! status. Reads (`get`, `get_options`, `running`, `upgradestatus`, `info`,
//! `status`, `changelog`, `details`, `license`, `log`) are live configd
//! calls; the actions send the same configd events PHP sends.

use std::collections::BTreeMap;

use axum::response::Response;
use opn_model::{Document, NodeValue};
use serde_json::{json, Map, Value};

use super::{bound_leaf, configd_detached, configd_text, configdp, decode, model_get, model_set, object, php_empty, reply};
use crate::areas::Request;
use crate::App;

const MODEL: &str = "OPNsense/Core/Firmware.xml";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "core" || request.controller != "firmware" {
        return None;
    }
    let post = !request.is_get;
    let arg = request.arg(0).unwrap_or("");
    let value = match request.action {
        "get" => model_get(app, MODEL, "firmware"),
        "get_options" => repository_options().into_value(),
        "set" => set(app, request).await,
        "running" => json!({"status": configd_text(app, "firmware running").await.trim()}),
        "upgradestatus" => upgrade_status(&configd_text(app, "firmware status").await),
        "info" => info(app).await,
        "status" => {
            if post {
                configd_text(app, "firmware probe").await;
            }
            status(decode(&configd_text(app, "firmware product").await))
        }
        "changelog" => {
            if !post {
                return Some(reply(json!({"status": "failure"})));
            }
            let version = sanitize(arg, |c| c.is_ascii_alphanumeric() || c == '.');
            let html = configd_text(app, &configdp("firmware changelog html", &[&version])).await.trim().to_string();
            let date = configd_text(app, &configdp("firmware changelog date", &[&version])).await.trim().to_string();
            if html.is_empty() {
                json!({"status": "failure"})
            } else {
                json!({"status": "ok", "version": version, "html": html, "date": date})
            }
        }
        "log" => {
            if !post {
                return Some(reply(json!({"status": "failure"})));
            }
            let mode = if arg.is_empty() || arg == "0" { "show" } else { "clear" };
            let text = configd_text(app, &format!("firmware log {mode}")).await.trim().to_string();
            let mut out = json!({"status": "ok"});
            if !text.is_empty() {
                out["log"] = json!(text);
            }
            out
        }
        "license" | "details" if request.args.is_empty() => return None,
        action @ ("license" | "details") => {
            let mut out = Map::new();
            if post {
                let package = pkgname(arg);
                let text = configd_text(app, &format!("firmware {action} {package}")).await.trim().to_string();
                if !text.is_empty() {
                    out.insert(action.to_string(), json!(text));
                }
            }
            if out.is_empty() { php_empty() } else { Value::Object(out) }
        }
        "check" | "reboot" | "poweroff" | "cleanup" | "connection" | "health" | "audit" => {
            if !post {
                return Some(reply(json!({"status": "failure"})));
            }
            let uuid = configd_detached(app, &format!("firmware {}", request.action)).await;
            json!({"status": "ok", "msg_uuid": uuid})
        }
        "update" | "upgrade" => {
            if !post {
                return Some(reply(json!({"status": "failure"})));
            }
            configd_text(app, "firmware flush").await;
            let uuid = configd_detached(app, &format!("firmware {}", request.action)).await;
            json!({"msg_uuid": uuid, "status": "ok"})
        }
        action @ ("reinstall" | "install" | "remove") => {
            if !post {
                return Some(reply(json!({"status": "failure"})));
            }
            let package = pkgname(arg);
            let uuid = configd_detached(app, &configdp(&format!("firmware {action}"), &[&package])).await;
            json!({"status": "ok", "msg_uuid": uuid})
        }
        action @ ("lock" | "unlock") => {
            let package = if post { pkgname(arg) } else { String::new() };
            if package.is_empty() {
                json!({"status": "failure"})
            } else {
                let uuid = configd_detached(app, &configdp(&format!("firmware {action}"), &[&package])).await;
                json!({"msg_uuid": uuid, "status": "ok"})
            }
        }
        "sync_plugins" | "syncPlugins" | "resync_plugins" | "resyncPlugins" => {
            if !post {
                return Some(reply(json!({"status": "failure"})));
            }
            let event = if request.action.starts_with("sync") { "firmware sync" } else { "firmware resync" };
            json!({"status": configd_text(app, event).await.trim().to_lowercase()})
        }
        _ => return None,
    };
    Some(reply(value))
}

fn sanitize(value: &str, keep: impl Fn(char) -> bool) -> String {
    value.chars().filter(|c| keep(*c)).collect()
}

/// `SanitizeFilter` "pkgname": `[0-9a-zA-Z._-]`.
fn pkgname(value: &str) -> String {
    sanitize(value, |c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// `FILTER_SANITIZE_URL`: drops everything but letters, digits and URL punctuation.
fn sanitize_url(value: &str) -> String {
    sanitize(value, |c| c.is_ascii_alphanumeric() || "$-_.+!*'(),{}|\\^~[]`<>#%\";/?:@&=".contains(c))
}

/// `FirmwareController::formatBytes`.
pub(super) fn format_bytes(bytes: &str) -> String {
    if bytes.is_empty() || !bytes.chars().all(|c| c.is_ascii_digit()) {
        return bytes.to_string();
    }
    let value: f64 = bytes.parse().unwrap_or(0.0);
    let units = [(5, "PiB"), (4, "TiB"), (3, "GiB"), (2, "MiB"), (1, "KiB")];
    for (power, unit) in units {
        let scale = 1024f64.powi(power);
        if value >= scale {
            return format!("{:.1}{unit}", value / scale);
        }
    }
    format!("{}B", value as u64)
}

#[derive(Default)]
pub(super) struct RepositoryOptions {
    families: Vec<(String, String)>,
    families_sub: Vec<String>,
    flavours: Vec<(String, String)>,
    flavours_sub: Vec<String>,
    mirrors: Vec<(String, String)>,
    mirrors_sub: Vec<String>,
}

impl RepositoryOptions {
    fn into_value(self) -> Value {
        let map = |pairs: Vec<(String, String)>| -> Value {
            if pairs.is_empty() {
                return php_empty();
            }
            Value::Object(pairs.into_iter().map(|(key, value)| (key, Value::String(value))).collect())
        };
        json!({
            "families": map(self.families),
            "families_has_subscription": self.families_sub,
            "flavours": map(self.flavours),
            "flavours_has_subscription": self.flavours_sub,
            "mirrors": map(self.mirrors),
            "mirrors_has_subscription": self.mirrors_sub,
        })
    }
}

/// `Firmware::getRepositoryOptions`: every `repositories/*.xml` next to the model.
pub(super) fn repository_options() -> RepositoryOptions {
    let dir = crate::models_root().join("OPNsense/Core/repositories");
    let mut files: Vec<_> = std::fs::read_dir(dir).map(|entries| entries.flatten().map(|entry| entry.path()).collect()).unwrap_or_default();
    files.retain(|path| path.extension().and_then(|ext| ext.to_str()) == Some("xml"));
    files.sort();
    let mut options = RepositoryOptions::default();
    for path in files {
        let Ok(document) = Document::load_file(&path) else { continue };
        if document.root.name != "firmware" {
            continue;
        }
        let collect = |group: &str, item: &str, key: &str, into: &mut Vec<(String, String)>, sub: &mut Vec<String>| {
            for group in document.root.children_named(group) {
                for entry in group.children_named(item) {
                    let name = entry.child(key).map(|node| node.text()).unwrap_or_default();
                    let description = entry.child("description").map(|node| node.text()).unwrap_or_default();
                    match into.iter_mut().find(|(existing, _)| *existing == name) {
                        Some(found) => found.1 = description,
                        None => into.push((name.clone(), description)),
                    }
                    if entry.attr("has_subscription").is_some_and(|value| value.eq_ignore_ascii_case("true")) {
                        sub.push(name);
                    }
                }
            }
        };
        collect("mirrors", "mirror", "url", &mut options.mirrors, &mut options.mirrors_sub);
        collect("flavours", "flavour", "name", &mut options.flavours, &mut options.flavours_sub);
        collect("families", "family", "name", &mut options.families, &mut options.families_sub);
    }
    options
}

/// `Firmware::performValidation` on top of the field checks.
fn firmware_problems(options: &RepositoryOptions, nodes: &[(String, NodeValue)]) -> Vec<(String, String)> {
    let mirror = bound_leaf(nodes, "mirror");
    let flavour = bound_leaf(nodes, "flavour");
    let kind = bound_leaf(nodes, "type");
    let subscription = bound_leaf(nodes, "subscription");
    let mut out = Vec::new();
    if !options.families.iter().any(|(name, _)| name == kind) {
        out.push(("type".into(), "Unable to set invalid firmware release type".into()));
    }
    let mut validate = !options.mirrors.iter().any(|(url, _)| url == mirror);
    let mut required = false;
    if options.mirrors_sub.iter().any(|url| url == mirror) {
        if subscription.is_empty() {
            out.push(("subscription".into(), "A valid subscription is required for this firmware mirror".into()));
        } else {
            validate = true;
            required = true;
        }
    }
    if validate && !subscription.is_empty() {
        if !subscription_shape(subscription) && subscription != "FILL-IN-YOUR-LICENSE-HERE" && subscription != "local" {
            out.push(("subscription".into(), "A valid subscription is required for this firmware mirror".into()));
        }
        if !flavour.contains('/') && !options.families_sub.iter().any(|name| name == kind) {
            let first = options.families_sub.first().and_then(|name| options.families.iter().find(|(key, _)| key == name)).map(|(_, label)| label.clone()).unwrap_or_default();
            out.push(("type".into(), format!("Subscription requires the following type: {first}")));
        }
    } else if !required && !subscription.is_empty() {
        out.push(("subscription".into(), "Subscription cannot be set for non-subscription firmware mirror".into()));
    }
    out
}

/// `^[a-z0-9]{8}(-[a-z0-9]{4}){3}-[a-z0-9]{12}$`, case-insensitive.
fn subscription_shape(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    let sizes = [8, 4, 4, 4, 12];
    parts.len() == 5 && parts.iter().zip(sizes).all(|(part, size)| part.len() == size && part.chars().all(|c| c.is_ascii_alphanumeric()))
}

async fn set(app: &App, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!({"status": "failure"});
    }
    let posted = request.body.and_then(|body| body.get("firmware")).map(object).unwrap_or_default();
    let values: Map<String, Value> = posted
        .into_iter()
        .filter(|(key, _)| key != "plugins")
        .map(|(key, value)| {
            let text = sanitize_url(&super::value_text(&value));
            (key, Value::String(text))
        })
        .collect();
    let options = repository_options();
    if let Err(validations) = model_set(app, MODEL, "firmware", &values, &|nodes| firmware_problems(&options, nodes)) {
        let messages: Vec<Value> = validations.into_values().flat_map(|value| match value {
            Value::Array(items) => items,
            other => vec![other],
        }).collect();
        return json!({"status": "failure", "status_msg": messages});
    }
    configd_text(app, "firmware flush").await;
    configd_text(app, "firmware reload").await;
    json!({"status": "ok"})
}

/// `upgradestatusAction`.
pub(super) fn upgrade_status(text: &str) -> Value {
    let log = text.trim();
    let status = if log.is_empty() {
        "error"
    } else if log.contains("***DONE***") {
        "done"
    } else if log.contains("***REBOOT***") {
        "reboot"
    } else {
        "running"
    };
    json!({"status": status, "log": log})
}

fn text_of(value: Option<&Value>) -> String {
    value.map(super::value_text).unwrap_or_default()
}

fn loose_one(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Number(n)) if n.as_f64() == Some(1.0)) || matches!(value, Some(Value::String(s)) if s.trim() == "1") || matches!(value, Some(Value::Bool(true)))
}

/// `statusAction` on the decoded `firmware product` reply.
pub(super) fn status(product: Option<Value>) -> Value {
    let Some(product) = product.filter(|value| !value.is_null()) else {
        return json!({"status_msg": "Firmware status check was aborted internally. Please try again.", "status": "error"});
    };
    let check = product.get("product_check").cloned().unwrap_or(Value::Null);
    let Value::Object(mut response) = check else {
        return json!({"product": product, "status_msg": "Firmware status requires to check for update first to provide more information.", "status": "none"});
    };
    response.insert("product".into(), product.clone());
    let mut update_size: u64 = 0;
    let mut upgrade_size: u64 = 0;
    if let Some(list) = response.get("upgrade_packages").and_then(Value::as_array) {
        for listing in list {
            update_size += numeric(listing.get("size"));
        }
    }
    let download = text_of(response.get("download_size"));
    for size in download.split(',') {
        if let Some((number, unit)) = size_parts(size) {
            let power = match unit.to_ascii_lowercase() {
                'p' => 5,
                't' => 4,
                'g' => 3,
                'm' => 2,
                'k' => 1,
                _ => 0,
            };
            update_size += number * 1024u64.pow(power);
        }
    }
    let field = |value: &Value, key: &str| text_of(value.get(key));
    let mut sorted: BTreeMap<String, (String, Value)> = BTreeMap::new();
    let mut insert = |name: String, entry: Value| {
        sorted.insert(name.to_lowercase(), (name, entry));
    };
    for kind in ["new_packages", "reinstall_packages", "upgrade_packages", "downgrade_packages", "remove_packages"] {
        let Some(list) = response.get(kind).and_then(Value::as_array) else { continue };
        for value in list {
            let name = field(value, "name");
            let entry = match kind {
                "downgrade_packages" => json!({"reason": "downgrade", "old": value.get("current_version"), "new": value.get("new_version"), "name": name, "repository": value.get("repository")}),
                "new_packages" => json!({"new": value.get("version"), "reason": "new", "name": name, "repository": value.get("repository"), "old": "N/A"}),
                "reinstall_packages" => json!({"reason": "reinstall", "new": value.get("version"), "old": value.get("version"), "repository": value.get("repository"), "name": name}),
                "remove_packages" => json!({"reason": "obsolete", "new": "N/A", "old": value.get("version"), "name": name, "repository": value.get("repository")}),
                _ => {
                    let old = field(value, "current_version");
                    json!({"reason": "upgrade", "old": if old.is_empty() { json!("N/A") } else { json!(old) }, "new": value.get("new_version"), "repository": value.get("repository"), "name": name})
                }
            };
            insert(name, entry);
        }
    }
    let natural = |map: BTreeMap<String, (String, Value)>| -> Vec<(String, Value)> {
        let mut list: Vec<(String, Value)> = map.into_values().collect();
        list.sort_by(|a, b| crate::natural_cmp(&a.0, &b.0));
        list
    };
    let to_value = |list: &[(String, Value)]| -> Value {
        if list.is_empty() { php_empty() } else { Value::Object(list.iter().cloned().collect()) }
    };
    let packages = natural(sorted);
    response.insert("all_packages".into(), to_value(&packages));
    let mut active_count = packages.len();
    let mut active_size = update_size;
    let mut active_status = "update";
    let mut sets: BTreeMap<String, (String, Value)> = BTreeMap::new();
    if let Some(list) = response.get("upgrade_sets").and_then(Value::as_array) {
        for value in list {
            upgrade_size += numeric(value.get("size"));
            let name = field(value, "name");
            let old = field(value, "current_version");
            sets.insert(name.to_lowercase(), (name.clone(), json!({"reason": "upgrade", "old": if old.is_empty() { json!("N/A") } else { json!(old) }, "new": value.get("new_version"), "repository": value.get("repository"), "name": name})));
        }
    }
    let sets = natural(sets);
    response.insert("all_sets".into(), to_value(&sets));
    if active_count == 0 {
        active_count = sets.len();
        active_size = upgrade_size;
        active_status = "upgrade";
    }
    let subscription = text_of(product.get("product_mirror")).contains("${SUBSCRIPTION}");
    let connection = response.get("connection").map(super::value_text);
    let repository = response.get("repository").map(super::value_text);
    let message: (String, &str) = match (connection.as_deref(), repository.as_deref()) {
        (Some("unresolved"), _) => ("No address record found for the selected mirror.".into(), "error"),
        (Some("unauthenticated"), _) => ("Could not authenticate the selected mirror.".into(), "error"),
        (Some("misconfigured"), _) => ("The current package configuration is invalid.".into(), "error"),
        (Some(other), _) if other != "ok" => ("An error occurred while connecting to the selected mirror.".into(), "error"),
        (_, Some("untrusted")) => ("Could not verify the repository fingerprint.".into(), "error"),
        (_, Some("forbidden")) => (
            if subscription {
                "The provided subscription is either invalid or expired. Please make sure the input is correct. Otherwise contact sales or visit the online shop to obtain a valid one.".into()
            } else {
                "The repository did not grant access.".into()
            },
            "error",
        ),
        (_, Some("revoked")) => ("The repository fingerprint has been revoked.".into(), "error"),
        (_, Some("unsigned")) => ("The repository has no fingerprint.".into(), "error"),
        (_, Some("incomplete")) => (format!("The release type \"{}\" is not available on this repository.", text_of(response.get("product_target"))), "error"),
        (_, Some(other)) if other != "ok" => (
            if subscription {
                format!(
                    "The matching {} {} series does not yet exist. Images are available to switch this installation to the latest business edition.",
                    text_of(product.get("product_name")),
                    text_of(response.get("product_abi"))
                )
            } else {
                "Could not find the repository on the selected mirror.".into()
            },
            "error",
        ),
        _ if active_count > 0 => {
            let mut text = if active_count == 1 {
                format!("There is {active_count} update available, total download size is {}.", format_bytes(&active_size.to_string()))
            } else {
                format!("There are {active_count} updates available, total download size is {}.", format_bytes(&active_size.to_string()))
            };
            let reboot = (active_status == "update" && loose_one(response.get("needs_reboot")))
                || (active_status == "upgrade" && loose_one(response.get("upgrade_needs_reboot")));
            if reboot {
                text = format!("{text} This update requires a reboot.");
            }
            response.insert("status_reboot".into(), json!(if reboot { "1" } else { "0" }));
            (text, active_status)
        }
        _ => ("There are no updates available on the selected mirror.".into(), "none"),
    };
    response.insert("status_msg".into(), json!(message.0));
    response.insert("status".into(), json!(message.1));
    Value::Object(response)
}

fn numeric(value: Option<&Value>) -> u64 {
    match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0) as u64,
        Some(Value::String(text)) => text.trim().parse::<f64>().map(|f| f as u64).unwrap_or(0),
        _ => 0,
    }
}

/// `/\s*(\d+)\s*([a-z])/i` on one comma-separated part of `download_size`.
fn size_parts(text: &str) -> Option<(u64, char)> {
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index].is_ascii_digit() {
            let start = index;
            while index < chars.len() && chars[index].is_ascii_digit() {
                index += 1;
            }
            let number: u64 = chars[start..index].iter().collect::<String>().parse().ok()?;
            let mut next = index;
            while next < chars.len() && chars[next].is_whitespace() {
                next += 1;
            }
            if next < chars.len() && chars[next].is_ascii_alphabetic() {
                return Some((number, chars[next]));
            }
        }
        index += 1;
    }
    None
}

/// `opnsense-version -nv` through `Shell::shell_safe`.
fn product_version() -> (String, String) {
    let output = std::process::Command::new("opnsense-version").arg("-nv").output().ok().map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string()).unwrap_or_default();
    let mut parts = output.split(' ');
    let id = parts.next().filter(|value| !value.is_empty()).unwrap_or("unknown").to_string();
    let version = parts.next().filter(|value| !value.is_empty()).unwrap_or("unknown").to_string();
    (id, version)
}

async fn info(app: &App) -> Value {
    let configured: Vec<String> = crate::load_config(app)
        .ok()
        .and_then(|document| document.root.child("system").and_then(|system| system.child("firmware")).and_then(|firmware| firmware.child("plugins")).map(|node| node.text()))
        .filter(|text| !text.is_empty())
        .map(|text| text.split(',').map(str::to_string).collect())
        .unwrap_or_default();
    let (product_id, product_version) = product_version();
    let tiers = configd_text(app, "firmware tiers").await;
    let remote = configd_text(app, "firmware remote").await;
    let local = configd_text(app, "firmware local").await;
    let changelogs = configd_text(app, "firmware changelog list").await;
    let product = configd_text(app, "firmware product").await;
    build_info(InfoSources { configured, product_id, product_version, tiers, remote, local, changelogs, product })
}

pub(super) struct InfoSources {
    pub configured: Vec<String>,
    pub product_id: String,
    pub product_version: String,
    pub tiers: String,
    pub remote: String,
    pub local: String,
    pub changelogs: String,
    pub product: String,
}

const KEYS: [&str; 9] = ["name", "version", "comment", "flatsize", "locked", "automatic", "license", "repository", "origin"];

/// `infoAction` from the configd replies it reads.
pub(super) fn build_info(sources: InfoSources) -> Value {
    let devel_id = {
        let parts: Vec<&str> = sources.product_id.split('-').collect();
        parts.len() == 2 && parts[1] == "devel"
    };
    let mut tiers: BTreeMap<String, String> = BTreeMap::new();
    for line in sources.tiers.trim().split('\n') {
        let parts: Vec<&str> = line.split("|||").collect();
        if parts.len() == 3 {
            tiers.insert(parts[0].to_string(), parts[2].to_string());
        }
    }
    let mut packages: Vec<(String, Map<String, Value>)> = Vec::new();
    let mut plugins: Vec<(String, Map<String, Value>)> = Vec::new();
    for (kind, text) in [("remote", &sources.remote), ("local", &sources.local)] {
        for line in text.trim().split('\n') {
            let parts: Vec<&str> = line.split("|||").collect();
            if parts.len() != KEYS.len() {
                continue;
            }
            let mut item = Map::new();
            for (key, raw) in KEYS.iter().zip(parts) {
                // PHP `empty()`: "" and "0" become "N/A".
                let value = if raw.is_empty() || raw == "0" {
                    "N/A".to_string()
                } else if *key == "flatsize" {
                    format_bytes(raw)
                } else {
                    raw.to_string()
                };
                item.insert((*key).to_string(), json!(value));
            }
            let name = text_of(item.get("name"));
            let provided = kind == "remote" || packages.iter().any(|(existing, _)| *existing == name);
            item.insert("provided".into(), json!(if provided { "1" } else { "0" }));
            item.insert("installed".into(), json!(if kind == "local" { "1" } else { "0" }));
            item.insert("path".into(), json!(format!("{}/{}", text_of(item.get("repository")), text_of(item.get("origin")))));
            let configured = sources.configured.contains(&name) || text_of(item.get("automatic")) == "1";
            item.insert("configured".into(), json!(if configured { "1" } else { "0" }));
            match packages.iter_mut().find(|(existing, _)| *existing == name) {
                Some(found) => found.1 = item.clone(),
                None => packages.push((name.clone(), item.clone())),
            }
            let pieces: Vec<&str> = name.split('-').collect();
            if pieces[0] == "os" && (kind == "local" || devel_id || pieces.last() != Some(&"devel")) {
                match plugins.iter_mut().find(|(existing, _)| *existing == name) {
                    Some(found) => found.1 = item,
                    None => plugins.push((name, item)),
                }
            }
        }
    }
    packages.sort_by(|a, b| crate::natural_cmp(&a.0, &b.0));
    for missing in &sources.configured {
        if plugins.iter().any(|(name, _)| name == missing) {
            continue;
        }
        let mut item = Map::new();
        for key in KEYS {
            item.insert(key.to_string(), json!("N/A"));
        }
        item.insert("path".into(), json!("N/A"));
        item.insert("configured".into(), json!("1"));
        item.insert("installed".into(), json!("0"));
        item.insert("provided".into(), json!("0"));
        item.insert("name".into(), json!(missing));
        plugins.push((missing.clone(), item));
    }
    let rank = |item: &Map<String, Value>| {
        let configured = text_of(item.get("configured")) == "1";
        let installed = text_of(item.get("installed")) == "1";
        format!("{}{}{}", if configured && !installed { "0" } else { "1" }, if installed { "0" } else { "1" }, text_of(item.get("name")))
    };
    plugins.sort_by(|a, b| crate::natural_cmp(&rank(&a.1), &rank(&b.1)));
    let plugin_rows: Vec<Value> = plugins
        .into_iter()
        .map(|(name, mut item)| {
            let trusted = matches!(text_of(item.get("repository")).as_str(), "OPNsense" | "SunnyValley") && text_of(item.get("provided")) == "1";
            let tier = if trusted { tiers.get(&name).map(|tier| json!(tier)).unwrap_or(Value::Null) } else { json!("4") };
            item.insert("tier".into(), tier);
            Value::Object(item)
        })
        .collect();
    let changelog = match decode(&sources.changelogs) {
        Some(Value::Array(list)) => {
            let devel = version_is_devel(&sources.product_version);
            let mut kept: Vec<Value> = list
                .into_iter()
                .filter(|item| devel || !version_is_devel(&text_of(item.get("version"))))
                .map(|mut item| {
                    let date = iso_date(&text_of(item.get("date")));
                    item["date"] = json!(date);
                    item
                })
                .collect();
            kept.sort_by_key(|item| std::cmp::Reverse(text_of(item.get("date"))));
            kept
        }
        _ => Vec::new(),
    };
    let product = decode(&sources.product).filter(|value| !value.is_null()).unwrap_or_else(php_empty);
    json!({
        "product_id": sources.product_id,
        "product_version": sources.product_version,
        "package": packages.into_iter().map(|(_, item)| Value::Object(item)).collect::<Vec<_>>(),
        "plugin": plugin_rows,
        "changelog": changelog,
        "product": product,
    })
}

/// `/^\d+\.\d+\.[a-z]/i`.
fn version_is_devel(version: &str) -> bool {
    let mut parts = version.splitn(3, '.');
    let major = parts.next().unwrap_or("");
    let minor = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("");
    !major.is_empty() && major.chars().all(|c| c.is_ascii_digit()) && !minor.is_empty() && minor.chars().all(|c| c.is_ascii_digit()) && rest.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
}

/// `date_parse()` then `%04d-%02d-%02d`, for the changelog formats configd prints.
fn iso_date(text: &str) -> String {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let words: Vec<String> = text.split(|c: char| c.is_whitespace() || c == ',').filter(|word| !word.is_empty()).map(str::to_lowercase).collect();
    if let Some(first) = words.first() {
        let pieces: Vec<&str> = first.split('-').collect();
        if pieces.len() == 3 && pieces.iter().all(|piece| piece.chars().all(|c| c.is_ascii_digit())) {
            let num = |value: &str| value.parse::<u32>().unwrap_or(0);
            return format!("{:04}-{:02}-{:02}", num(pieces[0]), num(pieces[1]), num(pieces[2]));
        }
    }
    let month = words.iter().find_map(|word| MONTHS.iter().position(|name| word.starts_with(name))).map(|index| index as u32 + 1).unwrap_or(0);
    let numbers: Vec<u32> = words.iter().filter_map(|word| word.parse().ok()).collect();
    let year = numbers.iter().copied().find(|value| *value > 31).unwrap_or(0);
    let day = numbers.iter().copied().find(|value| *value <= 31).unwrap_or(0);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::system::testing::app_with;
    use crate::tests::{fake_configd, send};

    fn reply(event: &str) -> &'static str {
        match event {
            "firmware running" => "ready\n",
            "firmware status" => "***GOT REQUEST TO AUDIT HEALTH***\nfine\n***DONE***\n",
            "firmware product" => include_str!("../../../testdata/system/firmware_product.txt"),
            "firmware tiers" => include_str!("../../../testdata/system/firmware_tiers.txt"),
            "firmware remote" => include_str!("../../../testdata/system/firmware_remote.txt"),
            "firmware local" => include_str!("../../../testdata/system/firmware_local.txt"),
            "firmware changelog list" => include_str!("../../../testdata/system/firmware_changelog_list.txt"),
            _ if event.starts_with("&firmware") => "8a2c0f8e-1111-4222-8333-444455556666\n",
            _ => "OK\n",
        }
    }

    #[test]
    fn bytes_are_formatted_like_php() {
        assert_eq!(format_bytes("512"), "512B");
        assert_eq!(format_bytes("2048"), "2.0KiB");
        assert_eq!(format_bytes("5242880"), "5.0MiB");
        assert_eq!(format_bytes("12.5MiB"), "12.5MiB");
    }

    #[test]
    fn upgrade_status_reads_the_markers() {
        assert_eq!(upgrade_status("")["status"], "error");
        assert_eq!(upgrade_status("x\n***DONE***")["status"], "done");
        assert_eq!(upgrade_status("***REBOOT***")["status"], "reboot");
        assert_eq!(upgrade_status("working")["status"], "running");
    }

    #[test]
    fn status_without_a_check_and_with_updates() {
        let none = status(decode(include_str!("../../../testdata/system/firmware_product.txt")));
        assert!(none["status"] == "none" || none["status"] == "update" || none["status"] == "error", "{none}");
        assert_eq!(status(None)["status"], "error");
        let product = json!({
            "product_mirror": "https://pkg.opnsense.org",
            "product_check": {
                "connection": "ok", "repository": "ok", "download_size": "12 MiB", "needs_reboot": "1",
                "upgrade_packages": [{"name": "zlib", "current_version": "1", "new_version": "2", "repository": "OPNsense", "size": "1024"}],
                "new_packages": [{"name": "Abc", "version": "3", "repository": "OPNsense"}],
                "upgrade_sets": []
            }
        });
        let found = status(Some(product));
        assert_eq!(found["status"], "update");
        assert_eq!(found["status_reboot"], "1");
        assert_eq!(found["status_msg"], "There are 2 updates available, total download size is 12.0MiB. This update requires a reboot.");
        let names: Vec<&String> = found["all_packages"].as_object().unwrap().keys().collect();
        assert_eq!(names, ["Abc", "zlib"]);
        assert_eq!(found["all_packages"]["Abc"]["old"], "N/A");
        assert_eq!(found["all_sets"], json!([]));
    }

    #[test]
    fn changelog_dates_and_devel_versions() {
        assert_eq!(iso_date("July 29, 2026"), "2026-07-29");
        assert_eq!(iso_date("2026-07-29"), "2026-07-29");
        assert!(version_is_devel("26.7.a"));
        assert!(!version_is_devel("26.7.1"));
    }

    #[test]
    fn subscription_rules() {
        let options = RepositoryOptions {
            families: vec![("".into(), "Community".into()), ("business".into(), "Business".into())],
            families_sub: vec!["business".into()],
            mirrors: vec![("".into(), "(default)".into()), ("https://deciso".into(), "Deciso".into())],
            mirrors_sub: vec!["https://deciso".into()],
            ..Default::default()
        };
        let leaf = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), NodeValue::Leaf(v.to_string()))).collect::<Vec<_>>();
        assert!(firmware_problems(&options, &leaf(&[("mirror", ""), ("type", "")])).is_empty());
        assert_eq!(firmware_problems(&options, &leaf(&[("mirror", "https://deciso"), ("type", "")]))[0].0, "subscription");
        let wrong_type = firmware_problems(&options, &leaf(&[("mirror", "https://deciso"), ("type", ""), ("subscription", "abcdefgh-1234-1234-1234-123456789012")]));
        assert_eq!(wrong_type, vec![("type".to_string(), "Subscription requires the following type: Business".to_string())]);
        assert_eq!(firmware_problems(&options, &leaf(&[("mirror", ""), ("type", ""), ("subscription", "x")]))[0].1, "Subscription cannot be set for non-subscription firmware mirror");
        assert_eq!(firmware_problems(&options, &leaf(&[("mirror", ""), ("type", "nope")]))[0].0, "type");
    }

    #[tokio::test]
    async fn reads_and_actions_send_the_php_events() {
        let (socket, seen, thread) = fake_configd(reply, 18);
        let (app, dir) = app_with("<opnsense><system><firmware><plugins>os-missing</plugins></firmware></system></opnsense>", socket);
        assert_eq!(send(&app, "GET", "/api/core/firmware/running", "").await, json!({"status": "ready"}));
        assert_eq!(send(&app, "GET", "/api/core/firmware/upgradestatus", "").await["status"], "done");
        let info = send(&app, "GET", "/api/core/firmware/info", "").await;
        assert!(info["package"].as_array().unwrap().len() > 10, "{info}");
        let plugins = info["plugin"].as_array().unwrap();
        assert_eq!(plugins[0]["name"], "os-missing", "a configured but missing plugin sorts first");
        assert_eq!(plugins[0]["installed"], "0");
        assert!(info["changelog"].as_array().unwrap().iter().all(|item| item["date"].as_str().unwrap().len() == 10));
        for (url, event) in [
            ("/api/core/firmware/check", "&firmware check"),
            ("/api/core/firmware/update", "&firmware update"),
            ("/api/core/firmware/upgrade", "&firmware upgrade"),
            ("/api/core/firmware/reboot", "&firmware reboot"),
            ("/api/core/firmware/health", "&firmware health"),
            ("/api/core/firmware/install/os-theme-cicada", "&firmware install 'os-theme-cicada'"),
            ("/api/core/firmware/remove/os-bad%3Bname", "&firmware remove 'os-badname'"),
            ("/api/core/firmware/lock/zlib", "&firmware lock 'zlib'"),
        ] {
            let answered = send(&app, "POST", url, "{}").await;
            assert_eq!(answered["status"], "ok", "{url} {answered}");
            assert_eq!(answered["msg_uuid"], "8a2c0f8e-1111-4222-8333-444455556666");
            assert!(seen.lock().unwrap().iter().any(|seen| seen == event), "{event} not sent: {:?}", seen.lock().unwrap());
        }
        assert_eq!(send(&app, "GET", "/api/core/firmware/update", "").await, json!({"status": "failure"}));
        assert_eq!(send(&app, "GET", "/api/core/firmware/changelog/26.7", "").await, json!({"status": "failure"}));
        assert_eq!(send(&app, "POST", "/api/core/firmware/sync_plugins", "{}").await, json!({"status": "ok"}));
        thread.join().unwrap();
        let events = seen.lock().unwrap().clone();
        assert!(events.iter().filter(|event| *event == "firmware flush").count() == 2, "{events:?}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
