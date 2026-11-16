//! Lobby: Dashboard, ported from OPNsense 26.7 `Core/Api/DashboardController`,
//! plus the endpoints its widgets call that no other handler answers:
//! `Diagnostics/Api/CpuUsageController` (`getCPUType` under every spelling the
//! router accepts, and `stream`), `TrafficController::streamAction`,
//! `FirewallController::streamLogAction`, `SystemController::systemTemperatureAction`
//! and `InterfaceController::getInterfaceNamesAction`.
//!
//! The layout is stored per user in `system/user/dashboard` as base64 JSON,
//! exactly as `JsonField::serialize` writes it, so a layout saved here opens
//! in the PHP GUI and the other way round. The widget list comes from the
//! widget metadata XML (`/usr/local/opnsense/www/js/widgets/Metadata/*.xml`),
//! filtered by the signed-in user's privileges like `ACL::isPageAccessible`.
//!
//! Streams are server-sent events copied from configd as they arrive, the way
//! `ApiControllerBase::configdStream` hands configd's socket to the client.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::task::{Context, Poll};

use axum::body::{Body, Bytes};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::super::Request;
use crate::App;

const WIDGET_DIR: &str = "/usr/local/opnsense/www/js/widgets";
const FEED_URL: &str = "https://forum.opnsense.org/index.php?board=11.0&action=.xml;limit=5;type=rss2";
/// `JsonField::$maxsize`.
const DASHBOARD_MAX: usize = 1024 * 1024;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    let action = normalize(request.action);
    let response = match (request.module, request.controller, action.as_str()) {
        ("core", "dashboard", "getdashboard") => {
            let user = crate::session_user();
            Json(get_dashboard(app, user.as_deref(), &widget_dir())).into_response()
        }
        ("core", "dashboard", "savewidgets") => {
            Json(save_widgets(app, request.is_get, crate::session_user().as_deref(), request.body)).into_response()
        }
        ("core", "dashboard", "restoredefaults") => {
            Json(restore_defaults(app, request.is_get, crate::session_user().as_deref())).into_response()
        }
        ("core", "dashboard", "productinfofeed") => Json(product_info_feed().await).into_response(),
        ("core", "dashboard", "picture") => Json(picture(app)).into_response(),
        ("core", "system", "reboot") => power(app, request.is_get, "system reboot").await,
        ("core", "system", "halt") => power(app, request.is_get, "system halt").await,
        ("diagnostics", "cpu_usage", "getcputype") => {
            return crate::diag_live::answer(app, true, "diagnostics", "cpu_usage", "get_c_p_u_type", &[], request.uri).await;
        }
        ("diagnostics", "cpu_usage", "stream") => configd_stream(app, "system cpu stream", &["1"]).await,
        ("diagnostics", "traffic", "stream") => {
            let interval = request.arg(0).unwrap_or("1");
            configd_stream(app, "interface stream traffic", &[interval]).await
        }
        ("diagnostics", "firewall", "streamlog") => configd_stream(app, "filter stream log", &[]).await,
        ("diagnostics", "log", _) if request.is_get && request.arg(1) == Some("live") => {
            // `LogController::__call`, GET `<module>/<scope>/live`: the live tail for the Live Log widget.
            let query = |name: &str| request.query(name).map(|value| percent_decode(&value)).unwrap_or_default();
            let offset = php_int(&query("offset")).to_string();
            let scope = request.arg(0).unwrap_or("");
            let params = [offset.as_str(), &query("searchPhrase"), request.action, scope, &query("severity")];
            let mut response = configd_stream(app, "system diag log_live", &params).await;
            response.headers_mut().insert("x-accel-buffering", header::HeaderValue::from_static("no"));
            response
        }
        ("diagnostics", "system", "systeminformation") => {
            // PHP's systemInformationAction answers name, versions and updates
            // only; the shared reader also lists interfaces for the old dashboard.
            let crate::Json(mut body) = crate::guest_system_information(app).await?;
            if let Value::Object(map) = &mut body {
                map.shift_remove("interfaces");
            }
            Json(body).into_response()
        }
        ("diagnostics", "system", "systemtime") => Json(system_time(app).await).into_response(),
        ("diagnostics", "system", "systemtemperature") => Json(system_temperature(app).await).into_response(),
        ("diagnostics", "interface", "getinterfacenames") => Json(interface_names(app)).into_response(),
        _ => return None,
    };
    Some(response)
}

/// The guest's widget directory. Off an OPNsense userland (local runs and the
/// crate tests) the 26.7 metadata recorded in `testdata/lobby/widgets` stands in.
fn widget_dir() -> PathBuf {
    let guest = Path::new(WIDGET_DIR);
    if guest.join("Metadata").is_dir() {
        guest.to_path_buf()
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/lobby/widgets")
    }
}

/// PHP resolves `get_dashboard`, `getDashboard` and `getdashboard` to the same
/// method (underscores become camel case, and method names ignore case).
fn normalize(action: &str) -> String {
    action.chars().filter(|ch| *ch != '_').flat_map(char::to_lowercase).collect()
}

// ---------------------------------------------------------------- layout

/// `getDefaultDashboard()`, including the string width of `services`.
fn default_dashboard() -> Value {
    json!({
        "options": [],
        "widgets": [
            {"id": "systeminformation", "x": 0, "y": 0, "w": 2},
            {"id": "memory", "x": 2, "y": 0},
            {"id": "disk", "x": 3, "y": 0},
            {"id": "interfacestatistics", "x": 4, "y": 0, "w": 4},
            {"id": "firewall", "x": 8, "y": 0, "w": 4},
            {"id": "gateways", "x": 2, "y": 1, "w": 2},
            {"id": "interfaces", "x": 4, "y": 1, "w": 4},
            {"id": "services", "x": 4, "y": 2, "w": "4"},
            {"id": "traffic", "x": 8, "y": 1, "w": 4},
            {"id": "cpu", "x": 0, "y": 1, "w": 2},
            {"id": "announcements", "x": 2, "y": 2, "w": 2},
        ]
    })
}

/// One `<metadata>` child: a widget the dashboard can load.
struct WidgetMeta {
    id: String,
    filename: String,
    link: String,
    endpoints: Vec<String>,
    translations: Vec<(String, String)>,
}

/// `getMetadata()`: every `Metadata/*.xml` file whose root is `<metadata>`, in
/// file name order (PHP's `glob` sorts).
fn widget_metadata(widget_dir: &Path) -> Vec<WidgetMeta> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(widget_dir.join("Metadata"))
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("xml"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut widgets = Vec::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let Ok(document) = Document::parse(&text) else { continue };
        if document.root.name != "metadata" {
            continue;
        }
        for widget in document.root.element_children() {
            let text_of = |name: &str| widget.child(name).map(Element::text).unwrap_or_default();
            let endpoints = widget
                .child("endpoints")
                .map(|endpoints| endpoints.children_named("endpoint").map(Element::text).collect())
                .unwrap_or_default();
            let translations = widget
                .child("translations")
                .map(|items| items.element_children().map(|item| (item.name.clone(), item.text())).collect())
                .unwrap_or_default();
            widgets.push(WidgetMeta {
                id: widget.name.clone(),
                filename: text_of("filename"),
                link: text_of("link"),
                endpoints,
                translations,
            });
        }
    }
    widgets
}

/// The privilege names a user holds directly and through group membership.
pub(super) fn user_privileges(document: &Document, username: &str) -> Vec<String> {
    let mut privs = Vec::new();
    let Some(system) = document.root.child("system") else { return privs };
    let mut uid = String::new();
    let push = |text: String, privs: &mut Vec<String>| {
        privs.extend(text.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_string));
    };
    for user in system.children_named("user") {
        if user.child("name").map(Element::text).as_deref() == Some(username) {
            uid = user.child("uid").map(Element::text).unwrap_or_default();
            for item in user.children_named("priv") {
                push(item.text(), &mut privs);
            }
        }
    }
    for group in system.children_named("group") {
        let member = group.children_named("member").any(|node| {
            node.text().split(',').any(|member| member == username || (!uid.is_empty() && member == uid))
        });
        if member {
            for item in group.children_named("priv") {
                push(item.text(), &mut privs);
            }
        }
    }
    privs
}

/// URL patterns per privilege from every `ACL/ACL.xml` under the models tree.
fn acl_patterns(models: &Path, privileges: &[String]) -> Vec<String> {
    let mut patterns = Vec::new();
    let mut stack = vec![models.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.file_name().and_then(|name| name.to_str()) != Some("ACL.xml") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let Ok(document) = Document::parse(&text) else { continue };
            for privilege in document.root.element_children() {
                if !privileges.contains(&privilege.name) {
                    continue;
                }
                if let Some(list) = privilege.child("patterns") {
                    patterns.extend(list.children_named("pattern").map(Element::text));
                }
            }
        }
    }
    patterns
}

/// `ACL::urlMatch`: `*` is a wildcard, a trailing `/*`, `&*` or `?*` also
/// matches the bare prefix, and the pattern is anchored after a leading `/`.
fn url_match(url: &str, mask: &str) -> bool {
    let url = url.split('#').next().unwrap_or("");
    let Some(url) = url.strip_prefix('/') else { return false };
    if let Some(base) = mask.strip_suffix('*').and_then(|prefix| prefix.strip_suffix(['/', '&', '?'])) {
        if wildcard_match(url, base) {
            return true;
        }
    }
    wildcard_match(url, mask)
}

/// Glob match where `*` matches any run of characters.
fn wildcard_match(text: &str, pattern: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return text == pattern;
    }
    let Some(mut rest) = text.strip_prefix(parts[0]) else { return false };
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(parts[parts.len() - 1])
}

/// Endpoint access for the widget filter. Without a signed-in user (local
/// runs without `--enforce`) every widget is offered.
struct Access {
    patterns: Option<Vec<String>>,
}

impl Access {
    fn for_user(document: Option<&Document>, username: Option<&str>) -> Self {
        let (Some(document), Some(username)) = (document, username) else {
            return Access { patterns: None };
        };
        let privileges = user_privileges(document, username);
        let mut patterns = acl_patterns(&crate::models_root(), &privileges);
        if privileges.iter().any(|name| name == "page-all") {
            patterns.push("*".into());
        }
        Access { patterns: Some(patterns) }
    }

    /// `canAccessEndpoints`.
    fn allows(&self, endpoints: &[String]) -> bool {
        let Some(patterns) = &self.patterns else { return true };
        endpoints.iter().all(|endpoint| patterns.iter().any(|mask| mask == "*" || url_match(endpoint, mask)))
    }
}

/// The stored layout of a user: base64 of the posted JSON, or empty.
fn stored_dashboard(document: &Document, username: &str) -> Option<Value> {
    let user = document.root.child("system")?.children_named("user").find(|user| {
        user.child("name").map(Element::text).as_deref() == Some(username)
    })?;
    let encoded = user.child("dashboard").map(Element::text).unwrap_or_default();
    if encoded.trim().is_empty() {
        return None;
    }
    let decoded = b64_decode(encoded.trim())?;
    let value: Value = serde_json::from_slice(&decoded).ok()?;
    php_assoc(value)
}

/// `json_decode($text, true)` then PHP `empty()`: an empty or scalar result is no layout.
fn php_assoc(value: Value) -> Option<Value> {
    match value {
        Value::Object(map) if !map.is_empty() => Some(Value::Object(map)),
        Value::Array(items) if !items.is_empty() => Some(Value::Array(items)),
        _ => None,
    }
}

/// `getDashboardAction`.
fn get_dashboard(app: &App, username: Option<&str>, widget_dir: &Path) -> Value {
    let document = {
        let _guard = app.inner.gate.lock().expect("lock");
        crate::load_config(app).ok()
    };
    let user_known = match (&document, username) {
        (Some(document), Some(name)) => document
            .root
            .child("system")
            .is_some_and(|system| system.children_named("user").any(|user| user.child("name").map(Element::text).as_deref() == Some(name))),
        _ => false,
    };
    let mut dashboard = match (&document, username) {
        (Some(document), Some(name)) if user_known => stored_dashboard(document, name),
        _ => None,
    }
    .unwrap_or_else(default_dashboard);

    let access = Access::for_user(document.as_ref(), username);
    let mut modules = Vec::new();
    for widget in widget_metadata(widget_dir) {
        let link = if !widget.link.is_empty() && !access.allows(std::slice::from_ref(&widget.link)) {
            String::new()
        } else {
            widget.link.clone()
        };
        let recorded = widget_dir.join("files.txt");
        let present = widget_dir.join(&widget.filename).is_file()
            || std::fs::read_to_string(&recorded).is_ok_and(|names| names.lines().any(|name| name == widget.filename));
        if !access.allows(&widget.endpoints) || !present {
            continue;
        }
        let translations = if widget.translations.is_empty() {
            json!([])
        } else {
            Value::Object(widget.translations.into_iter().map(|(key, value)| (key, Value::String(value))).collect())
        };
        modules.push(json!({"id": widget.id, "module": widget.filename, "link": link, "translations": translations}));
    }
    let ids: Vec<&str> = modules.iter().filter_map(|module| module["id"].as_str()).collect();
    let widgets: Vec<Value> = dashboard
        .get("widgets")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|widget| widget.get("id").and_then(php_scalar).is_some_and(|id| ids.contains(&id.as_str())))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if let Value::Object(map) = &mut dashboard {
        map.insert("widgets".into(), Value::Array(widgets));
    }
    json!({"modules": modules, "dashboard": dashboard})
}

fn php_scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// `saveWidgetsAction`: the whole posted body is stored, as PHP serializes `getPost()`.
fn save_widgets(app: &App, is_get: bool, username: Option<&str>, body: Option<&Value>) -> Value {
    let failed = json!({"result": "failed"});
    let Some(Value::Object(posted)) = body else { return failed };
    if is_get || !posted.contains_key("widgets") {
        return failed;
    }
    let Some(username) = username else { return failed };
    let encoded = php_json_encode(&Value::Object(posted.clone()));
    if encoded.len() > DASHBOARD_MAX {
        return json!({"errorMessage": "Dashboard size limit reached", "errorTitle": "An error occurred"});
    }
    match write_dashboard(app, username, &b64_encode(encoded.as_bytes())) {
        Ok(true) => json!({"result": "saved"}),
        Ok(false) => failed,
        Err(message) => json!({"result": "failed", "errorMessage": message}),
    }
}

/// `restoreDefaultsAction`: empties the stored layout.
fn restore_defaults(app: &App, is_get: bool, username: Option<&str>) -> Value {
    let failed = json!({"result": "failed"});
    let Some(username) = username.filter(|_| !is_get) else { return failed };
    match write_dashboard(app, username, "") {
        Ok(true) => json!({"result": "saved"}),
        Ok(false) => failed,
        Err(message) => json!({"result": "failed", "errorMessage": message}),
    }
}

/// Sets `<dashboard>` of one user; `Ok(false)` when the user is not local.
fn write_dashboard(app: &App, username: &str, value: &str) -> Result<bool, String> {
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = crate::load_config(app)?;
    let Some(user) = document.root.child_mut("system").child_where_mut("user", |user| {
        user.child("name").map(Element::text).as_deref() == Some(username)
    }) else {
        return Ok(false);
    };
    user.child_mut("dashboard").set_text(value);
    crate::store_config(app, &document)?;
    Ok(true)
}

/// `pictureAction`: the System: General picture as a data source for the widget.
fn picture(app: &App) -> Value {
    let failed = json!({"result": "failed"});
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(document) = crate::load_config(app) else { return failed };
    let Some(system) = document.root.child("system") else { return failed };
    let text = |name: &str| system.child(name).map(Element::text).unwrap_or_default();
    let (picture, filename) = (text("picture"), text("picture_filename"));
    if php_empty_text(&picture) || php_empty_text(&filename) {
        return failed;
    }
    let extension = Path::new(&filename).extension().and_then(|ext| ext.to_str()).unwrap_or("");
    if extension.is_empty() {
        return failed;
    }
    json!({"result": "ok", "mime": format!("image/{extension}"), "picture": picture})
}

fn php_empty_text(text: &str) -> bool {
    text.is_empty() || text == "0"
}

// ---------------------------------------------------------------- announcements

/// `productInfoFeedAction`: the forum RSS feed, fetched the way PHP's curl
/// does. A host without internet access answers `{"items": []}`.
async fn product_info_feed() -> Value {
    let output = tokio::task::spawn_blocking(|| {
        std::process::Command::new("curl")
            .args(["-s", "--max-time", "30", FEED_URL])
            .stderr(std::process::Stdio::null())
            .output()
            .ok()
            .map(|output| String::from_utf8_lossy(&output.stdout).to_string())
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default();
    json!({"items": feed_items(&output)})
}

fn feed_items(rss: &str) -> Vec<Value> {
    let Ok(document) = Document::parse(rss) else { return Vec::new() };
    let Some(channel) = document.root.child("channel") else { return Vec::new() };
    channel
        .children_named("item")
        .map(|item| {
            let text = |name: &str| item.child(name).map(Element::text).unwrap_or_default();
            json!({
                "title": text("title"),
                "description": text("description"),
                "link": text("link"),
                "pubDate": text("pubDate"),
                "guid": text("guid"),
            })
        })
        .collect()
}

// ---------------------------------------------------------------- power

/// `SystemController::rebootAction` / `haltAction`: a POST hands the event to
/// configd detached (`&` prefix) and answers ok without waiting; a GET fails.
async fn power(app: &App, is_get: bool, event: &str) -> Response {
    if is_get {
        return Json(json!({"status": "failed"})).into_response();
    }
    let _ = crate::configd::run(&app.inner.configd_socket, &format!("&{event}")).await;
    Json(json!({"status": "ok"})).into_response()
}

// ---------------------------------------------------------------- widget reads

/// `systemTimeAction`: uptime, current and boot time, last config change and load.
async fn system_time(app: &App) -> Value {
    let reply = crate::configd::run(&app.inner.configd_socket, "system sysctl values kern.boottime,vm.loadavg").await.unwrap_or_default();
    let values: Value = serde_json::from_str(reply.trim()).unwrap_or(Value::Null);
    let boottime = values["kern.boottime"].as_str().unwrap_or("");
    let boot: i64 = boottime.split("sec = ").nth(1).map(|rest| rest.chars().take_while(char::is_ascii_digit).collect::<String>()).and_then(|digits| digits.parse().ok()).unwrap_or(0);
    let revision = {
        let _guard = app.inner.gate.lock().expect("lock");
        crate::load_config(app)
            .ok()
            .and_then(|document| document.root.child("revision").and_then(|revision| revision.child("time")).map(Element::text))
            .and_then(|time| time.trim().split('.').next().and_then(|whole| whole.parse::<i64>().ok()))
            .unwrap_or(0)
    };
    let load: Vec<&str> = values["vm.loadavg"].as_str().unwrap_or("").split(' ').collect();
    let loadavg = if load.len() == 5 && load[0] == "{" && load[4] == "}" { load[1..4].join(", ") } else { "N/A".to_string() };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0);
    json!({
        "uptime": format_uptime(now - boot),
        "datetime": php_date(now).await,
        "boottime": php_date(boot).await,
        "config": php_date(revision).await,
        "loadavg": loadavg,
    })
}

/// `formatUptime`: `H:MM:SS`, prefixed by `N day(s), ` after the first day.
fn format_uptime(uptime: i64) -> String {
    let (days, hours, minutes, seconds) = (uptime / 86400, uptime % 86400 / 3600, uptime % 3600 / 60, uptime % 60);
    if days > 0 {
        format!("{days} {}, {hours:02}:{minutes:02}:{seconds:02}", if days > 1 { "days" } else { "day" })
    } else {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    }
}

/// PHP `date("D M j G:i:s T Y", $ts)` in the system time zone, through `date(1)`.
async fn php_date(timestamp: i64) -> String {
    tokio::task::spawn_blocking(move || {
        let format = "+%a %b %e %k:%M:%S %Z %Y";
        let output = std::process::Command::new("date")
            .args(["-r", &timestamp.to_string(), format])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .or_else(|| std::process::Command::new("date").args(["-d", &format!("@{timestamp}"), format]).output().ok())?;
        let text = String::from_utf8_lossy(&output.stdout).to_string();
        Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default()
}

/// `systemTemperatureAction`: the sensors configd found, read in one sysctl call.
async fn system_temperature(app: &App) -> Value {
    let sensors = crate::configd::run(&app.inner.configd_socket, "system sensors").await.unwrap_or_default();
    let names = sensors.split('\n').collect::<Vec<_>>().join(",");
    let event = format!("system sysctl values {}", escapeshellarg(&names));
    let reply = crate::configd::run(&app.inner.configd_socket, &event).await.unwrap_or_default();
    let Ok(Value::Object(values)) = serde_json::from_str::<Value>(reply.trim()) else {
        return json!([]);
    };
    let rows: Vec<Value> = values.iter().map(|(name, value)| temperature_row(name, value)).collect();
    Value::Array(rows)
}

fn temperature_row(name: &str, value: &Value) -> Value {
    let raw = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    };
    let (kind, label) = if name.starts_with("hw.acpi.") {
        ("zone", "Zone")
    } else if name.starts_with("dev.amdtemp.") {
        ("amd", "AMD")
    } else if name.starts_with("dev.pchtherm.") {
        ("platform", "Platform")
    } else if name.starts_with("dev.cpu.") {
        ("cpu", "CPU")
    } else {
        ("other", "Other")
    };
    json!({
        "device": name,
        "device_seq": php_int(&name.chars().filter(|ch| ch.is_ascii_digit() || *ch == '+' || *ch == '-').collect::<String>()),
        "temperature": raw.replace('C', "").trim(),
        "type_translated": label,
        "type": kind,
    })
}

/// PHP `(int)` of a string: the leading integer, 0 when there is none.
fn php_int(text: &str) -> i64 {
    let mut end = 0;
    for (index, ch) in text.char_indices() {
        if ch.is_ascii_digit() || (index == 0 && (ch == '-' || ch == '+')) {
            end = index + ch.len_utf8();
        } else {
            break;
        }
    }
    text[..end].parse().unwrap_or(0)
}

/// `getInterfaceNames()`: device to description (or the upper-case key),
/// sorted with `natcasesort` on the description.
fn interface_names(app: &App) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(document) = crate::load_config(app) else { return json!([]) };
    let mut names: Vec<(String, String)> = Vec::new();
    if let Some(interfaces) = document.root.child("interfaces") {
        for node in interfaces.element_children() {
            let device = node.child("if").map(Element::text).unwrap_or_default();
            let descr = node.child("descr").map(Element::text).unwrap_or_default();
            let label = if php_empty_text(&descr) { node.name.to_uppercase() } else { descr };
            match names.iter_mut().find(|(key, _)| *key == device) {
                Some(entry) => entry.1 = label,
                None => names.push((device, label)),
            }
        }
    }
    names.sort_by(|left, right| natcase(&left.1, &right.1));
    if names.is_empty() {
        return json!([]);
    }
    Value::Object(names.into_iter().map(|(key, value)| (key, Value::String(value))).collect::<Map<_, _>>())
}

fn natcase(left: &str, right: &str) -> Ordering {
    crate::natural_cmp(left, right)
}

// ---------------------------------------------------------------- streams

/// `configdpStream`: write the event (each parameter shell-quoted) and copy
/// configd's output to the client as server-sent events until either side
/// closes. A socket that cannot be reached is PHP's null content: an empty body.
async fn configd_stream(app: &App, event: &str, params: &[&str]) -> Response {
    let mut command = event.to_string();
    for param in params {
        command.push(' ');
        command.push_str(&escapeshellarg(param));
    }
    let headers = [(header::CONTENT_TYPE, "text/event-stream"), (header::CACHE_CONTROL, "no-cache")];
    let Ok(socket) = tokio::net::UnixStream::connect(&app.inner.configd_socket).await else {
        return (StatusCode::OK, headers).into_response();
    };
    let mut written = 0;
    let bytes = command.as_bytes();
    while written < bytes.len() {
        if socket.writable().await.is_err() {
            return (StatusCode::OK, headers).into_response();
        }
        match socket.try_write(&bytes[written..]) {
            Ok(size) => written += size,
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(_) => return (StatusCode::OK, headers).into_response(),
        }
    }
    (StatusCode::OK, headers, Body::from_stream(ConfigdEvents { socket, done: false })).into_response()
}

/// configd's reply as a byte stream, NULs (the end marker) removed.
struct ConfigdEvents {
    socket: tokio::net::UnixStream,
    done: bool,
}

impl futures_core::Stream for ConfigdEvents {
    type Item = Result<Bytes, std::io::Error>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        loop {
            if this.done {
                return Poll::Ready(None);
            }
            match this.socket.poll_read_ready(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Err(_)) => {
                    this.done = true;
                    continue;
                }
                Poll::Ready(Ok(())) => {}
            }
            let mut buffer = vec![0u8; 8192];
            match this.socket.try_read(&mut buffer) {
                Ok(0) => this.done = true,
                Ok(size) => {
                    buffer.truncate(size);
                    buffer.retain(|byte| *byte != 0);
                    if !buffer.is_empty() {
                        return Poll::Ready(Some(Ok(Bytes::from(buffer))));
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => this.done = true,
            }
        }
    }
}

/// A query-string value as PHP's `$_GET` holds it: `+` is a space and `%XX` is decoded.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                match std::str::from_utf8(&bytes[index + 1..index + 3]).ok().and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                    Some(byte) => {
                        out.push(byte);
                        index += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn escapeshellarg(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

// ---------------------------------------------------------------- encoding

/// `json_encode` with PHP's defaults: `/` escaped, non-ASCII as `\uXXXX`, and
/// an empty object written as `[]` (a decoded empty array).
fn php_json_encode(value: &Value) -> String {
    let mut out = String::new();
    write_php_json(value, &mut out);
    out
}

fn write_php_json(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => out.push_str(&number.to_string()),
        Value::String(text) => write_php_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_php_json(item, out);
            }
            out.push(']');
        }
        Value::Object(map) if map.is_empty() => out.push_str("[]"),
        Value::Object(map) => {
            out.push('{');
            for (index, (key, item)) in map.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_php_string(key, out);
                out.push(':');
                write_php_json(item, out);
            }
            out.push('}');
        }
    }
}

fn write_php_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ch if (ch as u32) < 0x20 || (ch as u32) > 0x7e => {
                let mut units = [0u16; 2];
                for unit in ch.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let number = (u32::from(triple[0]) << 16) | (u32::from(triple[1]) << 8) | u32::from(triple[2]);
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(B64[((number >> (18 - 6 * index)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `base64_decode` (non-strict): characters outside the alphabet are skipped.
fn b64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0;
    for byte in text.bytes() {
        if byte == b'=' {
            break;
        }
        let Some(value) = B64.iter().position(|item| *item == byte) else { continue };
        buffer = (buffer << 6) | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fake_configd, send, send_as, uuid_nonce};
    use http_body_util::BodyExt;
    use opn_model::Model;
    use tower::ServiceExt;

    const TESTDATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/lobby");

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("opn-lobby-{tag}-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The guest's widget directory: its metadata XML and an empty file per module.
    fn widget_dir() -> PathBuf {
        let dir = temp_dir("widgets");
        std::fs::create_dir_all(dir.join("Metadata")).unwrap();
        std::fs::copy(format!("{TESTDATA}/widgets/Metadata/Core.xml"), dir.join("Metadata/Core.xml")).unwrap();
        for name in std::fs::read_to_string(format!("{TESTDATA}/widgets/files.txt")).unwrap().lines() {
            std::fs::write(dir.join(name), "").unwrap();
        }
        dir
    }

    fn app_with(config: &str, socket: Option<PathBuf>) -> (App, PathBuf) {
        let dir = temp_dir("app");
        let path = dir.join("config.xml");
        std::fs::write(&path, config).unwrap();
        let model = Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap();
        let app = match socket {
            Some(socket) => App::with_socket(path.clone(), model, socket),
            None => App::new(path.clone(), model),
        };
        (app, path)
    }

    const USERS: &str = r#"<opnsense><system><hostname>fw</hostname><group><name>admins</name><member>0</member><priv>page-all</priv></group><user><uid>0</uid><name>root</name><password>secret-pass</password><dashboard/></user><user><uid>1000</uid><name>ada</name><password>secret-pass</password><priv>page-dashboard</priv></user></system><interfaces><wan><if>vtnet1</if><descr>WAN</descr></wan><lan><enable>1</enable><if>vtnet0</if><descr>LAN</descr></lan><lo0><if>lo0</if><descr>Loopback</descr></lo0><opt1><if>vtnet2</if></opt1></interfaces></opnsense>"#;

    #[tokio::test]
    async fn get_dashboard_lists_the_guest_modules_and_the_default_layout() {
        let php: Value = serde_json::from_str(&std::fs::read_to_string(format!("{TESTDATA}/php/get_dashboard.json")).unwrap()).unwrap();
        let (app, _) = app_with(USERS, None);
        let dir = widget_dir();
        // root holds page-all through no group here, so the signed-out view (every widget) is compared.
        let ours = get_dashboard(&app, None, &dir);
        assert_eq!(ours["modules"], php["modules"]);
        assert_eq!(ours["dashboard"], php["dashboard"]);
        assert_eq!(ours["dashboard"]["widgets"][7]["w"], "4", "services keeps PHP's string width");
    }

    #[test]
    fn widgets_need_every_endpoint_and_links_are_dropped_when_not_allowed() {
        let access = Access {
            patterns: Some(
                ["ui/core/dashboard", "api/core/dashboard/*", "api/diagnostics/cpu_usage/*", "api/diagnostics/system/system_disk", "api/diagnostics/system/system_information", "api/diagnostics/system/system_time"]
                    .map(String::from)
                    .to_vec(),
            ),
        };
        assert!(access.allows(&["/api/diagnostics/cpu_usage/*".into()]));
        assert!(access.allows(&["/api/core/dashboard/product_info_feed".into()]));
        assert!(access.allows(&["/api/diagnostics/system/system_information".into(), "/api/diagnostics/system/system_time".into()]));
        assert!(!access.allows(&["/api/diagnostics/traffic/interface".into()]));
        assert!(access.allows(&[]), "an independent widget needs nothing");
        assert!(url_match("/api/core/dashboard", "api/core/dashboard/*"), "a trailing /* also matches the bare path");
        assert!(!url_match("/api/core/dashboardx", "api/core/dashboard/*"));
        assert!(url_match("/system_usermanager_passwordmg.php?x=1", "system_usermanager_passwordmg.php*"));
        assert!(url_match("/ui/interfaces/overview#x", "ui/interfaces/overview"));
    }

    #[tokio::test]
    async fn privileges_come_from_user_and_groups_and_map_through_acl_xml() {
        let document = Document::parse(r#"<opnsense><system><group><name>ops</name><member>1000</member><priv>page-diagnostics-traffic-graph</priv></group><user><uid>1000</uid><name>ada</name><priv>page-dashboard,page-system-login-logout</priv></user></system></opnsense>"#).unwrap();
        let privs = user_privileges(&document, "ada");
        assert_eq!(privs, ["page-dashboard", "page-system-login-logout", "page-diagnostics-traffic-graph"]);
        let models = temp_dir("acl");
        std::fs::create_dir_all(models.join("OPNsense/Core/ACL")).unwrap();
        std::fs::write(
            models.join("OPNsense/Core/ACL/ACL.xml"),
            "<acl><page-system-login-logout><name>Lobby: Dashboard</name><patterns><pattern>ui/core/dashboard</pattern><pattern>api/core/dashboard/*</pattern></patterns></page-system-login-logout><page-all><patterns><pattern>*</pattern></patterns></page-all></acl>",
        )
        .unwrap();
        assert_eq!(acl_patterns(&models, &privs), ["ui/core/dashboard", "api/core/dashboard/*"]);
    }

    #[tokio::test]
    async fn save_and_restore_store_base64_json_on_the_signed_in_user() {
        let (app, path) = app_with(USERS, None);
        let login = send(&app, "POST", "/api/core/auth/login", r#"{"username":"root","password":"secret-pass"}"#).await;
        let token = login["token"].as_str().unwrap().to_string();
        let layout = r#"{"options":{},"widgets":[{"id":"cpu","x":0,"y":9,"w":2,"h":12,"widget":{"note":"caf\u00e9 / <b>"}}],"layouts":{"12":{"cpu":{"id":"cpu","x":0,"y":9,"w":2,"h":12}}}}"#;

        let anonymous = send(&app, "POST", "/api/core/dashboard/save_widgets", layout).await;
        assert_eq!(anonymous, json!({"result": "failed"}), "no session, no user to store for");
        let missing = send_as(&app, "POST", "/api/core/dashboard/save_widgets", r#"{"options":[]}"#, Some(&token)).await;
        assert_eq!(missing, json!({"result": "failed"}), "PHP requires a widgets key");
        let get = send_as(&app, "GET", "/api/core/dashboard/save_widgets", "", Some(&token)).await;
        assert_eq!(get, json!({"result": "failed"}));

        let saved = send_as(&app, "POST", "/api/core/dashboard/save_widgets", layout, Some(&token)).await;
        assert_eq!(saved, json!({"result": "saved"}));
        let stored = Document::load_file(&path).unwrap();
        let encoded = stored.root.child("system").unwrap().children_named("user").next().unwrap().child("dashboard").unwrap().text();
        let decoded = String::from_utf8(b64_decode(&encoded).unwrap()).unwrap();
        assert!(decoded.contains("\"note\":\"caf\\u00e9 \\/ <b>\""), "{decoded}");
        assert!(decoded.contains(r#""options":[]"#), "{decoded}");
        assert_eq!(stored_dashboard(&stored, "root").unwrap()["widgets"][0]["h"], 12);

        let reset = send_as(&app, "POST", "/api/core/dashboard/restore_defaults", "{}", Some(&token)).await;
        assert_eq!(reset, json!({"result": "saved"}));
        let stored = Document::load_file(&path).unwrap();
        assert!(stored_dashboard(&stored, "root").is_none());
        assert_eq!(send(&app, "POST", "/api/core/dashboard/restore_defaults", "{}").await, json!({"result": "failed"}));
    }

    #[tokio::test]
    async fn stored_layout_is_returned_with_unknown_widgets_dropped() {
        let payload = json!({"options": [], "widgets": [{"id": "cpu", "x": 1}, {"id": "gone", "x": 2}], "layouts": {"12": {}}});
        let config = USERS.replace("<dashboard/>", &format!("<dashboard>{}</dashboard>", b64_encode(php_json_encode(&payload).as_bytes())));
        let (app, _) = app_with(&config, None);
        let ours = get_dashboard(&app, Some("root"), &widget_dir());
        assert_eq!(ours["dashboard"], json!({"options": [], "widgets": [{"id": "cpu", "x": 1}], "layouts": {"12": []}}));
        let other = get_dashboard(&app, Some("nobody"), &widget_dir());
        assert_eq!(other["dashboard"], json!({"options": [], "widgets": []}), "a user that is not local gets the defaults, and no privilege keeps any widget");
        let ids: Vec<&str> = other["modules"].as_array().unwrap().iter().filter_map(|module| module["id"].as_str()).collect();
        assert_eq!(ids, ["livelog", "notes"], "only the widgets that need no endpoint");
    }

    #[tokio::test]
    async fn system_time_formats_like_php() {
        assert_eq!(format_uptime(3 * 3600 + 4 * 60 + 5), "03:04:05");
        assert_eq!(format_uptime(86400 + 61), "1 day, 00:01:01");
        assert_eq!(format_uptime(2 * 86400), "2 days, 00:00:00");
        let (socket, seen, thread) = fake_configd(|_| r#"{"kern.boottime":"{ sec = 1794712000, usec = 1 } Sun Nov 15 03:06:40 2026","vm.loadavg":"{ 0.42 0.39 0.33 }"}"#, 1);
        let config = USERS.replace("<hostname>fw</hostname>", "<hostname>fw</hostname></system><revision><time>1794712100.25</time></revision><system>");
        let (app, _) = app_with(&config, Some(socket));
        let body = send(&app, "GET", "/api/diagnostics/system/system_time", "").await;
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["system sysctl values kern.boottime,vm.loadavg"]);
        assert_eq!(body["loadavg"], "0.42, 0.39, 0.33");
        assert!(body["boottime"].as_str().unwrap().ends_with("2026"), "{body}");
        assert!(body["config"].as_str().unwrap().contains("Nov 15"), "{body}");
    }

    #[test]
    fn php_encoding_and_base64_round_trip() {
        assert_eq!(b64_encode(b"Ma"), "TWE=");
        assert_eq!(b64_encode(b"Man"), "TWFu");
        assert_eq!(b64_decode("TWE=").unwrap(), b"Ma");
        assert_eq!(php_json_encode(&json!({"a": "x/y", "b": {}, "c": "\u{20ac}"})), "{\"a\":\"x\\/y\",\"b\":[],\"c\":\"\\u20ac\"}");
        assert_eq!(normalize("get_c_p_u_type"), normalize("getCPUType"));
        assert_eq!(normalize("getcputype"), "getcputype");
    }

    #[tokio::test]
    async fn picture_needs_both_picture_and_filename() {
        let (app, _) = app_with(USERS, None);
        assert_eq!(send(&app, "GET", "/api/core/dashboard/picture", "").await, json!({"result": "failed"}));
        let config = USERS.replace("<hostname>fw</hostname>", "<hostname>fw</hostname><picture>iVBORw0KGgo=</picture><picture_filename>logo.png</picture_filename>");
        let (app, _) = app_with(&config, None);
        assert_eq!(send(&app, "GET", "/api/core/dashboard/picture", "").await, json!({"result": "ok", "mime": "image/png", "picture": "iVBORw0KGgo="}));
    }

    #[test]
    fn feed_items_follow_the_rss_channel() {
        let rss = "<rss version=\"2.0\"><channel><title>x</title><item><title>26.7 released</title><description>d</description><link>https://forum/x</link><pubDate>Tue, 01 Jul 2026</pubDate><guid>g1</guid></item></channel></rss>";
        assert_eq!(feed_items(rss), vec![json!({"title": "26.7 released", "description": "d", "link": "https://forum/x", "pubDate": "Tue, 01 Jul 2026", "guid": "g1"})]);
        assert!(feed_items("").is_empty(), "no answer from the forum is an empty list");
    }

    #[tokio::test]
    async fn interface_names_map_devices_to_descriptions_in_natural_order() {
        let (app, _) = app_with(USERS, None);
        let names = send(&app, "GET", "/api/diagnostics/interface/get_interface_names", "").await;
        assert_eq!(names, json!({"vtnet0": "LAN", "lo0": "Loopback", "vtnet2": "OPT1", "vtnet1": "WAN"}));
        let order: Vec<&str> = match &names {
            Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        assert_eq!(order.len(), 4);
        let mut sorted = [("vtnet1", "WAN".to_string()), ("vtnet0", "LAN".into()), ("vtnet2", "OPT1".into()), ("lo0", "Loopback".into())];
        sorted.sort_by(|a, b| natcase(&a.1, &b.1));
        assert_eq!(sorted.iter().map(|row| row.0).collect::<Vec<_>>(), ["vtnet0", "lo0", "vtnet2", "vtnet1"]);
    }

    #[tokio::test]
    async fn cpu_type_answers_every_router_spelling() {
        let (socket, seen, thread) = fake_configd(|_| r#"{"hw.model":"AMD Ryzen 7 7730U with Radeon Graphics","kern.smp.cpus":"2","kern.smp.cores":"2"}"#, 2);
        let (app, _) = app_with(USERS, Some(socket));
        for path in ["/api/diagnostics/cpu_usage/getcputype", "/api/diagnostics/cpu_usage/getCPUType"] {
            assert_eq!(send(&app, "GET", path, "").await, json!(["AMD Ryzen 7 7730U with Radeon Graphics (2 cores, 2 threads)"]));
        }
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["system sysctl values hw.model,kern.smp.cpus,kern.smp.cores"; 2]);
    }

    #[tokio::test]
    async fn temperatures_read_the_derived_sensors() {
        let (socket, seen, thread) = fake_configd(
            |event| {
                if event == "system sensors" {
                    "dev.cpu.0.temperature\nhw.acpi.thermal.tz0.temperature\n"
                } else {
                    r#"{"dev.cpu.0.temperature":"45.0C","hw.acpi.thermal.tz0.temperature":"27.9C"}"#
                }
            },
            2,
        );
        let (app, _) = app_with(USERS, Some(socket));
        let rows = send(&app, "GET", "/api/diagnostics/system/system_temperature", "").await;
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap()[1], "system sysctl values 'dev.cpu.0.temperature,hw.acpi.thermal.tz0.temperature,'");
        assert_eq!(
            rows,
            json!([
                {"device": "dev.cpu.0.temperature", "device_seq": 0, "temperature": "45.0", "type_translated": "CPU", "type": "cpu"},
                {"device": "hw.acpi.thermal.tz0.temperature", "device_seq": 0, "temperature": "27.9", "type_translated": "Zone", "type": "zone"},
            ])
        );
        let (socket, _, thread) = fake_configd(|_| "", 2);
        let (app, _) = app_with(USERS, Some(socket));
        assert_eq!(send(&app, "GET", "/api/diagnostics/system/system_temperature", "").await, json!([]), "the guest has no sensors");
        thread.join().unwrap();
    }

    #[tokio::test]
    async fn reboot_and_halt_are_detached_posts_and_a_get_sends_nothing() {
        let (socket, seen, thread) = fake_configd(|_| "OK", 2);
        let (app, _) = app_with(USERS, Some(socket));
        assert_eq!(send(&app, "GET", "/api/core/system/reboot", "").await, json!({"status": "failed"}));
        assert_eq!(send(&app, "GET", "/api/core/system/halt", "").await, json!({"status": "failed"}));
        assert_eq!(send(&app, "POST", "/api/core/system/reboot", "{}").await, json!({"status": "ok"}));
        assert_eq!(send(&app, "POST", "/api/core/system/halt", "{}").await, json!({"status": "ok"}));
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["&system reboot", "&system halt"]);
    }

    #[tokio::test]
    async fn streams_copy_configd_server_sent_events() {
        let sample = std::fs::read_to_string(format!("{TESTDATA}/configd/cpu-stream.txt")).unwrap();
        let (socket, seen, thread) = fake_configd(|_| "event: message\ndata: {\"total\":6,\"user\":5,\"nice\":0,\"sys\":1,\"intr\":0,\"idle\":93}\n\n\n", 1);
        let (app, _) = app_with(USERS, Some(socket));
        let response = app
            .clone()
            .router()
            .oneshot(axum::http::Request::builder().uri("/api/diagnostics/cpu_usage/stream").body(axum::body::Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.headers()["content-type"], "text/event-stream");
        assert_eq!(response.headers()["cache-control"], "no-cache");
        let body = String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["system cpu stream '1'"]);
        assert_eq!(body, "event: message\ndata: {\"total\":6,\"user\":5,\"nice\":0,\"sys\":1,\"intr\":0,\"idle\":93}\n\n\n");
        assert!(sample.starts_with("event: message\ndata: {\"total\""), "captured from the guest");

        let (socket, seen, thread) = fake_configd(|_| "", 2);
        let (app, _) = app_with(USERS, Some(socket));
        for uri in ["/api/diagnostics/traffic/stream/2", "/api/diagnostics/firewall/stream_log"] {
            let response = app.clone().router().oneshot(axum::http::Request::builder().uri(uri).body(axum::body::Body::empty()).unwrap()).await.unwrap();
            assert!(response.into_body().collect().await.unwrap().to_bytes().is_empty());
        }
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["interface stream traffic '2'", "filter stream log"]);

        let (socket, seen, thread) = fake_configd(|_| "event: keepalive\ndata:\n\n\n", 1);
        let (app, _) = app_with(USERS, Some(socket));
        let uri = "/api/diagnostics/log/core/system/live?offset=20&searchPhrase=dhcp%20error&severity=Emergency%2CAlert";
        let response = app.clone().router().oneshot(axum::http::Request::builder().uri(uri).body(axum::body::Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.headers()["x-accel-buffering"], "no");
        let body = response.into_body().collect().await.unwrap().to_bytes();
        thread.join().unwrap();
        assert_eq!(body, "event: keepalive\ndata:\n\n\n");
        assert_eq!(seen.lock().unwrap().as_slice(), ["system diag log_live '20' 'dhcp error' 'core' 'system' 'Emergency,Alert'"]);
    }
}
