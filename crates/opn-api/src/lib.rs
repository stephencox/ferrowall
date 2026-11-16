//! Cron settings HTTP API.
//!
//! Paths match the Volt page: `/api/cron/settings/search_jobs` and the
//! get/set/add/del/toggle siblings. `reconfigure` writes `cron restart` to
//! the configd socket and returns ok only when that call succeeds.

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{middleware, Json, Router};
use opn_model::{
    Catalog, Document, Issue, Model, NodeKind, NodeValue,
};

mod accounts;
mod acl;
mod form;
mod areas;
mod configd;
mod diag_live;
mod features;
mod firewall_diag;
mod grid;
mod interfaces_legacy;
mod legacy_settings;
mod password;
mod registry;
mod setup;
use serde_json::{json, Map, Value};
use tower_http::cors::CorsLayer;

#[derive(Clone)]
pub struct App {
    inner: Arc<Inner>,
}

struct Inner {
    config_path: PathBuf,
    model: Model,
    gate: Mutex<()>,
    configd_socket: PathBuf,
    sessions: Mutex<HashMap<String, String>>,
    /// Where sessions outlive a restart, as PHP's session files do.
    session_store: Option<PathBuf>,
    enforce_acl: bool,
    ui_dir: Option<PathBuf>,
}

impl App {
    pub fn new(config_path: PathBuf, model: Model) -> Self {
        Self::with_socket(config_path, model, PathBuf::from("/var/run/configd.socket"))
    }

    pub fn with_socket(config_path: PathBuf, model: Model, configd_socket: PathBuf) -> Self {
        Self::build(config_path, model, configd_socket, false, None)
    }

    /// The replacement process. Writes require a session and `page-all`.
    pub fn enforced(config_path: PathBuf, model: Model, configd_socket: PathBuf, ui_dir: Option<PathBuf>) -> Self {
        Self::build(config_path, model, configd_socket, true, ui_dir)
    }

    fn build(
        config_path: PathBuf,
        model: Model,
        configd_socket: PathBuf,
        enforce_acl: bool,
        ui_dir: Option<PathBuf>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                config_path,
                model,
                gate: Mutex::new(()),
                configd_socket,
                sessions: Mutex::new(HashMap::new()),
                session_store: None,
                enforce_acl,
                ui_dir,
            }),
        }
    }

    /// Keep sessions in `path` (token to user name, mode 0600) so a restart does
    /// not sign everyone out: PHP's file sessions survive a web server restart.
    /// Sessions already in the file are loaded. Call before the app is cloned.
    pub fn persist_sessions(mut self, path: PathBuf) -> Self {
        let loaded = load_sessions(&path);
        if let Some(inner) = Arc::get_mut(&mut self.inner) {
            inner.sessions = Mutex::new(loaded);
            inner.session_store = Some(path);
        }
        self
    }

    /// The API router behind PHP's path normalisation: empty path segments are
    /// dropped before routing (`/api/a/b/c/` is `/api/a/b/c`), so the outer
    /// router only rewrites the URI and hands every request to the inner one.
    pub fn router(self) -> Router {
        Router::new()
            .fallback_service(self.clone().routes())
            .layer(middleware::from_fn_with_state(self, captive_access))
            .layer(middleware::map_request(acl::normalize_api_path))
            .layer(middleware::map_request(form::form_to_json))
            .layer(middleware::from_fn(form::endpoint_not_found))
            .layer(middleware::from_fn(form::escape_for_sessions))
    }

    fn routes(self) -> Router {
        Router::new()
            .route("/api/demo/check", post(demo_check))
            .route("/firewall_rule_lookup.php", get(firewall_rule_lookup))
            .route("/system_general.php", get(system_general))
            .route("/api/core/auth/login", post(auth_login))
            .route("/api/core/auth/logout", post(auth_logout))
            .route("/api/core/auth/session", get(auth_session))
            .route("/api/core/auth/password", post(auth_password))
            .route("/api/open_vpn/export/providers", get(openvpn_providers))
            .route(
                "/api/open_vpn/export/download/{vpnid}",
                get(openvpn_download),
            )
            .route(
                "/api/diagnostics/log/{family}/{scope}/clear",
                post(log_clear),
            )
            .route(
                "/api/core/backup/download/{host}/{backup}",
                get(backup_download),
            )
            .route(
                "/api/diagnostics/firewall/del_state/{stateid}/{creatorid}",
                post(firewall_del_state),
            )
            .route(
                "/api/diagnostics/systemhealth/get_system_health/{rrd}/{detail}",
                post(system_health_post).get(system_health_get),
            )
            .route(
                "/api/{module}/{controller}/{action}",
                post(api_post).get(api_get),
            )
            .route(
                "/api/{module}/{controller}/{action}/{uuid}",
                post(api_post_uuid).get(api_get_uuid),
            )
            .route(
                "/api/{module}/{controller}/{action}/{first}/{second}",
                post(area_post_deep).get(area_get_deep),
            )
            .route(
                "/api/{module}/{controller}/{action}/{first}/{second}/{third}",
                post(area_post_deeper).get(area_get_deeper),
            )
            .route(
                "/api/{module}/{controller}/{action}/{first}/{second}/{third}/{*rest}",
                post(area_post_deepest).get(area_get_deepest),
            )
            .route(
                "/api/unbound/settings/search_host_override",
                post(unbound_search),
            )
            .route("/api/unbound/settings/add_host_override", post(unbound_add))
            .route(
                "/api/unbound/settings/set_host_override/{uuid}",
                post(unbound_set),
            )
            .route(
                "/api/unbound/settings/del_host_override/{uuid}",
                post(unbound_del),
            )
            .route(
                "/api/syslog/settings/search_destination",
                post(syslog_search),
            )
            .route("/api/syslog/settings/add_destination", post(syslog_add))
            .route(
                "/api/syslog/settings/set_destination/{uuid}",
                post(syslog_set),
            )
            .route(
                "/api/syslog/settings/del_destination/{uuid}",
                post(syslog_del),
            )
            .layer(middleware::from_fn_with_state(self.clone(), require_session))
            .layer(CorsLayer::permissive())
            .fallback(ui_fallback)
            .with_state(self)
    }
}

tokio::task_local! {
    /// The user signed in with the bearer token of the request being answered.
    static SESSION_USER: Option<String>;
    /// The client address of the request being answered (`$_SERVER['REMOTE_ADDR']`).
    static CLIENT_ADDR: Option<std::net::IpAddr>;
    /// The path and query the client asked for (`$_SERVER['REQUEST_URI']`).
    static REQUEST_URI: Option<String>;
}

/// The client address of the request being answered.
pub(crate) fn client_addr() -> Option<std::net::IpAddr> {
    CLIENT_ADDR.try_with(|addr| *addr).ok().flatten()
}

/// A config revision's `<username>`, as `Config::updateRevision()` and
/// `write_config()` build it: the session user, else `(whoami)`, then
/// `@REMOTE_ADDR` when there is a client.
pub(crate) fn revision_username() -> String {
    let user = session_user().unwrap_or_else(|| "(root)".into());
    match client_addr() {
        Some(addr) if !user.contains('@') => format!("{user}@{addr}"),
        _ => user,
    }
}

/// The signed-in user of the current request, as PHP's `getUserName()`.
pub(crate) fn session_user() -> Option<String> {
    SESSION_USER.try_with(Clone::clone).ok().flatten()
}

/// Name of the cookie that carries the session token for requests a browser
/// makes without our `Authorization` header (EventSource streams, downloads).
const SESSION_COOKIE: &str = "opn_session";

async fn require_session(State(app): State<App>, request: Request<axum::body::Body>, next: Next) -> Response {
    let user = session_token(&request).and_then(|token| app.inner.sessions.lock().expect("sessions").get(&token).cloned());
    let client = request.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|info| info.0.ip());
    let uri = request
        .extensions()
        .get::<acl::RawUri>()
        .map(|raw| raw.0.clone())
        .or_else(|| request.uri().path_and_query().map(|value| value.as_str().to_string()));
    let scoped = SESSION_USER.scope(user, check_session(app, request, next));
    REQUEST_URI.scope(uri, CLIENT_ADDR.scope(client, scoped)).await
}

/// The bearer token, or for GET/HEAD the session cookie. Writes need the
/// header, which a cross-site page cannot set (PHP checks a CSRF token there).
fn session_token(request: &Request<axum::body::Body>) -> Option<String> {
    if let Some(token) = bearer(request.headers()) {
        return Some(token.to_string());
    }
    if request.method() != Method::GET && request.method() != Method::HEAD {
        return None;
    }
    request
        .headers()
        .get_all("cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, value)| *name == SESSION_COOKIE && !value.is_empty())
        .map(|(_, value)| value.to_string())
}

/// `ApiControllerBase::beforeExecuteRoute` for session clients: every API
/// request (GET or POST) needs a signed-in user for whom the request URI is
/// accessible (`ACL::isPageAccessible`). Writes by `user-config-readonly`
/// users are refused when the config is stored (`throwReadOnly`).
async fn check_session(app: App, request: Request<axum::body::Body>, next: Next) -> Response {
    let path = request.uri().path().to_string();
    // The API and the few legacy `.php` endpoints this server answers itself.
    if !app.inner.enforce_acl || !(path.starts_with("/api/") || path.ends_with(".php")) {
        return next.run(request).await;
    }
    if path == "/api/core/auth/login" || path == "/api/core/auth/logout" || path == "/api/core/auth/session" || path == "/api/demo/check" {
        return next.run(request).await;
    }
    let token = session_token(&request);
    let username = token.and_then(|token| app.inner.sessions.lock().expect("sessions").get(&token).cloned());
    let Some(username) = username else {
        // A legacy page without a session: PHP answers with its login form and carries on to
        // the page afterwards; here the page's route opens the login screen, then the page.
        if path.ends_with(".php") && request.method() == axum::http::Method::GET {
            let target = request.uri().path_and_query().map(|value| value.as_str().to_string()).unwrap_or_else(|| path.clone());
            return axum::response::Redirect::to(&format!("/#{target}")).into_response();
        }
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"result": "failed", "status": "failed", "status_msg": "authentication required"})),
        )
            .into_response();
    };
    let url = request
        .extensions()
        .get::<acl::RawUri>()
        .map(|raw| raw.0.clone())
        .unwrap_or_else(|| request.uri().path_and_query().map(|value| value.as_str().to_string()).unwrap_or(path));
    let remote = request
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|info| info.0.ip());
    if !user_may_access(&app, &username, &url, remote) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"result": "failed", "status": "failed", "status_msg": "privilege denied"})),
        )
            .into_response();
    }
    next.run(request).await
}

/// `/api/captiveportal/access/<action>[/<zoneid>]`: the captive portal client
/// API. `AccessController::beforeExecuteRoute` replaces the API session
/// check and sets its own CORS headers (OPTIONS answers `[]`), so these
/// requests are answered before the session and CORS layers.
async fn captive_access(State(app): State<App>, request: Request<axum::body::Body>, next: Next) -> Response {
    let path = request.uri().path().to_string();
    let rest = path.strip_prefix("/api/captiveportal/access/").or_else(|| path.strip_prefix("/api/captive_portal/access/"));
    match rest.and_then(|rest| rest.split('/').next()).filter(|action| !action.is_empty()) {
        Some(action) => captive_access_request(app, action, request).await,
        None => next.run(request).await,
    }
}

async fn captive_access_request(app: App, action: &str, request: Request<axum::body::Body>) -> Response {
    let client = request.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|info| info.0.ip());
    let (parts, body) = request.into_parts();
    let bytes = axum::body::to_bytes(body, 1 << 20).await.unwrap_or_default();
    let body: Option<Value> = serde_json::from_slice(&bytes).ok();
    let access = areas::Access { method: &parts.method, headers: &parts.headers, client, body: body.as_ref() };
    areas::captive_access(&app, action, &access).await
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .filter(|token| !token.is_empty())
}

fn user_may_access(app: &App, username: &str, url: &str, remote: Option<std::net::IpAddr>) -> bool {
    let document = {
        let _guard = app.inner.gate.lock().expect("lock");
        match load_config(app) {
            Ok(document) => document,
            Err(_) => return false,
        }
    };
    acl::is_page_accessible(&document, &models_root(), username, url, remote)
}

async fn firewall_rule_lookup(State(app): State<App>, uri: axum::http::Uri) -> Response {
    let rid = uri
        .query()
        .and_then(|query| query.split('&').find_map(|pair| pair.strip_prefix("rid=").map(str::to_string)))
        .map(|value| percent_decode(&value))
        .unwrap_or_default();
    areas::firewall::rule_lookup(&app, &rid).await
}

/// `system_general.php`: `?getpic=<non-empty>` is the dashboard picture itself;
/// the page is the React one, so anything else opens it there.
async fn system_general(State(app): State<App>, uri: axum::http::Uri) -> Response {
    let query = uri.query().unwrap_or("");
    let getpic = query.split('&').filter_map(|pair| pair.strip_prefix("getpic=")).any(|value| !value.is_empty() && value != "0");
    if getpic {
        return areas::general_picture(&app);
    }
    let target = if query.is_empty() { "/#/system_general.php".to_string() } else { format!("/#/system_general.php?{query}") };
    axum::response::Redirect::to(&target).into_response()
}

/// `application/x-www-form-urlencoded` value decoding (`+` is a space).
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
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

async fn ui_fallback(State(app): State<App>, uri: axum::http::Uri) -> Response {
    let Some(dir) = app.inner.ui_dir.clone() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let rel = uri.path().trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    if rel.contains("..") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = dir.join(rel);
    let path = if path.is_dir() { path.join("index.html") } else { path };
    match std::fs::read(&path) {
        Ok(bytes) => {
            let kind = if path.extension().and_then(|ext| ext.to_str()) == Some("js") {
                "text/javascript"
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("css") {
                "text/css"
            } else {
                "text/html; charset=utf-8"
            };
            ([(axum::http::header::CONTENT_TYPE, kind)], bytes).into_response()
        }
        Err(_) => {
            let index = dir.join("index.html");
            match std::fs::read(index) {
                Ok(bytes) => (
                    [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
                    bytes,
                )
                    .into_response(),
                Err(_) => StatusCode::NOT_FOUND.into_response(),
            }
        }
    }
}

fn fixture_file(name: &str) -> Option<Value> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../fixtures/status/{name}.json"));
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn fixture_status(module: &str, controller: &str, action: &str) -> Option<Value> {
    let name = match (module, controller, action) {
        ("core", "dashboard", "get_dashboard") | ("core", "dashboard", "get_defaults") => "dashboard",
        ("core", "firmware", "license") => "license",
        ("diagnostics", "system", "system_information") => "system-info",
        ("diagnostics", "firewall", "log") => "firewall-log",
        ("diagnostics", "firewall", "pf_statistics") => "firewall-stats",
        ("i_psec", "sessions", "search_phase1") | ("ipsec", "sessions", "search_phase1") => "ipsec-phase1",
        ("i_psec", "sad", "search") | ("ipsec", "sad", "search") => "ipsec-sad",
        ("i_psec", "spd", "search") | ("ipsec", "spd", "search") => "ipsec-spd",
        ("i_psec", "leases", "search") | ("ipsec", "leases", "search") => "ipsec-leases",
        ("open_vpn", "service", "search_sessions") | ("openvpn", "service", "search_sessions") => {
            "openvpn-sessions"
        }
        ("unbound", "overview", "totals") => "unbound-overview",
        _ => return None,
    };
    fixture_file(name)
}

fn probe_set(model_rel: &str, key: &str, body: Option<&Value>, fixture: &str) -> Json<Value> {
    let model = match load_feature(model_rel) {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let document = match Document::parse("<opnsense/>") {
        Ok(document) => document,
        Err(err) => return Json(json!({"result": "failed", "errorMessage": err.to_string()})),
    };
    let mut bound = model.bind(&document);
    let Some(NodeKind::Container { children: schema }) = model
        .items
        .iter()
        .find(|node| node.name == "settings")
        .map(|node| node.kind.clone())
    else {
        return Json(json!({"result": "failed", "errorMessage": "settings missing"}));
    };
    let posted = body
        .and_then(|value| value.get(key))
        .and_then(|value| value.get("settings").or(Some(value)))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let Some((_, node)) = bound.nodes.iter_mut().find(|(name, _)| name == "settings") else {
        return Json(json!({"result": "failed", "errorMessage": "settings missing"}));
    };
    let NodeValue::Container(nodes) = node else {
        return Json(json!({"result": "failed", "errorMessage": "settings missing"}));
    };
    if let Err(message) = Model::apply_map(&schema, nodes, &posted) {
        return Json(json!({"result": "failed", "errorMessage": message}));
    }
    let issues = model.validate(&bound);
    if !issues.is_empty() {
        let mut validations = Map::new();
        for issue in issues {
            validations.insert(issue.reference, Value::String(issue.message));
        }
        return Json(json!({"result": "failed", "validations": validations}));
    }
    let Some(mut value) = fixture_file(fixture) else {
        return Json(json!({"result": "failed", "errorMessage": "fixture missing"}));
    };
    if let Some(obj) = value.as_object_mut() {
        obj.insert("result".into(), Value::String("ok".into()));
    }
    Json(value)
}

struct ApplySpec {
    event: &'static str,
    pf: bool,
}

fn apply_spec(module: &str, controller: &str, action: &str) -> Option<ApplySpec> {
    let event = match (module, controller, action) {
        ("firewall", "alias", "reconfigure")
        | ("firewall", "filter", "reconfigure")
        | ("firewall", "filter_base", "reconfigure")
        | ("firewall", "group", "reconfigure") => "filter reload skip_alias",
        ("unbound", "service", "reconfigure_general") => "template reload OPNsense/Unbound/*",
        ("wireguard", "service", "reconfigure") => "template reload OPNsense/Wireguard",
        ("syslog", "service", "reconfigure") => "template reload OPNsense/Syslog",
        ("traffic_shaper", "service", "reconfigure") => "shaper reload",
        ("kea", "service", "reconfigure") => "kea reload",
        ("dnsmasq", "service", "reconfigure") => "dnsmasq reload",
        ("monit", "service", "reconfigure") => "template reload OPNsense/Monit",
        ("hostdiscovery", "service", "reconfigure") => "template reload OPNsense/Hostdiscovery",
        ("dhc_relay", "service", "reconfigure") => "dhcrelay configure",
        ("radvd", "service", "reconfigure") => "radvd configure",
        ("ids", "service", "reconfigure") => "ids reload",
        ("open_vpn", "service", "reconfigure") | ("openvpn", "service", "reconfigure") => {
            "openvpn configure"
        }
        ("ipsec", "service", "reconfigure") => "ipsec reload",
        ("routing", "settings", "reconfigure") | ("routes", "routes", "reconfigure") => {
            "interface routes configure"
        }
        ("interfaces", "vlan_settings", "reconfigure") => "interface vlan configure",
        ("interfaces", "vip_settings", "reconfigure") => "interface vip configure",
        ("core", "hasync", "reconfigure") => "interface pfsync configure",
        _ => return None,
    };
    Some(ApplySpec {
        event,
        pf: event.starts_with("filter reload"),
    })
}

fn render_apply(document: &Document, spec: &ApplySpec) -> String {
    if spec.pf {
        return render_pf(document);
    }
    let body = document.to_xml().unwrap_or_default();
    format!("# {}\n{body}", spec.event)
}

fn render_pf(document: &Document) -> String {
    let hostname = document
        .root
        .child("system")
        .and_then(|system| system.child("hostname"))
        .map(|node| node.text())
        .unwrap_or_default();
    let mut out = format!("# pf rules\n# hostname {hostname}\n");
    let Ok(model) = load_feature("OPNsense/Firewall/Filter.xml") else {
        return out;
    };
    let bound = model.bind(document);
    let Ok(rules) = model.array(&bound, "rules.rule") else {
        return out;
    };
    for rule in rules {
        let field = |name: &str| {
            rule.children
                .iter()
                .find(|(key, _)| key == name)
                .and_then(|(_, value)| match value {
                    NodeValue::Leaf(text) => Some(text.as_str()),
                    _ => None,
                })
                .unwrap_or("")
        };
        if field("enabled") == "0" {
            continue;
        }
        let action = if field("action").is_empty() { "pass" } else { field("action") };
        let interface = if field("interface").is_empty() { "any" } else { field("interface") };
        let protocol = if field("protocol").is_empty() { "any" } else { field("protocol") };
        let source = if field("source_net").is_empty() { "any" } else { field("source_net") };
        let destination = if field("destination_net").is_empty() {
            "any"
        } else {
            field("destination_net")
        };
        let port = field("destination_port");
        let port = if port.is_empty() { String::new() } else { format!(" port {port}") };
        out.push_str(&format!(
            "{action} in on {interface} proto {protocol} from {source} to {destination}{port} # {}\n",
            field("description")
        ));
    }
    out
}

fn recorded_log(family: &str, scope: &str) -> Value {
    fixture_file(&format!("log-{family}-{scope}")).unwrap_or_else(|| {
        json!({"rows": [], "rowCount": 0, "total": 0, "current": 1})
    })
}

fn power_event(module: &str, controller: &str, action: &str) -> Option<&'static str> {
    match (module, controller, action) {
        ("core", "system", "reboot") => Some("system reboot"),
        ("core", "system", "halt") => Some("system halt"),
        ("core", "firmware", "poweroff") => Some("firmware poweroff"),
        _ => None,
    }
}

fn lookup_action(module: &str, controller: &str, action: &str) -> Option<&'static registry::Action> {
    registry::ACTIONS.iter().find(|entry| {
        entry.module == module && entry.controller == controller && entry.action == action
    })
}

/// GET `/api/diagnostics/systemhealth/get_system_health/{rrd}/{detail}`.
async fn system_health_get(
    State(app): State<App>,
    Path((rrd, detail)): Path<(String, String)>,
    uri: axum::http::Uri,
) -> Response {
    system_health_args(&app, true, &rrd, &detail, &uri).await
}

async fn system_health_post(
    State(app): State<App>,
    Path((rrd, detail)): Path<(String, String)>,
    uri: axum::http::Uri,
) -> Response {
    system_health_args(&app, false, &rrd, &detail, &uri).await
}

async fn system_health_args(app: &App, is_get: bool, rrd: &str, detail: &str, uri: &axum::http::Uri) -> Response {
    let args = [rrd, detail];
    match diag_live::answer(app, is_get, "diagnostics", "systemhealth", "get_system_health", &args, uri).await {
        Some(response) => response,
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Diagnostics reads that configd answers (`diag_live`) come first; the
/// rest is `api_post_json`.
async fn api_post(
    State(app): State<App>,
    Path(path): Path<(String, String, String)>,
    uri: axum::http::Uri,
    body: Option<Json<Value>>,
) -> Response {
    let (module, controller, action) = &path;
    let request = areas::Request { is_get: false, module, controller, action, args: &[], uri: &uri, body: body.as_ref().map(|json| &json.0) };
    if let Some(response) = areas::answer(&app, &request).await {
        return response;
    }
    if let Some(response) = diag_live::answer(&app, false, module, controller, action, &[], &uri).await {
        return response;
    }
    api_post_json(State(app), Path(path), body).await.into_response()
}

async fn api_post_json(
    State(app): State<App>,
    Path((module, controller, action)): Path<(String, String, String)>,
    body: Option<Json<Value>>,
) -> Json<Value> {
    let posted = body.map(|json| json.0);
    if let Some(event) = power_event(&module, &controller, &action) {
        return Json(match configd::run(&app.inner.configd_socket, event).await {
            Ok(_) => json!({"status": "ok"}),
            Err(message) => json!({"status": "failed", "status_msg": message}),
        });
    }
    if let Some(response) = probe_post(&module, &controller, &action, posted.as_ref()) {
        return response;
    }
    if module == "traffic_shaper" && controller == "service" && action == "statistics" {
        return Json(json!({"status": "failed"}));
    }
    if module == "monit" && controller == "settings" && action == "get_general" {
        return monit_general(&app);
    }
    if module == "ids" && controller == "service" && action == "query_alerts" {
        return Json(fixture_file("ids-alerts").unwrap_or_else(|| json!([])));
    }
    if action == "get" || action == "set" {
        if let Some(spec) = container_spec(&module, &controller) {
            if action == "set" {
                return container_set(&app, &spec, posted.as_ref()).await;
            }
            return Json(json!({}));
        }
    }
    if let Some(body) = fixture_status(&module, &controller, &action) {
        return Json(body);
    }
    if let Some(response) = gap_post(&app, &module, &controller, &action, None, posted.as_ref()).await {
        return response;
    }
    if let Some(spec) = apply_spec(&module, &controller, &action) {
        return apply_now(&app, &spec).await;
    }
    api_call(&app, &module, &controller, &action, None, posted).await
}

async fn gap_post(
    app: &App,
    module: &str,
    controller: &str,
    action: &str,
    uuid: Option<&str>,
    body: Option<&Value>,
) -> Option<Json<Value>> {
    let response = match (module, controller, action) {
        ("firewall", "alias", "import") => alias_import(app, body),
        ("firewall", "alias", "update") => {
            return Some(dispatch_events(app, features::alias::update_action(uuid.unwrap_or(""))).await)
        }
        ("firewall", "alias_util", "add") => {
            return Some(alias_table_add(app, uuid.unwrap_or(""), body).await)
        }
        ("firewall", "alias_util", "flush") => {
            return Some(dispatch_events(app, features::alias::table_flush(uuid.unwrap_or(""))).await)
        }
        ("firewall", "alias_util", "delete") => {
            return Some(alias_table_delete(app, uuid.unwrap_or(""), body).await)
        }
        ("firewall", "alias_util", "list") => firewall_diag::alias_table(app, uuid.unwrap_or("")),
        ("firewall", "alias_util", "aliases") => firewall_diag::alias_tables(),
        ("firewall", "alias_util", "find_references") => firewall_diag::find_references(body),
        ("diagnostics", "firewall", "query_states") => firewall_diag::query_states(app, body),
        ("diagnostics", "firewall", "query_pf_top") => firewall_diag::query_pf_top(body),
        ("diagnostics", "firewall", "query_pf_top_summary") => firewall_diag::query_pf_top_summary(body),
        ("diagnostics", "firewall", "flush_states") => {
            return Some(firewall_diag::run_event(app, "filter flush states", json!({"result": "ok"})).await)
        }
        ("diagnostics", "firewall", "flush_sources") => {
            return Some(firewall_diag::run_event(app, "filter flush sources", json!({"result": "ok"})).await)
        }
        ("diagnostics", "firewall", "flush_pf_top_cache") => {
            return Some(firewall_diag::run_event(app, "!filter diag top", json!({"status": "ok"})).await)
        }
        ("diagnostics", "firewall", "kill_states") => {
            let Ok(event) = firewall_diag::kill_states_event(body) else {
                return Some(Json(json!({"result": "failed"})));
            };
            return Some(firewall_diag::run_event(app, &event, json!({"result": "ok", "event": event})).await);
        }
        ("interfaces", "assignment", "set_item") => interfaces_legacy::assignment_set(app, uuid.unwrap_or(""), body),
        ("interfaces", "settings", "reconfigure") => {
            return Some(interfaces_legacy::settings_reconfigure(app).await)
        }
        ("interfaces", "ppp_settings", "search_item") => interfaces_legacy::ppp_search(app),
        ("interfaces", "ppp_settings", "add_item") => interfaces_legacy::ppp_add(app, body),
        ("interfaces", "ppp_settings", "del_item") => interfaces_legacy::ppp_del(app, uuid.unwrap_or("")),
        ("interfaces", "ppp_settings", "reconfigure") => {
            return Some(interfaces_legacy::ppp_reconfigure(app, uuid.unwrap_or("")).await)
        }
        ("unbound", "settings", "search_forward") => {
            feature_read(app, "OPNsense/Unbound/Unbound.xml", features::unbound::search_forward)
        }
        ("unbound", "settings", "add_forward") => feature_write(
            app,
            "OPNsense/Unbound/Unbound.xml",
            features::unbound::add_forward,
            body.cloned().unwrap_or_else(|| json!({})),
        ),
        ("unbound", "settings", "set_forward") => feature_set(
            app,
            "OPNsense/Unbound/Unbound.xml",
            features::unbound::set_forward,
            uuid.unwrap_or(""),
            body.cloned().unwrap_or_else(|| json!({})),
        ),
        ("unbound", "settings", "search_dot") => {
            feature_read(app, "OPNsense/Unbound/Unbound.xml", features::unbound::search_dot)
        }
        ("unbound", "settings", "add_dot") => feature_write(
            app,
            "OPNsense/Unbound/Unbound.xml",
            features::unbound::add_dot,
            body.cloned().unwrap_or_else(|| json!({})),
        ),
        ("unbound", "settings", "set_dot") => feature_set(
            app,
            "OPNsense/Unbound/Unbound.xml",
            features::unbound::set_dot,
            uuid.unwrap_or(""),
            body.cloned().unwrap_or_else(|| json!({})),
        ),
        ("unbound", "settings", "del_dot") => feature_delete(
            app,
            "OPNsense/Unbound/Unbound.xml",
            features::unbound::del_dot,
            uuid.unwrap_or(""),
        ),
        ("unbound", "settings", "toggle_dot") => feature_toggle(
            app,
            "OPNsense/Unbound/Unbound.xml",
            features::unbound::toggle_dot,
            uuid.unwrap_or(""),
        ),
        ("unbound", "settings", "search_dnsbl") => {
            feature_read(app, "OPNsense/Unbound/Unbound.xml", features::unbound::search_dnsbl)
        }
        ("unbound", "settings", "add_dnsbl") => feature_write(
            app,
            "OPNsense/Unbound/Unbound.xml",
            features::unbound::add_dnsbl,
            body.cloned().unwrap_or_else(|| json!({})),
        ),
        ("unbound", "service", "reconfigure_general") => return Some(unbound_reconfigure_general(app).await),
        ("unbound", "service", "dnsbl") => {
            return Some(service_apply(
                app,
                "unbound-dnsbl.txt",
                unbound_text(app),
                &[features::unbound::RECONFIGURE_EVENT, "unbound dnsbl"],
            ).await)
        }
        ("syslog", "service", "reconfigure") => {
            return Some(service_apply(
                app,
                "syslog-reload.txt",
                syslog_text(app),
                &["template reload OPNsense/Syslog", "syslog reload"],
            ).await)
        }
        ("core", "tunables", "reconfigure") => {
            return Some(service_apply(
                app,
                "tunables-restart.txt",
                tunables_text(app),
                &["service restart login", "service restart sysctl"],
            ).await)
        }
        ("core", "system", "general") => system_general_set(app, body).await,
        ("firewall", "schedule", "search_schedule") => schedule_search(app),
        ("firewall", "schedule", "add_schedule") => schedule_add(app, body),
        ("firewall", "schedule", "del_schedule") => schedule_del(app, uuid.unwrap_or("")),
        ("firewall", "schedule", "reconfigure") => {
            return Some(service_apply(
                app,
                "firewall-schedule.txt",
                schedule_text(app),
                &["filter reload"],
            ).await)
        }
        ("hostdiscovery", "service", "search") => hostwatch_search(app),
        ("core", "system", "administration") => legacy_settings::administration_set(app, body).await,
        ("core", "system", "miscellaneous") => legacy_settings::miscellaneous_set(app, body).await,
        ("ntpd", "settings", "general") => legacy_settings::ntp_general_set(app, body).await,
        ("ntpd", "settings", "gps") => legacy_settings::ntp_gps_set(app, body).await,
        ("ntpd", "settings", "pps") => legacy_settings::ntp_pps_set(app, body).await,
        ("opendns", "settings", "general") => legacy_settings::opendns_set(app, body).await,
        ("auth", "user", "add_api_key") => accounts::add_api_key(app, uuid.unwrap_or("")),
        ("auth", "user", "search_api_key") => accounts::search_api_keys(app),
        ("auth", "user", "del_api_key") => accounts::del_api_key(app, uuid.unwrap_or("")),
        ("auth", "server", "add") => accounts::auth_server_add(app, body),
        ("auth", "server", "search") => accounts::auth_server_search(app),
        ("auth", "server", "del") => accounts::auth_server_del(app, uuid.unwrap_or("")),
        ("auth", "server", "test") => accounts::auth_server_test(app, body),
        ("core", "backup", "delete_backup") => accounts::backup_delete(app, uuid.unwrap_or("")),
        ("core", "backup", "revert_backup") => accounts::backup_revert(app, uuid.unwrap_or("")),
        ("core", "firmware", "set") => return Some(accounts::firmware_set(app, body).await),
        ("core", "firmware", "upgrade") => return Some(accounts::firmware_upgrade(app).await),
        ("core", "defaults", "factory_defaults") => return Some(setup::factory_defaults(app).await),
        ("core", "defaults", "reset") => setup::reset_sections(app, body),
        ("core", "initial_setup", "configure") => return Some(setup::wizard_configure(app, body).await),
        ("core", "snapshots", "search") => setup::snapshots_search(app),
        ("core", "snapshots", "add") => return Some(setup::snapshots_add(app, body).await),
        ("core", "snapshots", "del") => return Some(setup::snapshots_del(app, uuid.unwrap_or("")).await),
        ("trust", "settings", "reconfigure") => return Some(setup::trust_reconfigure(app).await),
        ("trust", "cert", "add") => return Some(setup::trust_cert_add(app, body).await),
        ("trust", "ca", "add") => return Some(setup::trust_ca_add(app, body).await),
        ("trust", "crl", "search") => setup::crl_search(app),
        ("trust", "crl", "set") => setup::crl_set(app, uuid.unwrap_or(""), body),
        ("interfaces", "assignment", "search_item") => setup::assignment_search(app),
        ("interfaces", "assignment", "add_item") => setup::assignment_add(app, body),
        ("interfaces", "assignment", "del_item") => setup::assignment_del(app, uuid.unwrap_or("")),
        ("interfaces", "assignment", "reconfigure") => {
            return Some(setup::assignment_reconfigure(app).await)
        }
        ("firewall", "settings", "reconfigure") => {
            return Some(setup::firewall_settings_reconfigure(app).await)
        }
        ("wireguard", "client", "add_client") => feature_write(
            app,
            "OPNsense/Wireguard/Client.xml",
            features::wireguard::add_client,
            body.cloned().unwrap_or_else(|| json!({})),
        ),
        ("wireguard", "client", "search_client") => {
            feature_read(app, "OPNsense/Wireguard/Client.xml", features::wireguard::search_client)
        }
        ("wireguard", "client", "del_client") => feature_delete(
            app,
            "OPNsense/Wireguard/Client.xml",
            features::wireguard::del_client,
            uuid.unwrap_or(""),
        ),
        ("wireguard", "client", "get_client_builder") | ("wireguard", "client", "add_client_builder") => {
            Json(features::wireguard::client_builder(body.unwrap_or(&json!({}))))
        }
        ("unbound", "settings", "search_acl") => {
            feature_read(app, "OPNsense/Unbound/Unbound.xml", features::unbound::search_acl)
        }
        ("unbound", "settings", "add_acl") => feature_write(
            app,
            "OPNsense/Unbound/Unbound.xml",
            features::unbound::add_acl,
            body.cloned().unwrap_or_else(|| json!({})),
        ),
        ("syslog", "settings", "toggle_destination") => feature_toggle(
            app,
            "OPNsense/Syslog/Syslog.xml",
            features::syslog::toggle,
            uuid.unwrap_or(""),
        ),
        ("wireguard", "service", "reconfigure") => {
            return Some(service_apply(
                app,
                "wireguard-configure.txt",
                wireguard_text(app),
                &["template reload OPNsense/Wireguard", "wireguard configure"],
            ).await)
        }
        _ => return None,
    };
    Some(response)
}

fn probe_post(module: &str, controller: &str, action: &str, body: Option<&Value>) -> Option<Json<Value>> {
    if action != "set" {
        return None;
    }
    let (model, key, fixture) = match (module, controller) {
        ("diagnostics", "ping") => ("OPNsense/Diagnostics/Ping.xml", "ping", "ping-result"),
        ("diagnostics", "traceroute") => ("OPNsense/Diagnostics/Traceroute.xml", "traceroute", "traceroute"),
        ("diagnostics", "dns_diagnostics") => ("OPNsense/Diagnostics/DnsDiagnostics.xml", "dns", "dns"),
        ("diagnostics", "portprobe") => ("OPNsense/Diagnostics/Portprobe.xml", "portprobe", "portprobe"),
        ("diagnostics", "packet_capture") => {
            ("OPNsense/Diagnostics/PacketCapture.xml", "packetcapture", "capture")
        }
        _ => return None,
    };
    Some(probe_set(model, key, body, fixture))
}

/// Product info from the guest configd. A missing socket or a non-JSON reply
/// falls through to the recorded fixture so unit tests still have a body.
fn default_dashboard() -> Json<Value> {
    Json(json!({
        "modules": [
            {"id": "systeminformation"},
            {"id": "cpu"},
            {"id": "interfaces"},
            {"id": "interfacestatistics"},
            {"id": "services"},
            {"id": "traffic"},
            {"id": "gateways"},
            {"id": "firewall"}
        ],
        "dashboard": {
            "widgets": [
                {"id": "systeminformation"},
                {"id": "cpu"},
                {"id": "interfaces"}
            ]
        }
    }))
}

async fn guest_system_information(app: &App) -> Option<Json<Value>> {
    let product_body = configd::run(&app.inner.configd_socket, "firmware product").await.ok()?;
    let product: Value = serde_json::from_str(product_body.trim()).ok()?;
    let name = product.get("product_name")?.as_str()?.to_string();
    let version = product.get("product_version")?.as_str()?.to_string();
    let arch = product.get("product_arch").and_then(Value::as_str).unwrap_or("");
    let openssl = configd::run(&app.inner.configd_socket, "system openssl version")
        .await
        .unwrap_or_default();
    let (hostname, domain) = {
        let _guard = app.inner.gate.lock().expect("lock");
        let Ok(document) = load_config(app) else {
            return None;
        };
        let system = document.root.child("system");
        let text = |key: &str| {
            system
                .and_then(|node| node.child(key))
                .map(|node| node.text())
                .unwrap_or_default()
        };
        (text("hostname"), text("domain"))
    };
    let fqdn = if domain.is_empty() {
        hostname
    } else {
        format!("{hostname}.{domain}")
    };
    let mut versions = vec![format!("{name} {version}-{arch}")];
    if let Some(uname) = live_uname() {
        versions.push(uname);
    }
    let openssl = openssl.trim();
    if !openssl.is_empty() {
        versions.push(openssl.to_string());
    }
    Some(Json(json!({
        "name": fqdn,
        "versions": versions,
        "updates": "Click to check for updates.",
        "interfaces": live_interfaces()
    })))
}

async fn guest_system_time(app: &App) -> Option<Json<Value>> {
    let body = configd::run(
        &app.inner.configd_socket,
        "system sysctl values kern.boottime,vm.loadavg",
    )
    .await
    .ok()?;
    let parsed: Value = serde_json::from_str(body.trim()).ok()?;
    let boot = parsed.get("kern.boottime").and_then(Value::as_str).unwrap_or("");
    let sec = boot
        .split("sec = ")
        .nth(1)
        .and_then(|rest| rest.split([',', ' ']).next())
        .and_then(|value| value.parse::<u64>().ok())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(sec);
    let uptime = format_uptime(now.saturating_sub(sec));
    let load = parsed
        .get("vm.loadavg")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim_matches(|c| c == '{' || c == '}' || c == ' ')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(", ");
    Some(Json(json!({
        "uptime": uptime,
        "datetime": guest_date(),
        "loadavg": load,
        "boottime": boot
    })))
}

fn format_uptime(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    format!("{days} days {hours} hours {minutes} minutes")
}

fn guest_date() -> String {
    if !std::path::Path::new("/usr/local/etc/inc/system.inc").is_file() {
        return String::new();
    }
    std::process::Command::new("date")
        .arg("+%a %b %e %H:%M:%S %Z %Y")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_string())
        .unwrap_or_default()
}

fn live_uname() -> Option<String> {
    if !std::path::Path::new("/usr/local/etc/inc/system.inc").is_file() {
        return None;
    }
    let output = std::process::Command::new("uname").args(["-s", "-r"]).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn live_interfaces() -> Vec<Value> {
    if !std::path::Path::new("/usr/local/etc/inc/system.inc").is_file() {
        return Vec::new();
    }
    let Ok(output) = std::process::Command::new("/sbin/ifconfig").arg("-a").output() else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut rows = Vec::new();
    let mut name = String::new();
    let mut address = String::new();
    let mut status = String::new();
    let push = |rows: &mut Vec<Value>, name: &mut String, address: &mut String, status: &mut String| {
        if !name.is_empty() && name != "lo0" {
            rows.push(json!({
                "name": name.clone(),
                "address": address.clone(),
                "status": status.clone()
            }));
        }
        name.clear();
        address.clear();
        status.clear();
    };
    for line in text.lines() {
        if !line.starts_with([' ', '\t']) && line.contains(':') {
            push(&mut rows, &mut name, &mut address, &mut status);
            name = line.split(':').next().unwrap_or("").to_string();
        } else if let Some(rest) = line.trim().strip_prefix("inet ") {
            address = rest.split_whitespace().next().unwrap_or("").to_string();
        } else if let Some(rest) = line.trim().strip_prefix("status:") {
            status = rest.trim().to_string();
        }
    }
    push(&mut rows, &mut name, &mut address, &mut status);
    rows
}

async fn guest_firmware_product(app: &App) -> Option<Json<Value>> {
    let body = configd::run(&app.inner.configd_socket, "firmware product").await.ok()?;
    let value: Value = serde_json::from_str(body.trim()).ok()?;
    value.as_object()?;
    Some(Json(value))
}

async fn gap_get(app: &App, module: &str, controller: &str, action: &str) -> Option<Json<Value>> {
    specialized_get(app, module, controller, action, None).or(match (module, controller, action) {
        ("firewall", "alias", "get_geo_ip") => Some(feature_read(
            app,
            "OPNsense/Firewall/Alias.xml",
            features::alias::geoip,
        )),
        ("wireguard", "server", "key_pair") => Some(wireguard_key_pair(app).await),
        ("wireguard", "service", "show") => Some(wireguard_show(app).await),
        ("wireguard", "client", "get_client_builder") => {
            Some(Json(features::wireguard::client_builder(&json!({}))))
        }
        ("core", "system", "general") => Some(system_general_get(app)),
        ("core", "system", "administration") => Some(legacy_settings::administration_get(app)),
        ("core", "system", "miscellaneous") => Some(legacy_settings::miscellaneous_get(app)),
        ("ntpd", "settings", "general") => Some(legacy_settings::ntp_general_get(app)),
        ("ntpd", "settings", "gps") => Some(legacy_settings::ntp_gps_get(app)),
        ("ntpd", "settings", "pps") => Some(legacy_settings::ntp_pps_get(app)),
        ("opendns", "settings", "general") => Some(legacy_settings::opendns_get(app)),
        ("core", "backup", "providers") => Some(accounts::backup_providers()),
        ("core", "firmware", "status") | ("core", "firmware", "info") => guest_firmware_product(app).await,
        ("core", "dashboard", "get_dashboard") | ("core", "dashboard", "get_defaults") => Some(default_dashboard()),
        ("diagnostics", "system", "system_information") => guest_system_information(app).await,
        ("diagnostics", "system", "system_time") => guest_system_time(app).await,
        ("core", "firmware", "get_options") => Some(accounts::firmware_options(app)),
        ("core", "firmware", "upgrade") => Some(Json(json!({"status": "failure"}))),
        ("core", "defaults", "factory_defaults") => Some(Json(json!({"status": "failed"}))),
        ("core", "defaults", "get") => Some(setup::defaults_get()),
        ("core", "defaults", "get_installed_sections") => Some(setup::installed_sections(app)),
        ("core", "initial_setup", "get") => Some(setup::wizard_get(app)),
        ("core", "snapshots", "is_supported") => Some(setup::snapshots_supported()),
        ("core", "snapshots", "search") => Some(setup::snapshots_search(app)),
        ("interfaces", "assignment", "reconfigure") => Some(Json(json!({"status": "failed"}))),
        ("firewall", "settings", "reconfigure") => Some(Json(json!({"status": "failed"}))),
        ("interfaces", "settings", "reconfigure") => Some(Json(json!({"status": "failed"}))),
        ("interfaces", "ppp_settings", "reconfigure") => Some(Json(json!({"status": "failed"}))),
        ("diagnostics", "firewall", "query_states") => {
            Some(Json(json!({"rows": [], "rowCount": 0, "total": 0, "current": 0})))
        }
        ("diagnostics", "firewall", "flush_states")
        | ("diagnostics", "firewall", "flush_sources")
        | ("diagnostics", "firewall", "kill_states") => Some(Json(json!({"result": "failed"}))),
        ("diagnostics", "firewall", "flush_pf_top_cache") => Some(Json(json!({"status": "error"}))),
        ("diagnostics", "firewall", "pf_states") => Some(firewall_diag::pf_states()),
        ("firewall", "alias_util", "aliases") => Some(firewall_diag::alias_tables()),
        ("firewall", "alias_util", "list") => Some(firewall_diag::alias_table(app, "")),
        ("hostdiscovery", "service", "search") => Some(hostwatch_search(app)),
        _ => None,
    })
}

fn specialized_get(
    app: &App,
    module: &str,
    controller: &str,
    action: &str,
    uuid: Option<&str>,
) -> Option<Json<Value>> {
    match (module, controller, action) {
        ("syslog", "settings", "get_destination") => Some(feature_get(
            app,
            "OPNsense/Syslog/Syslog.xml",
            features::syslog::get,
            uuid,
        )),
        _ => None,
    }
}

fn feature_read(
    app: &App,
    model_path: &str,
    read: fn(&Model, &Document) -> Value,
) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature(model_path) {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    Json(read(&model, &document))
}

fn feature_get(
    app: &App,
    model_path: &str,
    read: fn(&Model, &Document, Option<&str>) -> Value,
    uuid: Option<&str>,
) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature(model_path) {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    Json(read(&model, &document, uuid))
}

fn feature_delete(
    app: &App,
    model_path: &str,
    delete: fn(&Model, &mut Document, &str) -> Value,
    uuid: &str,
) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature(model_path) {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let result = delete(&model, &mut document, uuid);
    finish_write(app, &document, result)
}

fn feature_toggle(
    app: &App,
    model_path: &str,
    toggle: fn(&Model, &mut Document, &str, Option<&str>) -> Value,
    uuid: &str,
) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature(model_path) {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let result = toggle(&model, &mut document, uuid, None);
    finish_write(app, &document, result)
}

fn feature_write(
    app: &App,
    model_path: &str,
    write: fn(&Model, &mut Document, &Value) -> Value,
    body: Value,
) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature(model_path) {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let result = write(&model, &mut document, &body);
    finish_write(app, &document, result)
}

fn alias_import(app: &App, body: Option<&Value>) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature("OPNsense/Firewall/Alias.xml") {
        Ok(model) => model,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    let posted = body.cloned().unwrap_or_else(|| json!({}));
    let result = features::alias::import(&model, &mut document, &posted);
    if result.get("status").and_then(Value::as_str) == Some("ok") {
        if let Err(message) = store_config(app, &document) {
            return Json(json!({"status": "failed", "status_msg": message}));
        }
    }
    Json(result)
}

async fn firewall_del_state(
    State(app): State<App>,
    Path((stateid, creatorid)): Path<(String, String)>,
    uri: axum::http::Uri,
) -> Response {
    let request = areas::Request { is_get: false, module: "diagnostics", controller: "firewall", action: "del_state", args: &[&stateid, &creatorid], uri: &uri, body: None };
    if let Some(response) = areas::answer(&app, &request).await {
        return response;
    }
    firewall_del_state_fallback(&app, &stateid, &creatorid).await.into_response()
}

async fn firewall_del_state_fallback(app: &App, stateid: &str, creatorid: &str) -> Json<Value> {
    let Ok(event) = firewall_diag::del_state_event(stateid, creatorid) else {
        return Json(json!({"result": ""}));
    };
    firewall_diag::run_event(app, &event, json!({"result": "ok", "event": event})).await
}

async fn alias_table_delete(app: &App, name: &str, body: Option<&Value>) -> Json<Value> {
    let address = body
        .and_then(|value| value.get("address"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let result = {
        let _guard = app.inner.gate.lock().expect("lock");
        let model = match load_feature("OPNsense/Firewall/Alias.xml") {
            Ok(model) => model,
            Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
        };
        let mut document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
        };
        let before = document.to_xml().unwrap_or_default();
        let result = features::alias::table_delete(&model, &mut document, name, &address);
        if document.to_xml().unwrap_or_default() != before {
            if let Err(message) = store_config(app, &document) {
                return Json(json!({"status": "failed", "status_msg": message}));
            }
        }
        result
    };
    dispatch_events(app, result).await
}

async fn alias_table_add(app: &App, name: &str, body: Option<&Value>) -> Json<Value> {
    let address = body
        .and_then(|value| value.get("address"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let result = {
        let _guard = app.inner.gate.lock().expect("lock");
        let model = match load_feature("OPNsense/Firewall/Alias.xml") {
            Ok(model) => model,
            Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
        };
        let mut document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
        };
        let before = document.to_xml().unwrap_or_default();
        let result = features::alias::table_add(&model, &mut document, name, &address);
        if document.to_xml().unwrap_or_default() != before {
            if let Err(message) = store_config(app, &document) {
                return Json(json!({"status": "failed", "status_msg": message}));
            }
        }
        result
    };
    dispatch_events(app, result).await
}

async fn dispatch_events(app: &App, result: Value) -> Json<Value> {
    let status = result.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "done" && status != "ok" {
        return Json(result);
    }
    let events = result
        .get("events")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for event in events {
        let Some(event) = event.as_str() else {
            continue;
        };
        if let Err(message) = configd::run(&app.inner.configd_socket, event).await {
            return Json(json!({"status": "failed", "status_msg": message, "event": event}));
        }
    }
    Json(result)
}

fn tunables_text(app: &App) -> Result<String, String> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = load_feature("OPNsense/Core/Tunables.xml")?;
    let document = load_config(app)?;
    let bound = model.bind(&document);
    let mut out = String::from("# tunables\n");
    if let Ok(items) = model.array(&bound, "item") {
        for item in items {
            out.push_str(&format!(
                "{}={}\n",
                child_text(&item.children, "tunable"),
                child_text(&item.children, "value")
            ));
        }
    }
    Ok(out)
}

/// Events configd actually implements for this page. `system_hostname_configure`
/// and `system_timezone_configure` are PHP functions, not configd actions.
/// `plugins configure …` is not a registered event.
const GENERAL_EVENTS: &[&str] = &["dns reload", "filter reload"];

fn system_general_get(app: &App) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    Json(json!({"general": general_view(&document)}))
}

async fn system_general_set(app: &App, body: Option<&Value>) -> Json<Value> {
    let Some(map) = body
        .and_then(|value| value.get("general"))
        .and_then(Value::as_object)
    else {
        return Json(json!({"result": "failed"}));
    };
    let rendered = {
        let _guard = app.inner.gate.lock().expect("lock");
        let mut document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
        };
        let interfaces = interface_names(&document);
        let gateways = gateway_item_names(&document);
        let problems = general_problems(map, &interfaces, gateways.as_deref());
        if !problems.is_empty() {
            return Json(json!({"result": "failed", "validations": problems}));
        }
        apply_general(&mut document, map);
        if let Err(message) = store_config(app, &document) {
            return Json(json!({"result": "failed", "errorMessage": message}));
        }
        let identity = (
            document
                .root
                .child("system")
                .and_then(|system| system.child("hostname"))
                .map(|node| node.text())
                .unwrap_or_default(),
            document
                .root
                .child("system")
                .and_then(|system| system.child("domain"))
                .map(|node| node.text())
                .unwrap_or_default(),
            document
                .root
                .child("system")
                .and_then(|system| system.child("timezone"))
                .map(|node| node.text())
                .unwrap_or_default(),
        );
        (general_render(&document), identity)
    };
    let (rendered, (hostname, domain, timezone)) = rendered;
    if let Err(message) = write_render(app, "system-general.txt", &rendered) {
        return Json(json!({
            "result": "saved",
            "status": "failed",
            "status_msg": message
        }));
    }
    let mut replies = Vec::new();
    for event in GENERAL_EVENTS {
        match configd::run(&app.inner.configd_socket, event).await {
            Ok(body) => replies.push(json!({"event": event, "reply": body})),
            Err(message) => {
                return Json(json!({
                    "result": "saved",
                    "status": "failed",
                    "status_msg": message,
                    "event": event
                }));
            }
        }
    }
    if let Err(message) = configure_host_identity(&hostname, &domain, &timezone) {
        return Json(json!({
            "result": "saved",
            "status": "failed",
            "status_msg": message,
            "event": "system_hostname_configure"
        }));
    }
    Json(json!({
        "result": "saved",
        "status": "ok",
        "event": GENERAL_EVENTS[0],
        "replies": replies
    }))
}

/// What `system_hostname_configure` and `system_timezone_configure` do. They are
/// not configd actions. Skip them when this is not an OPNsense userland so a
/// unit test cannot rename the machine it runs on.
fn configure_host_identity(hostname: &str, domain: &str, timezone: &str) -> Result<(), String> {
    if !std::path::Path::new("/usr/local/etc/inc/system.inc").is_file() {
        return Ok(());
    }
    let fqdn = if domain.is_empty() {
        hostname.to_string()
    } else {
        format!("{hostname}.{domain}")
    };
    let status = std::process::Command::new("/bin/hostname")
        .arg(&fqdn)
        .status()
        .map_err(|err| err.to_string())?;
    if !status.success() {
        return Err(format!("hostname exited {status}"));
    }
    if !timezone.is_empty() {
        let zone = std::path::Path::new("/usr/share/zoneinfo").join(timezone);
        if zone.is_file() {
            std::fs::copy(&zone, "/etc/localtime").map_err(|err| err.to_string())?;
        }
    }
    Ok(())
}

fn general_view(document: &Document) -> Value {
    let system = document.root.child("system");
    let text = |name: &str| {
        system
            .and_then(|node| node.child(name))
            .map(|node| node.text())
            .unwrap_or_default()
    };
    let servers: Vec<String> = system
        .map(|node| node.children_named("dnsserver").map(|node| node.text()).collect())
        .unwrap_or_default();
    let mut fields = Map::new();
    fields.insert("hostname".into(), json!(text("hostname")));
    fields.insert("domain".into(), json!(text("domain")));
    let timezone = text("timezone");
    fields.insert(
        "timezone".into(),
        json!(if timezone.is_empty() { "Etc/UTC" } else { &timezone }),
    );
    fields.insert("language".into(), json!(text("language")));
    fields.insert("dnssearchdomain".into(), json!(text("dnssearchdomain")));
    fields.insert(
        "dnsallowoverride".into(),
        json!(if text("dnsallowoverride") == "1" { "1" } else { "0" }),
    );
    fields.insert(
        "dnsallowoverride_exclude".into(),
        json!(text("dnsallowoverride_exclude")),
    );
    for (name, stored) in [
        ("prefer_ipv4", text("prefer_ipv4")),
        ("dnslocalhost", text("dnslocalhost")),
        ("gw_switch_default", text("gw_switch_default")),
    ] {
        fields.insert(name.into(), json!(if stored.is_empty() { "0" } else { "1" }));
    }
    fields.insert("picture".into(), json!(text("picture")));
    for index in 1..=8 {
        let server = servers.get(index - 1).cloned().unwrap_or_default();
        fields.insert(format!("dns{index}"), json!(server));
        let gateway = text(&format!("dns{index}gw"));
        fields.insert(
            format!("dns{index}gw"),
            json!(if gateway.is_empty() { "none" } else { &gateway }),
        );
    }
    Value::Object(fields)
}

fn general_problems(
    map: &Map<String, Value>,
    interfaces: &[String],
    gateways: Option<&[String]>,
) -> Map<String, Value> {
    let mut problems = Map::new();
    let hostname = json_text(map.get("hostname"));
    let domain = json_text(map.get("domain"));
    let timezone = json_text(map.get("timezone"));
    if !hostname_ok(&hostname) {
        problems.insert(
            "general.hostname".into(),
            json!("The hostname may only contain the characters a-z, 0-9 and '-'."),
        );
    }
    if !domain_ok(&domain) {
        problems.insert(
            "general.domain".into(),
            json!("The domain may only contain the characters a-z, 0-9, '-' and '.'."),
        );
    }
    if !timezone_ok(&timezone) {
        problems.insert(
            "general.timezone".into(),
            json!("The selected time zone is invalid."),
        );
    }
    let language = json_text(map.get("language"));
    if !language_ok(&language) {
        problems.insert("general.language".into(), json!("The selected language is invalid."));
    }
    let search = json_text(map.get("dnssearchdomain"));
    if !search.split(',').map(str::trim).filter(|part| !part.is_empty()).all(domain_ok) {
        problems.insert(
            "general.dnssearchdomain".into(),
            json!("A search domain may only contain the characters a-z, 0-9, '-' and '.'."),
        );
    }
    for name in ["prefer_ipv4", "dnslocalhost", "gw_switch_default", "dnsallowoverride"] {
        if !flag_ok(&json_text(map.get(name))) {
            problems.insert(format!("general.{name}"), json!("Choose yes or no."));
        }
    }
    let exclude = json_text(map.get("dnsallowoverride_exclude"));
    if !exclude
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .all(|part| interfaces.iter().any(|name| name == part))
    {
        problems.insert(
            "general.dnsallowoverride_exclude".into(),
            json!("Choose a configured interface."),
        );
    }
    let picture = json_text(map.get("picture"));
    if !picture.is_empty() && !picture_ok(&picture) {
        problems.insert(
            "general.picture".into(),
            json!("Only GIF, JPEG, and PNG images are supported."),
        );
    }
    for index in 1..=8 {
        let server = json_text(map.get(&format!("dns{index}")));
        let gateway = json_text(map.get(&format!("dns{index}gw")));
        if !server.is_empty() && !ip_ok(&server) {
            problems.insert(
                format!("general.dns{index}"),
                json!(format!("A valid IP address must be specified for DNS server \"{index}\".")),
            );
        }
        if !gateway_ok(&gateway, gateways) {
            problems.insert(
                format!("general.dns{index}gw"),
                json!(format!("Option [{gateway}] not in list.")),
            );
        }
        if server.is_empty() && !gateway.is_empty() && gateway != "none" {
            problems.insert(
                format!("general.dns{index}"),
                json!(format!("A valid IP address must be specified for DNS server \"{index}\".")),
            );
        }
    }
    problems
}

fn apply_general(document: &mut Document, map: &Map<String, Value>) {
    put_system_text(document, "hostname", &json_text(map.get("hostname")));
    put_system_text(document, "domain", &json_text(map.get("domain")));
    put_system_text(document, "timezone", &json_text(map.get("timezone")));
    put_system_text(document, "language", &json_text(map.get("language")));
    let search = json_text(map.get("dnssearchdomain"));
    if search.is_empty() {
        drop_system_child(document, "dnssearchdomain");
    } else {
        put_system_text(document, "dnssearchdomain", &search);
    }
    let override_on = flag_on(&json_text(map.get("dnsallowoverride")));
    put_system_text(document, "dnsallowoverride", if override_on { "1" } else { "0" });
    put_system_text(
        document,
        "dnsallowoverride_exclude",
        &json_text(map.get("dnsallowoverride_exclude")),
    );
    for name in ["prefer_ipv4", "dnslocalhost", "gw_switch_default"] {
        if flag_on(&json_text(map.get(name))) {
            put_system_text(document, name, "1");
        } else {
            drop_system_child(document, name);
        }
    }
    drop_system_child(document, "dnsserver");
    for index in 1..=8 {
        let server = json_text(map.get(&format!("dns{index}")));
        if server.is_empty() {
            continue;
        }
        document
            .root
            .child_mut("system")
            .append_element("dnsserver")
            .set_text(&server);
    }
    for index in 1..=8 {
        let gateway = json_text(map.get(&format!("dns{index}gw")));
        let stored = if gateway.is_empty() { "none" } else { gateway.as_str() };
        put_system_text(document, &format!("dns{index}gw"), stored);
    }
    let picture = json_text(map.get("picture"));
    drop_system_child(document, "picture");
    drop_system_child(document, "picture_filename");
    if !picture.is_empty() {
        put_system_text(document, "picture", &picture);
    }
}

fn general_render(document: &Document) -> String {
    let view = general_view(document);
    let text = |name: &str| json_text(view.get(name));
    let mut dns = Vec::new();
    for index in 1..=8 {
        let server = text(&format!("dns{index}"));
        if !server.is_empty() {
            dns.push(server);
        }
    }
    format!(
        "# system general\nhostname {}\ndomain {}\ntimezone {}\ndns {}\n",
        text("hostname"),
        text("domain"),
        text("timezone"),
        dns.join(" ")
    )
}

fn put_system_text(document: &mut Document, name: &str, value: &str) {
    document.root.child_mut("system").child_mut(name).set_text(value);
}

fn drop_system_child(document: &mut Document, name: &str) {
    document
        .root
        .child_mut("system")
        .retain_elements(|element| element.name != name);
}

fn hostname_ok(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 63
        && bytes[0].is_ascii_alphanumeric()
        && bytes[bytes.len() - 1].is_ascii_alphanumeric()
        && bytes.iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
}

fn domain_ok(value: &str) -> bool {
    if value == "." {
        return true;
    }
    !value.is_empty()
        && value.len() <= 255
        && !value.starts_with('.')
        && !value.ends_with('.')
        && !value.contains("..")
        && value.split('.').all(hostname_ok)
}

fn ip_ok(value: &str) -> bool {
    if value.contains(':') {
        return value.matches(':').count() >= 2
            && !value.contains(":::")
            && value.chars().all(|c| c.is_ascii_hexdigit() || c == ':');
    }
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() == 4
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.len() <= 3
                && !(part.len() > 1 && part.starts_with('0'))
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && part.parse::<u16>().ok().is_some_and(|number| number <= 255)
        })
}

fn timezone_ok(value: &str) -> bool {
    if value.is_empty()
        || value.contains("..")
        || value.starts_with('/')
        || value.contains(['\\', '\0', '\n'])
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'))
    {
        return false;
    }
    std::path::Path::new("/usr/share/zoneinfo").join(value).is_file()
}

fn language_ok(value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    let mut parts = value.split(['_', '-']);
    let Some(first) = parts.next() else {
        return false;
    };
    first.len() >= 2
        && first.len() <= 3
        && first.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn flag_ok(value: &str) -> bool {
    matches!(value, "" | "0" | "1" | "yes" | "no")
}

fn flag_on(value: &str) -> bool {
    matches!(value, "1" | "yes")
}

fn gateway_ok(value: &str, gateways: Option<&[String]>) -> bool {
    if value.is_empty() || value == "none" {
        return true;
    }
    match gateways {
        Some(names) => names.iter().any(|name| name == value),
        None => value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')),
    }
}

fn picture_ok(value: &str) -> bool {
    value.len() <= 4096
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
}

fn interface_names(document: &Document) -> Vec<String> {
    document
        .root
        .child("interfaces")
        .map(|interfaces| {
            interfaces
                .element_children()
                .map(|element| element.name.clone())
                .collect()
        })
        .unwrap_or_default()
}

fn gateway_item_names(document: &Document) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let mut found = false;
    let mut stack = vec![&document.root];
    while let Some(element) = stack.pop() {
        if element.name == "gateway_item" {
            found = true;
            if let Some(name) = element.child("name") {
                let text = name.text();
                if !text.is_empty() {
                    names.push(text);
                }
            }
        }
        for child in element.element_children() {
            stack.push(child);
        }
    }
    found.then_some(names)
}

fn schedule_search(app: &App) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"errorMessage": message})),
    };
    Json(schedule_rows(&document))
}

fn schedule_add(app: &App, body: Option<&Value>) -> Json<Value> {
    let map = body
        .and_then(|value| value.get("schedule"))
        .and_then(Value::as_object);
    let name = json_text(map.and_then(|item| item.get("name")));
    let descr = json_text(map.and_then(|item| item.get("descr")));
    let hour = json_text(map.and_then(|item| item.get("hour")));
    let position = json_text(map.and_then(|item| item.get("position")));
    let mut validations = Map::new();
    if name.eq_ignore_ascii_case("lan") {
        validations.insert("schedule.name".into(), json!("Schedule may not be named LAN."));
    } else if name.eq_ignore_ascii_case("wan") {
        validations.insert("schedule.name".into(), json!("Schedule may not be named WAN."));
    } else if name.is_empty() {
        validations.insert(
            "schedule.name".into(),
            json!("Schedule may not use a blank name."),
        );
    } else if !schedule_name_ok(&name) {
        validations.insert(
            "schedule.name".into(),
            json!("The schedule name must be less than 32 characters long and may only consist of the following characters: a-z, A-Z, 0-9, _"),
        );
    }
    if hour.is_empty() {
        validations.insert(
            "schedule.hour".into(),
            json!("The schedule must have at least one time range configured."),
        );
    } else if !schedule_hour_ok(&hour) {
        validations.insert(
            "schedule.hour".into(),
            json!(format!("Invalid start time - '{hour}'")),
        );
    }
    if !validations.is_empty() {
        return Json(json!({"result": "failed", "validations": validations}));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    if schedule_names_in(&document).iter().any(|existing| existing == &name) {
        return Json(json!({
            "result": "failed",
            "validations": {"schedule.name": "A Schedule with this name already exists."}
        }));
    }
    {
        let schedule = document.root.child_mut("schedules").append_element("schedule");
        schedule.append_element("name").set_text(&name);
        schedule.append_element("descr").set_text(&descr);
        let range = schedule.append_element("timerange");
        range.append_element("hour").set_text(&hour);
        range.append_element("position").set_text(&position);
        range.append_element("rangedescr").set_text(&descr);
    }
    finish_write(app, &document, json!({"result": "saved"}))
}

fn schedule_del(app: &App, name: &str) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let before = schedule_names_in(&document);
    if document.root.child("schedules").is_some() {
        document
            .root
            .child_mut("schedules")
            .retain_elements(|element| {
                element.name != "schedule"
                    || element.child("name").map(|node| node.text()).as_deref() != Some(name)
            });
    }
    if schedule_names_in(&document).len() == before.len() {
        return Json(json!({"result": "failed", "errorMessage": "not found"}));
    }
    finish_write(app, &document, json!({"result": "deleted"}))
}

fn schedule_text(app: &App) -> Result<String, String> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = load_config(app)?;
    let mut out = String::from("# filter reload\n");
    if let Some(schedules) = document.root.child("schedules") {
        for schedule in schedules.children_named("schedule") {
            let name = schedule
                .child("name")
                .map(|node| node.text())
                .unwrap_or_default();
            let hour = schedule
                .child("timerange")
                .and_then(|range| range.child("hour"))
                .map(|node| node.text())
                .unwrap_or_default();
            out.push_str(&format!("{name} {hour}\n"));
        }
    }
    Ok(out)
}

fn schedule_rows(document: &Document) -> Value {
    let mut rows = Vec::new();
    if let Some(schedules) = document.root.child("schedules") {
        for schedule in schedules.children_named("schedule") {
            let name = schedule
                .child("name")
                .map(|node| node.text())
                .unwrap_or_default();
            let descr = schedule
                .child("descr")
                .map(|node| node.text())
                .unwrap_or_default();
            let hour = schedule
                .child("timerange")
                .and_then(|range| range.child("hour"))
                .map(|node| node.text())
                .unwrap_or_default();
            let position = schedule
                .child("timerange")
                .and_then(|range| range.child("position"))
                .map(|node| node.text())
                .unwrap_or_default();
            rows.push(json!({
                "uuid": name,
                "name": name,
                "descr": descr,
                "hour": hour,
                "position": position,
            }));
        }
    }
    let count = rows.len();
    json!({"rows": rows, "rowCount": count, "total": count, "current": 1})
}

fn schedule_names_in(document: &Document) -> Vec<String> {
    document
        .root
        .child("schedules")
        .map(|schedules| {
            schedules
                .children_named("schedule")
                .filter_map(|schedule| schedule.child("name").map(|node| node.text()))
                .filter(|name| !name.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn schedule_name_ok(value: &str) -> bool {
    (1..=32).contains(&value.len())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn schedule_hour_ok(value: &str) -> bool {
    let Some((start, stop)) = value.split_once('-') else {
        return false;
    };
    clock_ok(start) && clock_ok(stop)
}

fn clock_ok(value: &str) -> bool {
    let Some((hour, minute)) = value.split_once(':') else {
        return false;
    };
    !hour.is_empty()
        && !minute.is_empty()
        && hour.bytes().all(|byte| byte.is_ascii_digit())
        && minute.bytes().all(|byte| byte.is_ascii_digit())
}

fn hostwatch_search(app: &App) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let recorded = fixture_file("hostwatch").unwrap_or_else(|| json!({"rows": []}));
    let mut labels = BTreeMap::new();
    if let Ok(document) = load_config(app) {
        if let Some(interfaces) = document.root.child("interfaces") {
            for element in interfaces.element_children() {
                let device = element.child("if").map(|node| node.text()).unwrap_or_default();
                if device.is_empty() {
                    continue;
                }
                let descr = element.child("descr").map(|node| node.text()).unwrap_or_default();
                let label = if descr.is_empty() {
                    element.name.to_uppercase()
                } else {
                    descr
                };
                labels.insert(device, label);
            }
        }
    }
    let source = recorded
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut rows = Vec::new();
    if let Some(list) = recorded.get("rows").and_then(Value::as_array) {
        for record in list {
            let cells = record.as_array();
            let cell = |index: usize| -> String {
                match cells.and_then(|row| row.get(index)) {
                    Some(Value::String(text)) => text.clone(),
                    Some(other) => other.to_string(),
                    None => String::new(),
                }
            };
            let device = cell(0);
            let interface_name = labels.get(&device).cloned().unwrap_or(device);
            rows.push(json!({
                "source": source,
                "interface_name": interface_name,
                "ether_address": cell(1),
                "ip_address": cell(2),
                "organization_name": cell(3),
                "first_seen": cell(4),
                "last_seen": cell(5),
            }));
        }
    }
    let count = rows.len();
    Json(json!({"rows": rows, "rowCount": count, "total": count, "current": 1}))
}

fn unbound_text(app: &App) -> Result<String, String> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = load_feature("OPNsense/Unbound/Unbound.xml")?;
    let document = load_config(app)?;
    Ok(features::unbound::render(&model, &document))
}

fn syslog_text(app: &App) -> Result<String, String> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = load_feature("OPNsense/Syslog/Syslog.xml")?;
    let document = load_config(app)?;
    Ok(features::syslog::render(&model, &document))
}

fn wireguard_text(app: &App) -> Result<String, String> {
    let _guard = app.inner.gate.lock().expect("lock");
    let servers = load_feature("OPNsense/Wireguard/Server.xml")?;
    let clients = load_feature("OPNsense/Wireguard/Client.xml")?;
    let document = load_config(app)?;
    Ok(features::wireguard::render(&servers, &clients, &document))
}

async fn service_apply(
    app: &App,
    file: &str,
    text: Result<String, String>,
    events: &[&str],
) -> Json<Value> {
    let text = match text {
        Ok(text) => text,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    if let Err(message) = write_render(app, file, &text) {
        return Json(json!({"status": "failed", "status_msg": message}));
    }
    for event in events {
        if let Err(message) = configd::run(&app.inner.configd_socket, event).await {
            return Json(json!({"status": "failed", "status_msg": message, "event": event}));
        }
    }
    Json(json!({"status": "ok", "event": events.first().copied().unwrap_or("")}))
}

/// `Unbound\Api\ServiceController::reconfigureGeneralAction` as OPNsense runs it:
/// `dns reload`, then `ApiMutableServiceControllerBase::reconfigureAction`, then
/// `dhcpd restart`. Unbound forces a restart, so reconfigure sends `unbound stop`
/// and, when `general.enabled` is set, `unbound start`. There is no template
/// reload here: `$internalServiceTemplate` is commented out upstream, and
/// `pluginctl -c unbound_start` renders the templates itself. PHP ignores the
/// replies to `dns reload` and `dhcpd restart` (26.7 has no dhcpd action), so
/// only the stop/start reply decides the status.
async fn unbound_reconfigure_general(app: &App) -> Json<Value> {
    let text = match unbound_text(app) {
        Ok(text) => text,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    if let Err(message) = write_render(app, "unbound-reconfigure.txt", &text) {
        return Json(json!({"status": "failed", "status_msg": message}));
    }
    let enabled = match unbound_enabled(app) {
        Ok(enabled) => enabled,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    let socket = &app.inner.configd_socket;
    let _ = configd::run(socket, "dns reload").await;
    let mut action = "stop";
    let mut result = configd::run(socket, "unbound stop").await;
    if enabled {
        action = "start";
        result = configd::run(socket, "unbound start").await;
    }
    let _ = configd::run(socket, "dhcpd restart").await;
    match result {
        Ok(reply) if reply.trim() == "OK" => Json(json!({"status": "ok", "event": format!("unbound {action}")})),
        _ => Json(json!({"status": "failed", "status_msg": format!("Service \"unbound\" failed to {action}.")})),
    }
}

fn unbound_enabled(app: &App) -> Result<bool, String> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = load_feature("OPNsense/Unbound/Unbound.xml")?;
    let document = load_config(app)?;
    let bound = model.bind(&document);
    let presented = Model::present_item(&model.items, &bound.nodes);
    Ok(presented["general"]["enabled"] == "1")
}

fn write_render(app: &App, file: &str, text: &str) -> Result<(), String> {
    let dir = app
        .inner
        .config_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("render");
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    std::fs::write(dir.join(file), text).map_err(|err| err.to_string())
}

async fn wireguard_key_pair(app: &App) -> Json<Value> {
    match configd::run(&app.inner.configd_socket, "wireguard gen_keypair").await {
        Ok(body) => match serde_json::from_str::<Value>(body.trim()) {
            Ok(value) => Json(value),
            Err(_) => Json(json!({"status": "failed", "status_msg": body})),
        },
        Err(message) => Json(json!({"status": "failed", "status_msg": message})),
    }
}

async fn wireguard_show(app: &App) -> Json<Value> {
    let payload = match configd::run(&app.inner.configd_socket, "wireguard show").await {
        Ok(body) => serde_json::from_str::<Value>(body.trim()).unwrap_or_else(|_| json!({})),
        Err(message) => {
            return Json(json!({"status": "failed", "status_msg": message, "interfaces": []}))
        }
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let servers = match load_feature("OPNsense/Wireguard/Server.xml") {
        Ok(model) => model,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    let clients = match load_feature("OPNsense/Wireguard/Client.xml") {
        Ok(model) => model,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    Json(features::wireguard::annotate(&servers, &clients, &document, &payload))
}

async fn apply_now(app: &App, spec: &ApplySpec) -> Json<Value> {
    let text = {
        let _guard = app.inner.gate.lock().expect("lock");
        let document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
        };
        render_apply(&document, spec)
    };
    if let Err(message) = write_render(
        app,
        &format!("{}.txt", spec.event.replace([' ', '/'], "-")),
        &text,
    ) {
        return Json(json!({"status": "failed", "status_msg": message}));
    }
    match configd::run(&app.inner.configd_socket, spec.event).await {
        Ok(_) => Json(json!({"status": "ok", "event": spec.event})),
        Err(message) => Json(json!({"status": "failed", "status_msg": message, "event": spec.event})),
    }
}

async fn backup_download(
    State(app): State<App>,
    Path((host, backup)): Path<(String, String)>,
    uri: axum::http::Uri,
) -> Response {
    let request = areas::Request { is_get: true, module: "core", controller: "backup", action: "download", args: &[&host, &backup], uri: &uri, body: None };
    if let Some(response) = areas::answer(&app, &request).await {
        return response;
    }
    accounts::backup_download(&app, &host, &backup).into_response()
}

async fn log_clear(
    State(app): State<App>,
    Path((family, scope)): Path<(String, String)>,
    uri: axum::http::Uri,
) -> Response {
    let request = areas::Request { is_get: false, module: "diagnostics", controller: "log", action: &family, args: &[&scope, "clear"], uri: &uri, body: None };
    if let Some(response) = areas::answer(&app, &request).await {
        return response;
    }
    Json(json!({"status": "ok"})).into_response()
}

fn user_secret(document: &Document, name: &str) -> Option<(String, bool)> {
    let system = document.root.child("system")?;
    for user in system.children_named("user") {
        let found = user.child("name").map(|node| node.text()).unwrap_or_default();
        if found == name {
            let secret = user.child("password").map(|node| node.text()).unwrap_or_default();
            let disabled = user.child("disabled").map(|node| node.text()).unwrap_or_default() == "1";
            return Some((secret, disabled));
        }
    }
    None
}

fn write_user_secret(document: &mut Document, name: &str, hash: &str) -> bool {
    let Some(system) = document.root.child_mut("system").child_where_mut("user", |user| {
        user.child("name").map(|node| node.text()).as_deref() == Some(name)
    }) else {
        return false;
    };
    system.child_mut("password").set_text(hash);
    true
}

async fn auth_login(State(app): State<App>, Json(body): Json<Value>) -> Response {
    let username = body.get("username").and_then(Value::as_str).unwrap_or("").trim();
    let posted = body.get("password").and_then(Value::as_str).unwrap_or("");
    if username.is_empty() || posted.is_empty() {
        return Json(json!({"status": "failed", "status_msg": "username and password are required"})).into_response();
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(&app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})).into_response(),
    };
    let Some((secret, disabled)) = user_secret(&document, username) else {
        return Json(json!({"status": "failed", "status_msg": "unknown user"})).into_response();
    };
    if disabled || !password::matches(&secret, posted) {
        return Json(json!({"status": "failed", "status_msg": "authentication failed"})).into_response();
    }
    let token = session_token_value();
    {
        let mut sessions = app.inner.sessions.lock().expect("sessions");
        sessions.insert(token.clone(), username.to_string());
        store_sessions(&app, &sessions);
    }
    let cookie = format!("{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict");
    ([(axum::http::header::SET_COOKIE, cookie)], Json(json!({"status": "ok", "username": username, "token": token}))).into_response()
}

fn load_sessions(path: &std::path::Path) -> HashMap<String, String> {
    std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Rewrites the session file (temp file, mode 0600, then rename) when the app has one.
fn store_sessions(app: &App, sessions: &HashMap<String, String>) {
    let Some(path) = &app.inner.session_store else { return };
    if let Err(err) = write_private(path, &serde_json::to_vec(sessions).unwrap_or_default()) {
        eprintln!("sessions {}: {err}", path.display());
    }
}

fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let temp = path.with_extension("tmp");
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temp)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&temp, path)
}

/// 32 random bytes as hex. Falls back to a clock-derived value only when the
/// system has no `/dev/urandom`.
fn session_token_value() -> String {
    use std::io::Read;
    let mut bytes = [0u8; 32];
    let random = std::fs::File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut bytes)).is_ok();
    if !random {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|duration| duration.as_nanos()).unwrap_or(0);
        bytes[..16].copy_from_slice(&nanos.to_le_bytes());
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The browser's session, as PHP's cookie gives every tab: a tab opened after signing in
/// (no token of its own yet) adopts the signed-in session from the HttpOnly cookie.
async fn auth_session(State(app): State<App>, request: Request<axum::body::Body>) -> Json<Value> {
    let token = session_token(&request);
    let user = token.as_ref().and_then(|token| app.inner.sessions.lock().expect("sessions").get(token).cloned());
    match (token, user) {
        (Some(token), Some(username)) => Json(json!({"status": "ok", "username": username, "token": token})),
        _ => Json(json!({"status": "failed", "status_msg": "no session"})),
    }
}

async fn auth_logout(State(app): State<App>, Json(body): Json<Value>) -> Response {
    let token = body.get("token").and_then(Value::as_str).unwrap_or("");
    let removed = {
        let mut sessions = app.inner.sessions.lock().expect("sessions");
        let removed = sessions.remove(token);
        if removed.is_some() {
            store_sessions(&app, &sessions);
        }
        removed
    };
    let clear = format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0");
    let body = if removed.is_some() {
        json!({"status": "ok"})
    } else {
        json!({"status": "failed", "status_msg": "unknown session"})
    };
    ([(axum::http::header::SET_COOKIE, clear)], Json(body)).into_response()
}

async fn auth_password(State(app): State<App>, Json(body): Json<Value>) -> Json<Value> {
    let username = body.get("username").and_then(Value::as_str).unwrap_or("").trim();
    let current = body.get("current").and_then(Value::as_str).unwrap_or("");
    let next = body.get("password").and_then(Value::as_str).unwrap_or("");
    if username.is_empty() {
        return Json(json!({"result": "failed", "validations": {"username": "A username is required."}}));
    }
    if next.chars().count() < 8 {
        return Json(json!({"result": "failed", "validations": {"password": "Use at least 8 characters."}}));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(&app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let Some((secret, _)) = user_secret(&document, username) else {
        return Json(json!({"result": "failed", "status_msg": "unknown user"}));
    };
    if !password::matches(&secret, current) {
        return Json(json!({"result": "failed", "validations": {"current": "Current password does not match."}}));
    }
    if password::matches(&secret, next) {
        return Json(json!({"result": "failed", "validations": {"password": "Choose a different password."}}));
    }
    let hash = password::seal(next);
    if !write_user_secret(&mut document, username, &hash) {
        return Json(json!({"result": "failed", "status_msg": "unknown user"}));
    }
    if let Err(message) = store_config(&app, &document) {
        return Json(json!({"result": "failed", "errorMessage": message}));
    }
    Json(json!({"result": "saved"}))
}

async fn openvpn_providers(State(app): State<App>) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature("OPNsense/OpenVPN/OpenVPN.xml") {
        Ok(model) => model,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    let document = match load_config(&app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    let bound = model.bind(&document);
    let Ok(items) = model.array(&bound, "Instances.Instance") else {
        return Json(json!({}));
    };
    let mut providers = Map::new();
    for item in items {
        let role = child_text(&item.children, "role");
        if role != "server" && !role.is_empty() {
            continue;
        }
        let vpnid = child_text(&item.children, "vpnid");
        if vpnid.is_empty() {
            continue;
        }
        let role = if role.is_empty() { "server".to_string() } else { role };
        providers.insert(vpnid, json!({
            "description": child_text(&item.children, "description"),
            "role": role,
        }));
    }
    Json(Value::Object(providers))
}

async fn openvpn_download(State(app): State<App>, Path(vpnid): Path<String>) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature("OPNsense/OpenVPN/OpenVPN.xml") {
        Ok(model) => model,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    let document = match load_config(&app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
    };
    let bound = model.bind(&document);
    let Ok(items) = model.array(&bound, "Instances.Instance") else {
        return Json(json!({"status": "failed"}));
    };
    let Some(item) = items.iter().find(|item| child_text(&item.children, "vpnid") == vpnid) else {
        return Json(json!({"status": "failed"}));
    };
    let description = child_text(&item.children, "description");
    let server = child_text(&item.children, "server");
    let content = format!("# {description}\nremote {server}\n");
    Json(json!({"status": "ok", "filename": format!("{vpnid}.ovpn"), "content": content}))
}

async fn api_post_uuid(
    State(app): State<App>,
    Path(path): Path<(String, String, String, String)>,
    uri: axum::http::Uri,
    body: Option<Json<Value>>,
) -> Response {
    let (module, controller, action, arg) = &path;
    let request = areas::Request { is_get: false, module, controller, action, args: &[arg.as_str()], uri: &uri, body: body.as_ref().map(|json| &json.0) };
    if let Some(response) = areas::answer(&app, &request).await {
        return response;
    }
    if let Some(response) =
        diag_live::answer(&app, false, module, controller, action, &[arg.as_str()], &uri).await
    {
        return response;
    }
    api_post_uuid_json(State(app), Path(path), body).await.into_response()
}

async fn api_post_uuid_json(
    State(app): State<App>,
    Path((module, controller, action, uuid)): Path<(String, String, String, String)>,
    body: Option<Json<Value>>,
) -> Json<Value> {
    if module == "diagnostics" && controller == "log" {
        return Json(recorded_log(&action, &uuid));
    }
    let posted = body.map(|json| json.0);
    if let Some(response) =
        gap_post(&app, &module, &controller, &action, Some(&uuid), posted.as_ref()).await
    {
        return response;
    }
    api_call(&app, &module, &controller, &action, Some(uuid), posted).await
}

/// Actions with two or three arguments (`/api/m/c/a/x/y[/z]`). Only `areas`
/// answers these; anything else is PHP's 404 "Endpoint not found" (`form::endpoint_not_found`).
async fn area_deep(app: &App, request: areas::Request<'_>) -> Response {
    match areas::answer(app, &request).await {
        Some(response) => response,
        None => Json(json!({"errorMessage": "unknown api"})).into_response(),
    }
}

async fn area_post_deep(
    State(app): State<App>,
    Path((module, controller, action, first, second)): Path<(String, String, String, String, String)>,
    uri: axum::http::Uri,
    body: Option<Json<Value>>,
) -> Response {
    area_deep(&app, areas::Request { is_get: false, module: &module, controller: &controller, action: &action, args: &[&first, &second], uri: &uri, body: body.as_ref().map(|json| &json.0) }).await
}

async fn area_get_deep(
    State(app): State<App>,
    Path((module, controller, action, first, second)): Path<(String, String, String, String, String)>,
    uri: axum::http::Uri,
) -> Response {
    area_deep(&app, areas::Request { is_get: true, module: &module, controller: &controller, action: &action, args: &[&first, &second], uri: &uri, body: None }).await
}

async fn area_post_deeper(
    State(app): State<App>,
    Path((module, controller, action, first, second, third)): Path<(String, String, String, String, String, String)>,
    uri: axum::http::Uri,
    body: Option<Json<Value>>,
) -> Response {
    area_deep(&app, areas::Request { is_get: false, module: &module, controller: &controller, action: &action, args: &[&first, &second, &third], uri: &uri, body: body.as_ref().map(|json| &json.0) }).await
}

async fn area_get_deeper(
    State(app): State<App>,
    Path((module, controller, action, first, second, third)): Path<(String, String, String, String, String, String)>,
    uri: axum::http::Uri,
) -> Response {
    area_deep(&app, areas::Request { is_get: true, module: &module, controller: &controller, action: &action, args: &[&first, &second, &third], uri: &uri, body: None }).await
}

/// Actions with four or more arguments (Insight's `timeserie`, `top` and
/// `export`). A trailing slash does not add an empty argument.
fn deepest_args<'a>(fixed: [&'a str; 3], rest: &'a str) -> Vec<&'a str> {
    let mut args = fixed.to_vec();
    args.extend(rest.strip_suffix('/').unwrap_or(rest).split('/'));
    args
}

async fn area_post_deepest(
    State(app): State<App>,
    Path((module, controller, action, first, second, third, rest)): Path<(String, String, String, String, String, String, String)>,
    uri: axum::http::Uri,
    body: Option<Json<Value>>,
) -> Response {
    let args = deepest_args([&first, &second, &third], &rest);
    area_deep(&app, areas::Request { is_get: false, module: &module, controller: &controller, action: &action, args: &args, uri: &uri, body: body.as_ref().map(|json| &json.0) }).await
}

async fn area_get_deepest(
    State(app): State<App>,
    Path((module, controller, action, first, second, third, rest)): Path<(String, String, String, String, String, String, String)>,
    uri: axum::http::Uri,
) -> Response {
    let args = deepest_args([&first, &second, &third], &rest);
    area_deep(&app, areas::Request { is_get: true, module: &module, controller: &controller, action: &action, args: &args, uri: &uri, body: None }).await
}

async fn api_get(
    State(app): State<App>,
    Path(path): Path<(String, String, String)>,
    uri: axum::http::Uri,
) -> Response {
    let (module, controller, action) = &path;
    let request = areas::Request { is_get: true, module, controller, action, args: &[], uri: &uri, body: None };
    if let Some(response) = areas::answer(&app, &request).await {
        return response;
    }
    if let Some(response) = diag_live::answer(&app, true, module, controller, action, &[], &uri).await {
        return response;
    }
    api_get_json(State(app), Path(path)).await.into_response()
}

async fn api_get_json(
    State(app): State<App>,
    Path((module, controller, action)): Path<(String, String, String)>,
) -> Json<Value> {
    if power_event(&module, &controller, &action).is_some() {
        return Json(json!({"status": "failed"}));
    }
    if module == "traffic_shaper" && controller == "service" && action == "statistics" {
        return Json(shaper_statistics(&app));
    }
    if module == "monit" && controller == "settings" && action == "get_general" {
        return monit_general(&app);
    }
    if module == "ids" && controller == "service" && action == "query_alerts" {
        return Json(json!([]));
    }
    if action == "get" || action == "set" {
        if let Some(spec) = container_spec(&module, &controller) {
            if action == "get" {
                let Json(mut value) = container_get(&app, &spec);
                if module == "interfaces" && controller == "settings" {
                    if let Some(duids) = fixture_file("interface-duids") {
                        if let Some(object) = value.as_object_mut() {
                            object.insert("duids".into(), duids);
                        }
                    }
                }
                return Json(value);
            }
            return Json(json!({"result": "failed"}));
        }
    }
    if let Some(response) = gap_get(&app, &module, &controller, &action).await {
        return response;
    }
    api_call(&app, &module, &controller, &action, None, None).await
}

struct ContainerSpec {
    model: &'static str,
    name: &'static str,
    sections: Option<&'static [&'static str]>,
}

fn container_spec(module: &str, controller: &str) -> Option<ContainerSpec> {
    match (module, controller) {
        ("kea", "ddns") => Some(ContainerSpec {
            model: "OPNsense/Kea/KeaDdns.xml",
            name: "ddns",
            sections: Some(&["general"]),
        }),
        ("i_psec", "settings") | ("ipsec", "settings") => Some(ContainerSpec {
            model: "OPNsense/IPsec/IPsec.xml",
            name: "ipsec",
            sections: Some(&["general", "charon"]),
        }),
        ("unbound", "settings") => Some(ContainerSpec {
            model: "OPNsense/Unbound/Unbound.xml",
            name: "unbound",
            sections: Some(&["general", "advanced"]),
        }),
        ("dnsmasq", "settings") => Some(ContainerSpec {
            model: "OPNsense/Dnsmasq/Dnsmasq.xml",
            name: "dnsmasq",
            sections: None,
        }),
        ("ids", "settings") => Some(ContainerSpec {
            model: "OPNsense/IDS/IDS.xml",
            name: "ids",
            sections: Some(&["general"]),
        }),
        ("monit", "settings") => Some(ContainerSpec {
            model: "OPNsense/Monit/Monit.xml",
            name: "monit",
            sections: None,
        }),
        ("hostdiscovery", "settings") => Some(ContainerSpec {
            model: "OPNsense/Hostdiscovery/Hostwatch.xml",
            name: "hostdiscovery",
            sections: Some(&["general"]),
        }),
        ("core", "hasync") => Some(ContainerSpec {
            model: "OPNsense/Core/Hasync.xml",
            name: "hasync",
            sections: None,
        }),
        ("trust", "settings") => Some(ContainerSpec {
            model: "OPNsense/Trust/General.xml",
            name: "trust",
            sections: None,
        }),
        ("firewall", "settings") => Some(ContainerSpec {
            model: "OPNsense/Firewall/Filter.xml",
            name: "filter",
            sections: Some(&["settings"]),
        }),
        ("interfaces", "settings") => Some(ContainerSpec {
            model: "OPNsense/Interfaces/Settings.xml",
            name: "settings",
            sections: None,
        }),
        _ => None,
    }
}

fn container_get(app: &App, spec: &ContainerSpec) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature(spec.model) {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let bound = model.bind(&document);
    let mut presented = Model::present_item(&model.items, &bound.nodes);
    if spec.name == "dnsmasq" {
        let domain = document
            .root
            .child("system")
            .and_then(|system| system.child("domain"))
            .map(|node| node.text())
            .unwrap_or_default();
        if let Some(dhcp) = presented.get_mut("dhcp").and_then(Value::as_object_mut) {
            dhcp.insert("%domain".into(), Value::String(domain));
        }
    }
    let section = match spec.sections {
        Some(names) => {
            let mut section = Map::new();
            for name in names {
                section.insert(
                    (*name).to_string(),
                    presented.get(*name).cloned().unwrap_or_else(|| json!({})),
                );
            }
            section
        }
        None => presented.as_object().cloned().unwrap_or_default(),
    };
    Json(json!({ spec.name: section }))
}

async fn container_set(app: &App, spec: &ContainerSpec, body: Option<&Value>) -> Json<Value> {
    let Some(map) = body
        .and_then(|value| value.get(spec.name))
        .and_then(Value::as_object)
    else {
        return Json(json!({"result": "failed"}));
    };
    // `get_general` returns the general leaves under `monit`. The form posts
    // that shape back. Nest those leaves so they land on `general`.
    let nested;
    let map = if spec.name == "monit" && !map.contains_key("general") {
        let mut general = Map::new();
        let mut rest = Map::new();
        for (key, value) in map {
            if value.is_object() {
                rest.insert(key.clone(), value.clone());
            } else {
                general.insert(key.clone(), value.clone());
            }
        }
        if !general.is_empty() {
            rest.insert("general".into(), Value::Object(general));
        }
        nested = rest;
        &nested
    } else {
        map
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature(spec.model) {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let before = model.bind(&document);
    let mut bound = model.bind(&document);
    if let Err(message) = Model::apply_map(&model.items, &mut bound.nodes, map) {
        return Json(json!({"result": "failed", "errorMessage": message}));
    }
    // performValidation() without the full model: only the fields this save changed.
    let mounted = areas::whole::find_mount(&document.root, &model.mount);
    let changed = areas::whole::changed_leaves(&model.items, mounted, &before.nodes, &bound.nodes);
    let catalog = Catalog::from_document(&document);
    let issues: Vec<Issue> = model.validate_with(&bound, &catalog).into_iter().filter(|issue| changed.contains(&issue.reference)).collect();
    if !issues.is_empty() {
        return Json(json!({
            "result": "failed",
            "validations": grouped_validations(spec.name, issues),
        }));
    }
    model.write(&mut document, &bound);
    let saved = finish_write(app, &document, json!({"result": "saved"}));
    drop(_guard);
    reload_after_save(app, saved, model_reload_events(spec.model)).await
}

fn model_reload_events(model: &str) -> &'static [&'static str] {
    match model {
        "OPNsense/Core/Hasync.xml" => &["interface pfsync configure"],
        "OPNsense/Core/Tunables.xml" => &["service restart login", "service restart sysctl"],
        _ => &[],
    }
}

async fn reload_after_save(app: &App, saved: Json<Value>, events: &[&str]) -> Json<Value> {
    let wrote = matches!(
        saved.0.get("result").and_then(Value::as_str),
        Some("saved") | Some("deleted")
    );
    if !wrote || events.is_empty() {
        return saved;
    }
    let mut replies = Vec::new();
    for event in events {
        match configd::run(&app.inner.configd_socket, event).await {
            Ok(body) => replies.push(json!({"event": event, "reply": body})),
            Err(message) => {
                let mut value = saved.0;
                if let Some(object) = value.as_object_mut() {
                    object.insert("status".into(), json!("failed"));
                    object.insert("status_msg".into(), json!(message));
                    object.insert("event".into(), json!(event));
                }
                return Json(value);
            }
        }
    }
    let mut value = saved.0;
    if let Some(object) = value.as_object_mut() {
        object.insert("status".into(), json!("ok"));
        object.insert("event".into(), json!(events[0]));
        object.insert("replies".into(), Value::Array(replies));
    }
    Json(value)
}


fn grouped_validations(prefix: &str, issues: Vec<Issue>) -> Map<String, Value> {
    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for issue in issues {
        let name = if issue.reference.is_empty() {
            prefix.to_string()
        } else {
            format!("{prefix}.{}", issue.reference)
        };
        let messages = grouped.entry(name).or_default();
        if !messages.iter().any(|existing| existing == &issue.message) {
            messages.push(issue.message);
        }
    }
    grouped
        .into_iter()
        .map(|(name, messages)| {
            let value = if messages.len() == 1 {
                Value::String(messages.into_iter().next().expect("one"))
            } else {
                Value::Array(messages.into_iter().map(Value::String).collect())
            };
            (name, value)
        })
        .collect()
}

fn shaper_statistics(app: &App) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let Some(raw) = fixture_file("shaper-stats") else {
        return json!({"status": "failed"});
    };
    let Some(pipe_map) = raw.get("pipes").and_then(Value::as_object) else {
        return json!({"status": "failed"});
    };
    if pipe_map.is_empty() {
        return json!({"status": "ok", "items": []});
    }
    let (pipe_meta, queue_meta, rule_meta) = shaper_labels(app);
    let mut pipes: Vec<(String, Value)> = pipe_map
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let mut queues: Vec<(String, Value)> = raw
        .get("queues")
        .and_then(Value::as_object)
        .map(|map| map.iter().map(|(key, value)| (key.clone(), value.clone())).collect())
        .unwrap_or_default();
    for (_, pipe) in &mut pipes {
        annotate_number(pipe, "pipe", &pipe_meta);
    }
    for (_, queue) in &mut queues {
        annotate_number(queue, "flow_set_nr", &queue_meta);
    }
    pipes.sort_by(|left, right| json_text(left.1.get("description")).cmp(&json_text(right.1.get("description"))).then(left.0.cmp(&right.0)));
    queues.sort_by(|left, right| json_text(left.1.get("description")).cmp(&json_text(right.1.get("description"))).then(left.0.cmp(&right.0)));
    let pipe_ids: Vec<String> = pipes.iter().map(|(id, _)| id.clone()).collect();
    let mut items = Vec::new();
    for (pipe_id, pipe) in &pipes {
        let flows = pipe.get("flows").cloned().unwrap_or_else(|| json!([]));
        let mut item = pipe.clone();
        if let Some(object) = item.as_object_mut() {
            object.insert("type".into(), json!("pipe"));
            object.insert("id".into(), json!(pipe_id));
            object.insert("flows".into(), json!([]));
        }
        items.push(item);
        if let Some(flowset) = pipe.get("flowset").filter(|value| value.as_object().is_some_and(|object| !object.is_empty())) {
            let mut item = flowset.clone();
            if let Some(object) = item.as_object_mut() {
                let number = json_text(object.get("flow_set_nr"));
                object.insert("type".into(), json!("queue"));
                object.insert("template".into(), json!(true));
                object.insert("pipe".into(), json!(pipe_id));
                object.insert("id".into(), json!(format!("{pipe_id}.{number}")));
                object.insert("flows".into(), flows);
            }
            items.push(item);
        }
        for (queue_id, queue) in &queues {
            if json_text(queue.get("sched_nr")) != *pipe_id {
                continue;
            }
            let mut item = queue.clone();
            if let Some(object) = item.as_object_mut() {
                object.insert("type".into(), json!("queue"));
                object.insert("id".into(), json!(format!("{pipe_id}.{queue_id}")));
            }
            items.push(item);
        }
    }
    let mut stray = false;
    for (queue_id, queue) in &queues {
        if pipe_ids.iter().any(|id| id == &json_text(queue.get("sched_nr"))) {
            continue;
        }
        if !stray {
            items.push(json!({"type": "unknown", "id": "XXXXX"}));
            stray = true;
        }
        let mut item = queue.clone();
        if let Some(object) = item.as_object_mut() {
            object.insert("type".into(), json!("queue"));
            object.insert("id".into(), json!(format!("XXXXX.{queue_id}")));
        }
        items.push(item);
    }
    let rules = raw.get("rules").cloned().unwrap_or_else(|| json!({}));
    for item in &mut items {
        let Some(object) = item.as_object_mut() else {
            continue;
        };
        let kind = json_text(object.get("type"));
        let mut attached = Vec::new();
        if kind != "pipe" && kind != "unknown" {
            let template = object.get("template").and_then(Value::as_bool).unwrap_or(false);
            let id_field = if template { "pipe" } else { "flow_set_nr" };
            let rule_kind = if template { "pipes" } else { "queues" };
            let id = json_text(object.get(id_field));
            if let Some(list) = rules.get(rule_kind).and_then(Value::as_array) {
                for rule in list {
                    if json_text(rule.get("attached_to")) != id {
                        continue;
                    }
                    let mut copy = rule.clone();
                    if let Some(rule_object) = copy.as_object_mut() {
                        let uuid = json_text(rule_object.get("rule_uuid"));
                        let description = rule_meta.get(&uuid).cloned().unwrap_or_default();
                        rule_object.insert("description".into(), Value::String(description));
                    }
                    attached.push(copy);
                }
            }
        }
        object.insert("rules".into(), Value::Array(attached));
    }
    json!({"status": "ok", "items": items})
}

fn annotate_number(value: &mut Value, field: &str, meta: &BTreeMap<String, (String, String)>) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    let key = json_text(object.get(field));
    let (description, uuid) = meta.get(&key).cloned().unwrap_or_default();
    object.insert("description".into(), Value::String(description));
    if !uuid.is_empty() {
        object.insert("uuid".into(), Value::String(uuid));
    }
}

/// The three label maps `shaper_labels` reads from the traffic shaper model.
type ShaperLabels = (BTreeMap<String, (String, String)>, BTreeMap<String, (String, String)>, BTreeMap<String, String>);

fn shaper_labels(app: &App) -> ShaperLabels {
    let empty = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    let Ok(model) = load_feature("OPNsense/TrafficShaper/TrafficShaper.xml") else {
        return empty;
    };
    let Ok(document) = load_config(app) else {
        return empty;
    };
    let bound = model.bind(&document);
    let mut pipes = BTreeMap::new();
    if let Ok(items) = model.array(&bound, "pipes.pipe") {
        for item in items {
            pipes.insert(
                child_text(&item.children, "number"),
                (child_text(&item.children, "description"), item.uuid.clone()),
            );
        }
    }
    let mut queues = BTreeMap::new();
    if let Ok(items) = model.array(&bound, "queues.queue") {
        for item in items {
            queues.insert(
                child_text(&item.children, "number"),
                (child_text(&item.children, "description"), item.uuid.clone()),
            );
        }
    }
    let mut rules = BTreeMap::new();
    if let Ok(items) = model.array(&bound, "rules.rule") {
        for item in items {
            rules.insert(item.uuid.clone(), child_text(&item.children, "description"));
        }
    }
    (pipes, queues, rules)
}

fn child_text(nodes: &[(String, NodeValue)], name: &str) -> String {
    nodes
        .iter()
        .find_map(|(key, value)| match value {
            NodeValue::Leaf(text) if key == name => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

fn json_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => {
            if *flag {
                "1".into()
            } else {
                "0".into()
            }
        }
        _ => String::new(),
    }
}

async fn api_get_uuid(
    State(app): State<App>,
    Path(path): Path<(String, String, String, String)>,
    uri: axum::http::Uri,
) -> Response {
    let (module, controller, action, arg) = &path;
    let request = areas::Request { is_get: true, module, controller, action, args: &[arg.as_str()], uri: &uri, body: None };
    if let Some(response) = areas::answer(&app, &request).await {
        return response;
    }
    if let Some(response) =
        diag_live::answer(&app, true, module, controller, action, &[arg.as_str()], &uri).await
    {
        return response;
    }
    api_get_uuid_json(State(app), Path(path)).await.into_response()
}

async fn api_get_uuid_json(
    State(app): State<App>,
    Path((module, controller, action, uuid)): Path<(String, String, String, String)>,
) -> Json<Value> {
    if module == "diagnostics" && controller == "log" {
        return Json(recorded_log(&action, &uuid));
    }
    if module == "core" && controller == "backup" && action == "backups" {
        return accounts::backup_list(&app, &uuid);
    }
    if module == "core" && controller == "firmware" && action == "changelog" {
        return Json(fixture_file("firmware-changelog").unwrap_or_else(|| json!({})));
    }
    if module == "diagnostics" && controller == "firewall" && action == "pf_statistics" {
        return firewall_diag::pf_statistics(&uuid);
    }
    if module == "firewall" && controller == "alias_util" && action == "list" {
        return firewall_diag::alias_table(&app, &uuid);
    }
    if let Some(response) = specialized_get(&app, &module, &controller, &action, Some(&uuid)) {
        return response;
    }
    if let Some(body) = fixture_status(&module, &controller, &action) {
        return Json(body);
    }
    api_call(&app, &module, &controller, &action, Some(uuid), None).await
}

async fn api_call(
    app: &App,
    module: &str,
    controller: &str,
    action: &str,
    uuid: Option<String>,
    body: Option<Value>,
) -> Json<Value> {
    if let Some(body) = fixture_status(module, controller, action) {
        return Json(body);
    }
    let Some(entry) = lookup_action(module, controller, action) else {
        return Json(json!({"errorMessage": "unknown api"}));
    };
    if entry.items.is_empty() {
        return Json(json!({"result": "failed", "errorMessage": "no model path"}));
    }
    let writing = matches!(entry.op, "addBase" | "setBase" | "delBase" | "toggleBase");
    let (saved, events) = {
        let _guard = app.inner.gate.lock().expect("lock");
        let model = match load_feature(entry.model) {
            Ok(model) => model,
            Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
        };
        let mut document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
        };
        let api = grid::ArrayApi { items: entry.items, key: entry.key };
        let body = body.unwrap_or_else(|| json!({}));
        let result = match entry.op {
            "searchBase" => api.search(&model, &document),
            "getBase" => api.get(&model, &document, uuid.as_deref()),
            "addBase" => api.add(&model, &mut document, &body),
            "setBase" => {
                let Some(uuid) = uuid.clone() else {
                    return Json(json!({"result": "failed"}));
                };
                api.set(&model, &mut document, &uuid, &body)
            }
            "delBase" => api.del(&model, &mut document, uuid.as_deref().unwrap_or("")),
            "toggleBase" => api.toggle(&model, &mut document, uuid.as_deref().unwrap_or(""), None),
            _ => json!({"result": "failed"}),
        };
        let mut result = result;
        if module == "routing" && controller == "settings" && action == "search_gateway" {
            attach_gateway_status(&mut result);
        }
        let saved = finish_write(app, &document, result);
        let events = if writing { model_reload_events(entry.model) } else { &[] };
        (saved, events)
    };
    reload_after_save(app, saved, events).await
}

fn monit_general(app: &App) -> Json<Value> {
    let Json(value) = container_get(
        app,
        &ContainerSpec {
            model: "OPNsense/Monit/Monit.xml",
            name: "monit",
            sections: Some(&["general"]),
        },
    );
    Json(json!({
        "monit": value.get("monit").and_then(|node| node.get("general")).cloned().unwrap_or_else(|| json!({})),
        "result": "ok",
    }))
}

fn attach_gateway_status(result: &mut Value) {
    let Some(rows) = result.get_mut("rows").and_then(Value::as_array_mut) else {
        return;
    };
    let recorded = fixture_file("gateway-status").unwrap_or_else(|| json!({}));
    for row in rows {
        let Some(object) = row.as_object_mut() else {
            continue;
        };
        let name = object.get("name").and_then(Value::as_str).unwrap_or("");
        let found = recorded.get(name).and_then(Value::as_object);
        let status = found
            .and_then(|item| item.get("status_translated"))
            .and_then(Value::as_str)
            .unwrap_or("Pending");
        object.insert("status".into(), Value::String(status.to_string()));
        for key in ["delay", "stddev", "loss"] {
            let value = found
                .and_then(|item| item.get(key))
                .cloned()
                .unwrap_or_else(|| Value::String("~".into()));
            object.insert(key.into(), value);
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Tests point this thread's models tree (ACL.xml files) at a temp dir.
    static MODELS_OVERRIDE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

fn models_root() -> PathBuf {
    #[cfg(test)]
    if let Some(path) = MODELS_OVERRIDE.with(|cell| cell.borrow().clone()) {
        return path;
    }
    std::env::var("OPNSENSE_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/opnsense-core/src/opnsense/mvc/app/models"))
}

fn load_feature(relative: &str) -> Result<Model, String> {
    Model::load_file(models_root().join(relative)).map_err(|err| err.to_string())
}

fn load_config(app: &App) -> Result<Document, String> {
    Document::load_file(&app.inner.config_path).map_err(|err| err.to_string())
}

fn store_config(app: &App, document: &Document) -> Result<(), String> {
    // `throwReadOnly` (MVC saves) and `write_config()` (legacy pages).
    if let Some(username) = session_user() {
        if load_config(app).is_ok_and(|stored| acl::has_privilege(&stored, &username, "user-config-readonly")) {
            return Err(format!("User {username} denied for write access (user-config-readonly set)"));
        }
    }
    // Config::updateRevision(): "<REQUEST_URI> made changes", else the script name.
    let uri = REQUEST_URI
        .try_with(Clone::clone)
        .ok()
        .flatten()
        .or_else(|| std::env::args().next())
        .unwrap_or_default();
    areas::save_config(app, document, &format!("{uri} made changes")).map(|_| ())
}

fn finish_write(app: &App, document: &Document, result: Value) -> Json<Value> {
    let wrote = result.get("result").and_then(Value::as_str) == Some("saved")
        || result.get("result").and_then(Value::as_str) == Some("deleted");
    if wrote {
        if let Err(message) = store_config(app, document) {
            return Json(json!({"result": "failed", "errorMessage": message}));
        }
    }
    Json(result)
}

pub fn render_crontab(model: &Model, document: &Document) -> String {
    let bound = model.bind(document);
    let Ok(items) = model.array(&bound, "jobs.job") else {
        return String::new();
    };
    let mut out = String::from("# root crontab\n");
    for item in items {
        let field = |name: &str| {
            item.children
                .iter()
                .find(|(key, _)| key == name)
                .and_then(|(_, value)| match value {
                    NodeValue::Leaf(text) => Some(text.as_str()),
                    _ => None,
                })
                .unwrap_or("")
        };
        if field("enabled") == "0" {
            continue;
        }
        let who = if field("who").is_empty() { "root" } else { field("who") };
        let command = format!("{} {}", field("command"), field("parameters"));
        out.push_str(&format!(
            "# {}\n{} {} {} {} {} {who} {}\n",
            field("description"),
            field("minutes"),
            field("hours"),
            field("days"),
            field("months"),
            field("weekdays"),
            command.trim()
        ));
    }
    out
}

/// Host override routes: `areas::services` answers them as PHP's SettingsController does;
/// the older feature handlers below remain the fallback.
async fn unbound_area(app: &App, action: &str, uuid: Option<&str>, uri: &axum::http::Uri, body: Option<&Value>) -> Option<Response> {
    let args: Vec<&str> = uuid.into_iter().collect();
    let request = areas::Request { is_get: false, module: "unbound", controller: "settings", action, args: &args, uri, body };
    areas::answer(app, &request).await
}

async fn unbound_search(State(app): State<App>, uri: axum::http::Uri, body: Option<Json<Value>>) -> Response {
    if let Some(response) = unbound_area(&app, "search_host_override", None, &uri, body.as_ref().map(|json| &json.0)).await {
        return response;
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature("OPNsense/Unbound/Unbound.xml") {
        Ok(model) => model,
        Err(message) => return Json(json!({"errorMessage": message})).into_response(),
    };
    let document = match load_config(&app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"errorMessage": message})).into_response(),
    };
    Json(features::unbound::search(&model, &document)).into_response()
}

async fn unbound_add(State(app): State<App>, uri: axum::http::Uri, Json(body): Json<Value>) -> Response {
    if let Some(response) = unbound_area(&app, "add_host_override", None, &uri, Some(&body)).await {
        return response;
    }
    feature_add(
        &app,
        "OPNsense/Unbound/Unbound.xml",
        features::unbound::add,
        body,
    )
    .into_response()
}

async fn unbound_set(
    State(app): State<App>,
    Path(uuid): Path<String>,
    uri: axum::http::Uri,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = unbound_area(&app, "set_host_override", Some(&uuid), &uri, Some(&body)).await {
        return response;
    }
    feature_set(
        &app,
        "OPNsense/Unbound/Unbound.xml",
        features::unbound::set,
        &uuid,
        body,
    )
    .into_response()
}

async fn unbound_del(State(app): State<App>, Path(uuid): Path<String>, uri: axum::http::Uri) -> Response {
    if let Some(response) = unbound_area(&app, "del_host_override", Some(&uuid), &uri, None).await {
        return response;
    }
    feature_del(
        &app,
        "OPNsense/Unbound/Unbound.xml",
        features::unbound::del,
        &uuid,
    )
    .into_response()
}

async fn syslog_search(State(app): State<App>) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature("OPNsense/Syslog/Syslog.xml") {
        Ok(model) => model,
        Err(message) => return Json(json!({"errorMessage": message})),
    };
    let document = match load_config(&app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"errorMessage": message})),
    };
    Json(features::syslog::search(&model, &document))
}

async fn syslog_add(State(app): State<App>, Json(body): Json<Value>) -> Json<Value> {
    feature_add(
        &app,
        "OPNsense/Syslog/Syslog.xml",
        features::syslog::add,
        body,
    )
}

async fn syslog_set(
    State(app): State<App>,
    Path(uuid): Path<String>,
    Json(body): Json<Value>,
) -> Json<Value> {
    feature_set(
        &app,
        "OPNsense/Syslog/Syslog.xml",
        features::syslog::set,
        &uuid,
        body,
    )
}

async fn syslog_del(State(app): State<App>, Path(uuid): Path<String>) -> Json<Value> {
    feature_del(
        &app,
        "OPNsense/Syslog/Syslog.xml",
        features::syslog::del,
        &uuid,
    )
}

fn feature_add(
    app: &App,
    model_path: &str,
    add: fn(&Model, &mut Document, &Value) -> Value,
    body: Value,
) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature(model_path) {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let result = add(&model, &mut document, &body);
    finish_write(app, &document, result)
}

fn feature_set(
    app: &App,
    model_path: &str,
    set: fn(&Model, &mut Document, &str, &Value) -> Value,
    uuid: &str,
    body: Value,
) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature(model_path) {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let result = set(&model, &mut document, uuid, &body);
    finish_write(app, &document, result)
}

fn feature_del(
    app: &App,
    model_path: &str,
    del: fn(&Model, &mut Document, &str) -> Value,
    uuid: &str,
) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match load_feature(model_path) {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let result = del(&model, &mut document, uuid);
    finish_write(app, &document, result)
}

async fn demo_check(Json(body): Json<Value>) -> Json<Value> {
    let Some(type_name) = body.get("type").and_then(Value::as_str) else {
        return Json(json!({"errorMessage": "type is required"}));
    };
    if type_name.is_empty() || type_name.chars().any(|ch| matches!(ch, '"' | '<' | '>' | '&')) {
        return Json(json!({"errorMessage": "type is not a field type name"}));
    }
    let value = body.get("value").and_then(Value::as_str).unwrap_or("");
    let mut schema = String::new();
    let mut config_fields = String::new();
    if let Some(map) = body.get("siblings").and_then(Value::as_object) {
        for (name, sibling) in map {
            if name.is_empty() || !name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
                continue;
            }
            let text = sibling.as_str().unwrap_or("");
            schema.push_str(&format!(r#"<{name} type="TextField"/>"#));
            config_fields.push_str(&format!("<{name}>{}</{name}>", xml_text(text)));
        }
    }
    let model_xml = format!(
        r#"<model><mount>//OPNsense/demo</mount><items><field type="{type_name}"/>{schema}</items></model>"#
    );
    let model = match Model::parse(&model_xml) {
        Ok(model) => model,
        Err(err) => return Json(json!({"errorMessage": err.to_string()})),
    };
    let config = format!(
        "<opnsense><OPNsense><demo><field>{}</field>{config_fields}</demo></OPNsense></opnsense>",
        xml_text(value)
    );
    let document = match Document::parse(&config) {
        Ok(document) => document,
        Err(err) => return Json(json!({"errorMessage": err.to_string()})),
    };
    let bound = model.bind(&document);
    let catalog = Catalog::from_document(&document);
    let messages: Vec<String> = model
        .validate_with(&bound, &catalog)
        .into_iter()
        .map(|issue| issue.message)
        .collect();
    let stored = bound
        .nodes
        .iter()
        .find(|(name, _)| name == "field")
        .and_then(|(_, node)| match node {
            NodeValue::Leaf(text) => Some(text.clone()),
            _ => None,
        });
    Json(json!({
        "ok": messages.is_empty(),
        "messages": messages,
        "stored": stored,
    }))
}

fn xml_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn leaf<'a>(nodes: &'a [(String, NodeValue)], name: &str) -> &'a str {
    nodes
        .iter()
        .find(|(node, _)| node == name)
        .and_then(|(_, value)| match value {
            NodeValue::Leaf(text) => Some(text.as_str()),
            _ => None,
        })
        .unwrap_or("")
}

fn natural_cmp(left: &str, right: &str) -> Ordering {
    let left = natural_chunks(&left.to_lowercase());
    let right = natural_chunks(&right.to_lowercase());
    left.cmp(&right)
}

fn natural_chunks(value: &str) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.peek().copied() {
        if ch.is_ascii_digit() {
            let mut number = String::new();
            while chars.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                number.push(chars.next().expect("digit"));
            }
            chunks.push(Chunk::Number(number.parse().unwrap_or(0)));
        } else {
            let mut text = String::new();
            while chars.peek().is_some_and(|ch| !ch.is_ascii_digit()) {
                text.push(chars.next().expect("char"));
            }
            chunks.push(Chunk::Text(text));
        }
    }
    chunks
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Chunk {
    Number(u128),
    Text(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    pub(crate) fn app_on(path: &std::path::Path) -> App {
        let model = Model::parse(include_str!("../../../fixtures/Cron.xml")).unwrap();
        App::new(path.to_path_buf(), model)
    }

    pub(crate) async fn body_json(response: axum::response::Response) -> Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn add_search_and_keep_registered_job() {
        let dir = std::env::temp_dir().join(format!("opn-cron-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(&config, include_str!("../../../fixtures/config.xml")).unwrap();
        let app = app_on(&config);
        let router = app.router();

        let response = router
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/cron/settings/add_job")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"job":{"minutes":"*/5","hours":"*","days":"*","months":"*","weekdays":"*","command":"system remote backup","description":"Five"}}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let added = body_json(response).await;
        assert_eq!(added["result"], "saved");
        let uuid = added["uuid"].as_str().unwrap().to_string();

        let response = router
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/cron/settings/add_job")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"job":{"minutes":"99","description":"bad","command":"x"}}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let rejected = body_json(response).await;
        assert_eq!(rejected["result"], "failed");
        assert!(rejected["validations"]["job.minutes"]
            .as_str()
            .unwrap()
            .contains("0 and 59"));

        let response = router
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri(format!("/api/cron/settings/set_job/{uuid}"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"job":{"description":"Five minutes"}}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let updated = body_json(response).await;
        assert_eq!(updated["result"], "saved");

        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("Five minutes"));
        assert!(text.contains("<hostname>OPNsense</hostname>"));
        assert!(text.contains("Unbound reload"));
        assert!(!text.contains(">bad<"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn category_round_trips_through_the_registered_route() {
        let dir = std::env::temp_dir().join(format!("opn-cat-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(&config, "<opnsense><system><hostname>keep-me</hostname></system></opnsense>").unwrap();
        let model = Model::load_file(
            "/tmp/opnsense-core/src/opnsense/mvc/app/models/OPNsense/Firewall/Category.xml",
        )
        .unwrap();
        let record = grid::suggest_record(&model, "categories.category").expect("sample");
        let app = app_on(&config);
        let response = app
            .router()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/firewall/category/add_item")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"category": record}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved = body_json(response).await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("keep-me"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn privilege_name_is_refused_until_it_is_listed() {
        let dir = std::env::temp_dir().join(format!("opn-priv-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            "<opnsense><system><hostname>keep-me</hostname></system><interfaces><lan><enable>1</enable></lan></interfaces></opnsense>",
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let app = app_on(&config);
        let bad = send(
            &app,
            "POST",
            "/api/auth/group/add",
            r#"{"group":{"name":"ops","gid":"2001","priv":"no-such"}}"#,
        )
        .await;
        assert_eq!(bad["result"], "failed", "{bad}");
        assert!(bad["validations"].to_string().contains("no-such"), "{bad}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let saved = send(
            &app,
            "POST",
            "/api/auth/group/add",
            r#"{"group":{"name":"ops","gid":"2001","priv":"page-all"}}"#,
        )
        .await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let listed = send(&app, "POST", "/api/auth/group/search", "{}").await;
        assert_eq!(listed["rows"][0]["priv"], "page-all", "{listed}");
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("keep-me"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn settings_areas_round_trip_through_their_routes() {
        let cases = [
            ("OPNsense/Auth/Group.xml", "group", "group", "/api/auth/group/add", "/api/auth/group/search"),
            ("OPNsense/Auth/User.xml", "user", "user", "/api/auth/user/add", "/api/auth/user/search"),
            ("OPNsense/TrafficShaper/TrafficShaper.xml", "pipes.pipe", "pipe", "/api/traffic_shaper/settings/add_pipe", "/api/traffic_shaper/settings/search_pipes"),
            ("OPNsense/TrafficShaper/TrafficShaper.xml", "queues.queue", "queue", "/api/traffic_shaper/settings/add_queue", "/api/traffic_shaper/settings/search_queues"),
            ("OPNsense/Firewall/Filter.xml", "rules.rule", "rule", "/api/firewall/filter/add_rule", "/api/firewall/filter/search_rule"),
            ("OPNsense/Firewall/Filter.xml", "snatrules.rule", "rule", "/api/firewall/source_nat/add_rule", "/api/firewall/source_nat/search_rule"),
            ("OPNsense/Firewall/Filter.xml", "onetoone.rule", "rule", "/api/firewall/one_to_one/add_rule", "/api/firewall/one_to_one/search_rule"),
            ("OPNsense/Firewall/Filter.xml", "npt.rule", "rule", "/api/firewall/npt/add_rule", "/api/firewall/npt/search_rule"),
            ("OPNsense/Firewall/DNat.xml", "rule", "rule", "/api/firewall/d_nat/add_rule", "/api/firewall/d_nat/search_rule"),
            ("OPNsense/Firewall/Group.xml", "ifgroupentry", "group", "/api/firewall/group/add_item", "/api/firewall/group/search_item"),
            ("OPNsense/Kea/KeaDhcpv4.xml", "subnets.subnet4", "subnet4", "/api/kea/dhcpv4/add_subnet", "/api/kea/dhcpv4/search_subnet"),
            ("OPNsense/IPsec/Swanctl.xml", "Connections.Connection", "connection", "/api/i_psec/connections/add_connection", "/api/i_psec/connections/search_connection"),
            ("OPNsense/Dnsmasq/Dnsmasq.xml", "hosts", "host", "/api/dnsmasq/settings/add_host", "/api/dnsmasq/settings/search_host"),
            ("OPNsense/Dnsmasq/Dnsmasq.xml", "domainoverrides", "domainoverride", "/api/dnsmasq/settings/add_domain", "/api/dnsmasq/settings/search_domain"),
            ("OPNsense/Dnsmasq/Dnsmasq.xml", "dhcp_tags", "tag", "/api/dnsmasq/settings/add_tag", "/api/dnsmasq/settings/search_tag"),
            ("OPNsense/Dnsmasq/Dnsmasq.xml", "dhcp_ranges", "range", "/api/dnsmasq/settings/add_range", "/api/dnsmasq/settings/search_range"),
            ("OPNsense/Kea/KeaDhcpv6.xml", "subnets.subnet6", "subnet6", "/api/kea/dhcpv6/add_subnet", "/api/kea/dhcpv6/search_subnet"),
            ("OPNsense/IPsec/IPsec.xml", "preSharedKeys.preSharedKey", "preSharedKey", "/api/i_psec/pre_shared_keys/add_item", "/api/i_psec/pre_shared_keys/search_item"),
            ("OPNsense/IPsec/IPsec.xml", "keyPairs.keyPair", "keyPair", "/api/i_psec/key_pairs/add_item", "/api/i_psec/key_pairs/search_item"),
            ("OPNsense/TrafficShaper/TrafficShaper.xml", "rules.rule", "rule", "/api/traffic_shaper/settings/add_rule", "/api/traffic_shaper/settings/search_rules"),
            ("OPNsense/Dnsmasq/Dnsmasq.xml", "dhcp_options", "option", "/api/dnsmasq/settings/add_option", "/api/dnsmasq/settings/search_option"),
            ("OPNsense/Dnsmasq/Dnsmasq.xml", "dhcp_boot", "boot", "/api/dnsmasq/settings/add_boot", "/api/dnsmasq/settings/search_boot"),
            ("OPNsense/DHCRelay/DHCRelay.xml", "relays", "relay", "/api/dhc_relay/settings/add_relay", "/api/dhc_relay/settings/search_relay"),
            ("OPNsense/DHCRelay/DHCRelay.xml", "destinations", "destination", "/api/dhc_relay/settings/add_dest", "/api/dhc_relay/settings/search_dest"),
            ("OPNsense/Radvd/Radvd.xml", "entries", "entries", "/api/radvd/settings/add_entry", "/api/radvd/settings/search_entry"),
            ("OPNsense/Core/Tunables.xml", "item", "sysctl", "/api/core/tunables/add_item", "/api/core/tunables/search_item"),
            ("OPNsense/Monit/Monit.xml", "alert", "alert", "/api/monit/settings/add_alert", "/api/monit/settings/search_alert"),
            ("OPNsense/CaptivePortal/CaptivePortal.xml", "zones.zone", "zone", "/api/captive_portal/settings/add_zone", "/api/captive_portal/settings/search_zones"),
            ("OPNsense/Monit/Monit.xml", "service", "service", "/api/monit/settings/add_service", "/api/monit/settings/search_service"),
            ("OPNsense/Monit/Monit.xml", "test", "test", "/api/monit/settings/add_test", "/api/monit/settings/search_test"),
            ("OPNsense/Routing/Gateways.xml", "gateway_item", "gateway_item", "/api/routing/settings/add_gateway", "/api/routing/settings/search_gateway"),
            ("OPNsense/Routes/Route.xml", "route", "route", "/api/routes/routes/addroute", "/api/routes/routes/searchroute"),
            ("OPNsense/OpenVPN/OpenVPN.xml", "Instances.Instance", "instance", "/api/open_vpn/instances/add", "/api/open_vpn/instances/search"),
            ("OPNsense/OpenVPN/OpenVPN.xml", "StaticKeys.StaticKey", "statickey", "/api/open_vpn/instances/add_static_key", "/api/open_vpn/instances/search_static_key"),
            ("OPNsense/OpenVPN/OpenVPN.xml", "Overwrites.Overwrite", "cso", "/api/open_vpn/client_overwrites/add", "/api/open_vpn/client_overwrites/search"),
        ];
        for (model_path, items, key, url, search) in cases {
            let dir = std::env::temp_dir().join(format!("opn-area-{}", uuid_nonce()));
            std::fs::create_dir_all(&dir).unwrap();
            let config = dir.join("config.xml");
            std::fs::write(
                &config,
                "<opnsense><system><hostname>keep-me</hostname></system><interfaces><lan><enable>1</enable></lan></interfaces><nat><outbound><mode>hybrid</mode></outbound></nat><OPNsense><Kea><dhcp6><general><interfaces>lan</interfaces></general></dhcp6></Kea></OPNsense></opnsense>",
            )
            .unwrap();
            let before = std::fs::read(&config).unwrap();
            let model = Model::load_file(format!(
                "/tmp/opnsense-core/src/opnsense/mvc/app/models/{model_path}"
            ))
            .unwrap_or_else(|err| panic!("{model_path}: {err}"));
            let mut record = grid::suggest_record(&model, items).unwrap_or_else(|err| panic!("{url}: {err}"));
            // Model-level performValidation() rules the generic suggestion cannot know about.
            let extra: &[(&str, &str)] = match url {
                "/api/dnsmasq/settings/add_host" => &[("host", "lab"), ("ip", "192.0.2.1")],
                "/api/dnsmasq/settings/add_range" => &[("end_addr", "192.0.2.20")],
                "/api/dnsmasq/settings/add_option" => &[("option", "6")],
                "/api/kea/dhcpv6/add_subnet" => &[("subnet", "fd00::/64")],
                "/api/monit/settings/add_service" => &[("match", "lab")],
                _ => &[],
            };
            for (name, value) in extra {
                record.insert((*name).to_string(), json!(value));
            }
            let rejected = app_on(&config)
                .router()
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri(url)
                        .header("content-type", "application/json")
                        .body(Body::from(
                            json!({key: {
                                "name": "!!!",
                                "enabled": "nope",
                                "action": "nope",
                                "hostname": "bad host",
                                "host": "bad host",
                                "ip": "not-an-ip",
                                "type": "nope",
                                "tunable": "!!!",
                                "ipprotocol": "nope",
                                "value": "bad\nline"
                            }}).to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            let bad = body_json(rejected).await;
            assert_eq!(bad["result"], "failed", "{url} {bad}");
            assert_eq!(std::fs::read(&config).unwrap(), before, "{url} wrote a rejection");
            let saved_response = app_on(&config)
                .router()
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri(url)
                        .header("content-type", "application/json")
                        .body(Body::from(json!({key: record}).to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            let saved = body_json(saved_response).await;
            assert_eq!(saved["result"], "saved", "{url} {saved}");
            let listed = app_on(&config)
                .router()
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri(search)
                        .header("content-type", "application/json")
                        .body(Body::from("{}"))
                        .unwrap(),
                )
                .await
                .unwrap();
            let listed = body_json(listed).await;
            assert!(listed["rows"].as_array().map(|rows| !rows.is_empty()).unwrap_or(false), "{url} {listed}");
            let text = std::fs::read_to_string(&config).unwrap();
            assert!(text.contains("keep-me"), "{url} {text}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[tokio::test]
    async fn container_settings_round_trip_and_shaper_statistics() {
        let dir = std::env::temp_dir().join(format!("opn-container-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>keep-me</hostname><domain>lab</domain>
            <group><name>admins</name><gid>1999</gid></group>
            <authserver><name>Local</name><type>local</type></authserver>
            </system><interfaces><lan><enable>1</enable></lan></interfaces></opnsense>"#,
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let app = app_on(&config);

        let ddns = send(&app, "GET", "/api/kea/ddns/get", "").await;
        assert_eq!(ddns["ddns"]["general"]["server_ip"], "127.0.0.1", "{ddns}");
        assert_eq!(ddns["ddns"]["general"]["server_port"], "53001", "{ddns}");
        let bad_ddns = send(
            &app,
            "POST",
            "/api/kea/ddns/set",
            r#"{"ddns":{"general":{"server_ip":"not-an-ip","server_port":"53001","enabled":"1"}}}"#,
        )
        .await;
        assert_eq!(bad_ddns["result"], "failed", "{bad_ddns}");
        assert!(bad_ddns["validations"].to_string().contains("server_ip"), "{bad_ddns}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let saved_ddns = send(
            &app,
            "POST",
            "/api/kea/ddns/set",
            r#"{"ddns":{"general":{"enabled":"1","server_ip":"192.0.2.53","server_port":"5353"}}}"#,
        )
        .await;
        assert_eq!(saved_ddns["result"], "saved", "{saved_ddns}");
        let ddns = send(&app, "GET", "/api/kea/ddns/get", "").await;
        assert_eq!(ddns["ddns"]["general"]["server_ip"], "192.0.2.53", "{ddns}");
        assert_eq!(ddns["ddns"]["general"]["server_port"], "5353", "{ddns}");
        assert_eq!(ddns["ddns"]["general"]["enabled"], "1", "{ddns}");

        let ipsec = send(&app, "GET", "/api/i_psec/settings/get", "").await;
        assert_eq!(ipsec["ipsec"]["charon"]["threads"], "16", "{ipsec}");
        let bad_ipsec = send(
            &app,
            "POST",
            "/api/i_psec/settings/set",
            r#"{"ipsec":{"general":{"user_source":"no-such","local_group":"99999","passthrough_networks":"not-a-net"},"charon":{"threads":"0"}}}"#,
        )
        .await;
        assert_eq!(bad_ipsec["result"], "failed", "{bad_ipsec}");
        assert!(bad_ipsec["validations"].to_string().contains("no-such"), "{bad_ipsec}");
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(!text.contains("no-such"), "{text}");
        assert!(text.contains("keep-me"), "{text}");
        let saved_ipsec = send(
            &app,
            "POST",
            "/api/i_psec/settings/set",
            r#"{"ipsec":{"general":{"preferred_oldsa":"1","user_source":"Local","local_group":"1999"},"charon":{"threads":"32"}}}"#,
        )
        .await;
        assert_eq!(saved_ipsec["result"], "saved", "{saved_ipsec}");
        let ipsec = send(&app, "GET", "/api/i_psec/settings/get", "").await;
        assert_eq!(ipsec["ipsec"]["charon"]["threads"], "32", "{ipsec}");
        assert_eq!(ipsec["ipsec"]["general"]["preferred_oldsa"], "1", "{ipsec}");
        assert_eq!(ipsec["ipsec"]["general"]["user_source"], "Local", "{ipsec}");
        assert_eq!(ipsec["ipsec"]["general"]["local_group"], "1999", "{ipsec}");
        assert!(ipsec["ipsec"].get("keyPairs").is_none(), "{ipsec}");

        let dns = send(&app, "GET", "/api/dnsmasq/settings/get", "").await;
        assert_eq!(dns["dnsmasq"]["dhcp"]["%domain"], "lab", "{dns}");
        let bad_dns = send(
            &app,
            "POST",
            "/api/dnsmasq/settings/set",
            r#"{"dnsmasq":{"port":"999999"}}"#,
        )
        .await;
        assert_eq!(bad_dns["result"], "failed", "{bad_dns}");
        let saved_dns = send(
            &app,
            "POST",
            "/api/dnsmasq/settings/set",
            r#"{"dnsmasq":{"enable":"1","port":"5353"}}"#,
        )
        .await;
        assert_eq!(saved_dns["result"], "saved", "{saved_dns}");
        let dns = send(&app, "GET", "/api/dnsmasq/settings/get", "").await;
        assert_eq!(dns["dnsmasq"]["port"], "5353", "{dns}");
        assert_eq!(dns["dnsmasq"]["enable"], "1", "{dns}");
        assert_eq!(dns["dnsmasq"]["dhcp"]["%domain"], "lab", "{dns}");

        // The firewall area answers shaper statistics live from configd `shaper stats`:
        // without a configd socket it fails, and a POST fails as in PHP.
        let stats = send(&app, "GET", "/api/traffic_shaper/service/statistics", "").await;
        assert_eq!(stats["status"], "failed", "{stats}");
        let posted = send(&app, "POST", "/api/traffic_shaper/service/statistics", "{}").await;
        assert_eq!(posted["status"], "failed", "{posted}");
        let saved_pipe = send(
            &app,
            "POST",
            "/api/traffic_shaper/settings/add_pipe",
            r#"{"pipe":{"number":"1","enabled":"1","bandwidth":"10","bandwidthMetric":"Mbit","mask":"none","description":"lab-pipe","codel_enable":"0","codel_ecn_enable":"0","pie_enable":"0"}}"#,
        )
        .await;
        assert_eq!(saved_pipe["result"], "saved", "{saved_pipe}");
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("keep-me"), "{text}");
        assert!(text.contains("lab"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn wireless_tunables_and_vti_follow_their_routes() {
        use std::io::{Read, Write};
        let dir = std::env::temp_dir().join(format!("opn-wlan-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            "<opnsense><system><hostname>keep-me</hostname></system><interfaces><lan><enable>1</enable></lan></interfaces></opnsense>",
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let app = app_on(&config);
        // Wireless clones follow interfaces_wireless.php (26.7): no adapter, no clone.
        let bad = send(
            &app,
            "POST",
            "/api/interfaces/wireless_settings/set_item",
            r#"{"clone":{"if":"nope","mode":"bss"}}"#,
        )
        .await;
        assert_eq!(bad["result"], "failed", "{bad}");
        assert_eq!(std::fs::read(&config).unwrap(), before);

        let vti_bad = send(
            &app,
            "POST",
            "/api/i_psec/vti/add",
            r#"{"vti":{"enabled":"1","reqid":"1","tunnel_local":"not-an-ip","tunnel_remote":"192.0.2.2"}}"#,
        )
        .await;
        assert_eq!(vti_bad["result"], "failed", "{vti_bad}");
        let vti = send(
            &app,
            "POST",
            "/api/i_psec/vti/add",
            r#"{"vti":{"enabled":"1","reqid":"1","tunnel_local":"192.0.2.1","tunnel_remote":"192.0.2.2"}}"#,
        )
        .await;
        assert_eq!(vti["result"], "saved", "{vti}");
        let vtis = send(&app, "POST", "/api/i_psec/vti/search", "{}").await;
        assert_eq!(vtis["rows"][0]["reqid"], "1", "{vtis}");

        let path = std::env::temp_dir().join(format!("opn-tun-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let recorded = std::thread::spawn(move || {
            let mut events = Vec::new();
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
                let mut buf = [0u8; 64];
                let size = stream.read(&mut buf).unwrap_or(0);
                stream.write_all(b"ok\0\0\0").unwrap();
                events.push(String::from_utf8_lossy(&buf[..size]).trim_end_matches('\0').to_string());
            }
            events
        });
        let router = App::with_socket(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let applied = send(&router, "POST", "/api/core/tunables/reconfigure", "{}").await;
        assert_eq!(applied["status"], "ok", "{applied}");
        assert_eq!(
            recorded.join().unwrap(),
            vec!["service restart 'login'".to_string(), "service restart 'sysctl'".to_string()]
        );
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("keep-me"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn feature_helpers_and_interface_devices_round_trip() {
        let dir = std::env::temp_dir().join(format!("opn-dev-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            "<opnsense><system><hostname>keep-me</hostname></system><interfaces><lan><enable>1</enable></lan></interfaces></opnsense>",
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let app = app_on(&config);

        let bad_acl = send(
            &app,
            "POST",
            "/api/unbound/settings/add_acl",
            r#"{"acl":{"enabled":"1","name":"lab","action":"allow","networks":"not-a-net"}}"#,
        )
        .await;
        assert_eq!(bad_acl["result"], "failed", "{bad_acl}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let acl = send(
            &app,
            "POST",
            "/api/unbound/settings/add_acl",
            r#"{"acl":{"enabled":"1","name":"lab","action":"allow","networks":"192.0.2.0/24"}}"#,
        )
        .await;
        assert_eq!(acl["result"], "saved", "{acl}");
        let acls = send(&app, "POST", "/api/unbound/settings/search_acl", "{}").await;
        assert_eq!(acls["rows"][0]["name"], "lab", "{acls}");
        let removed_acl = send(
            &app,
            "POST",
            &format!("/api/unbound/settings/del_acl/{}", acl["uuid"].as_str().unwrap()),
            "{}",
        )
        .await;
        assert_eq!(removed_acl["result"], "deleted", "{removed_acl}");

        let bad_dot = send(
            &app,
            "POST",
            "/api/unbound/settings/add_dot",
            r#"{"dot":{"enabled":"1","type":"forward","server":"not a server","port":"853","forward_tcp_upstream":"0","forward_first":"0"}}"#,
        )
        .await;
        assert_eq!(bad_dot["result"], "failed", "{bad_dot}");
        let dot = send(
            &app,
            "POST",
            "/api/unbound/settings/add_dot",
            r#"{"dot":{"enabled":"1","type":"forward","server":"192.0.2.54","port":"853","forward_tcp_upstream":"0","forward_first":"0","description":"tls"}}"#,
        )
        .await;
        assert_eq!(dot["result"], "saved", "{dot}");
        let dots = send(&app, "POST", "/api/unbound/settings/search_dot", "{}").await;
        assert_eq!(dots["rows"][0]["type"], "dot", "{dots}");
        assert_eq!(dots["rows"][0]["server"], "192.0.2.54", "{dots}");
        let forwards = send(&app, "POST", "/api/unbound/settings/search_forward", "{}").await;
        assert!(
            forwards["rows"].as_array().unwrap().iter().all(|row| row["type"] == "forward"),
            "{forwards}"
        );
        let dropped = send(
            &app,
            "POST",
            &format!("/api/unbound/settings/del_dot/{}", dot["uuid"].as_str().unwrap()),
            "{}",
        )
        .await;
        assert_eq!(dropped["result"], "deleted", "{dropped}");
        let gone = send(&app, "POST", "/api/unbound/settings/search_dot", "{}").await;
        assert_eq!(gone["rowCount"], 0, "{gone}");

        let peer = send(
            &app,
            "POST",
            "/api/wireguard/client/get_client_builder",
            r#"{"client":{"pubkey":"HIgo9xNzJMWLKASShiTqIybxZ0U3wGLiUeJ1PKf8ykw=","tunneladdress":"10.10.10.2/32"}}"#,
        )
        .await;
        // The VPN area answers with PHP's getBase('configbuilder') defaults.
        assert!(peer["configbuilder"]["pubkey"].is_string(), "{peer}");
        let added = send(
            &app,
            "POST",
            "/api/wireguard/client/add_client",
            r#"{"client":{"enabled":"1","name":"phone","pubkey":"HIgo9xNzJMWLKASShiTqIybxZ0U3wGLiUeJ1PKf8ykw=","tunneladdress":"10.10.10.2/32"}}"#,
        )
        .await;
        assert_eq!(added["result"], "saved", "{added}");
        let peers = send(&app, "POST", "/api/wireguard/client/search_client", "{}").await;
        assert_eq!(peers["rows"][0]["name"], "phone", "{peers}");
        let removed = send(
            &app,
            "POST",
            &format!("/api/wireguard/client/del_client/{}", added["uuid"].as_str().unwrap()),
            "{}",
        )
        .await;
        assert_eq!(removed["result"], "deleted", "{removed}");

        let destination = send(
            &app,
            "POST",
            "/api/syslog/settings/add_destination",
            r#"{"destination":{"enabled":"1","transport":"udp4","hostname":"192.0.2.10","port":"514","description":"lab"}}"#,
        )
        .await;
        assert_eq!(destination["result"], "saved", "{destination}");
        let uuid = destination["uuid"].as_str().unwrap();
        let fetched = send(&app, "GET", &format!("/api/syslog/settings/get_destination/{uuid}"), "").await;
        assert_eq!(fetched["destination"]["hostname"], "192.0.2.10", "{fetched}");
        // jQuery's default form encoding works as PHP's $_POST does.
        let form = axum::http::Request::builder()
            .method("POST")
            .uri(format!("/api/syslog/settings/set_destination/{uuid}"))
            .header("content-type", "application/x-www-form-urlencoded; charset=UTF-8")
            .body(Body::from("destination%5Bhostname%5D=192.0.2.11&destination[description]=form+post"))
            .unwrap();
        let saved = body_json(app.clone().router().oneshot(form).await.unwrap()).await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let fetched = send(&app, "GET", &format!("/api/syslog/settings/get_destination/{uuid}"), "").await;
        assert_eq!((fetched["destination"]["hostname"].as_str(), fetched["destination"]["description"].as_str()), (Some("192.0.2.11"), Some("form post")), "{fetched}");
        let toggled = send(&app, "POST", &format!("/api/syslog/settings/toggle_destination/{uuid}"), "{}").await;
        assert_eq!(toggled["result"], "Disabled", "toggleBase reports the new state: {toggled}");
        let fetched = send(&app, "GET", &format!("/api/syslog/settings/get_destination/{uuid}"), "").await;
        assert_eq!(fetched["destination"]["enabled"], "0", "{fetched}");

        let devices = [
            ("/api/interfaces/tap_settings/add_item", "/api/interfaces/tap_settings/search_item", "tap", r#"{"description":"bad\nname"}"#, r#"{"description":"lab"}"#, "description", "lab"),
        ];
        for (add, search, key, bad_body, good_body, field, expect) in devices {
            let rejected = send(&app, "POST", add, &format!(r#"{{"{key}":{bad_body}}}"#)).await;
            assert_eq!(rejected["result"], "failed", "{add} {rejected}");
            let saved = send(&app, "POST", add, &format!(r#"{{"{key}":{good_body}}}"#)).await;
            assert_eq!(saved["result"], "saved", "{add} {saved}");
            let listed = send(&app, "POST", search, "{}").await;
            assert_eq!(listed["rows"][0][field], expect, "{search} {listed}");
        }
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("keep-me"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn openvpn_vouchers_and_legacy_gateway_tiers() {
        let dir = std::env::temp_dir().join(format!("opn-ovpn-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>keep-me</hostname>
            <authserver><name>Guests</name><type>voucher</type></authserver>
            </system><interfaces><lan><enable>1</enable></lan></interfaces>
            <gateways>
            <gateway_group uuid="11111111-1111-4111-8111-111111111111">
                <name>LAB</name><item>WAN_GW|1</item><item>WAN_GW2|2</item><trigger>down</trigger>
            </gateway_group>
            </gateways></opnsense>"#,
        )
        .unwrap();
        let app = app_on(&config);
        let groups = send(&app, "POST", "/api/routing/group_settings/search", "{}").await;
        let group = groups["rows"].as_array().and_then(|rows| rows.iter().find(|row| row["name"] == "LAB"));
        let group = group.unwrap_or_else(|| panic!("{groups}"));
        assert_eq!(group["item"], "WAN_GW", "{group}");
        assert_eq!(group["item2"], "WAN_GW2", "{group}");

        // Vouchers are answered by the Services area (the PHP Voucher connector), under both module spellings.
        for uri in ["/api/captive_portal/voucher/list_providers", "/api/captiveportal/voucher/list_providers"] {
            let providers = send(&app, "GET", uri, "").await;
            assert!(providers.is_array(), "{uri}: {providers}");
        }
        let model = Model::load_file("/tmp/opnsense-core/src/opnsense/mvc/app/models/OPNsense/OpenVPN/OpenVPN.xml").unwrap();
        let mut record = grid::suggest_record(&model, "Instances.Instance").expect("instance");
        record.insert("description".into(), Value::String("lab".into()));
        record.insert("role".into(), Value::String("server".into()));
        let saved = send(&app, "POST", "/api/open_vpn/instances/add", &json!({"instance": record}).to_string()).await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let instances = send(&app, "POST", "/api/open_vpn/instances/search", "{}").await;
        let vpnid = instances["rows"][0]["vpnid"].as_str().unwrap().to_string();
        let export = send(&app, "GET", "/api/open_vpn/export/providers", "").await;
        assert_eq!(export[&vpnid]["description"], "lab", "{export}");
        let download = send(&app, "GET", &format!("/api/open_vpn/export/download/{vpnid}"), "").await;
        assert_eq!(download["status"], "ok", "{download}");
        assert!(download["content"].as_str().unwrap().contains("lab"), "{download}");
        let missing = send(&app, "GET", "/api/open_vpn/export/download/missing", "").await;
        assert_eq!(missing["status"], "failed", "{missing}");
        let small = send(
            &app,
            "POST",
            "/api/open_vpn/instances/add",
            r#"{"instance":{"enabled":"1","vpnid":"2","role":"server","dev_type":"tun","topology":"subnet","description":"lab"}}"#,
        )
        .await;
        assert_eq!(small["result"], "saved", "{small}");
        let neighbor = send(
            &app,
            "POST",
            "/api/interfaces/neighbor_settings/add_item",
            r#"{"neighbor":{"etheraddr":"aa:bb:cc:dd:ee:ff","ipaddress":"192.0.2.10","descr":"lab"}}"#,
        )
        .await;
        assert_eq!(neighbor["result"], "saved", "{neighbor}");
        let sessions = send(&app, "GET", "/api/open_vpn/service/search_sessions", "").await;
        let expected: Value = serde_json::from_str(&std::fs::read_to_string(format!("{}/../../fixtures/status/openvpn-sessions.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
        assert_eq!(sessions, expected);
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("keep-me"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn pool_gateway_monit_and_ids_follow_the_model() {
        let dir = std::env::temp_dir().join(format!("opn-more-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            "<opnsense><system><hostname>keep-me</hostname></system><interfaces><lan><enable>1</enable></lan></interfaces></opnsense>",
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let app = app_on(&config);
        let outside = send(
            &app,
            "POST",
            "/api/kea/dhcpv4/add_subnet",
            r#"{"subnet4":{"subnet":"192.0.2.0/24","pools":"10.0.0.10-10.0.0.20","match-client-id":"1","option_data_autocollect":"1"}}"#,
        )
        .await;
        assert_eq!(outside["result"], "failed", "{outside}");
        assert!(outside["validations"].to_string().contains("not in specified subnet"), "{outside}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let inside = send(
            &app,
            "POST",
            "/api/kea/dhcpv4/add_subnet",
            r#"{"subnet4":{"subnet":"192.0.2.0/24","pools":"192.0.2.10-192.0.2.20","match-client-id":"1","option_data_autocollect":"1"}}"#,
        )
        .await;
        assert_eq!(inside["result"], "saved", "{inside}");
        let listed = send(&app, "POST", "/api/kea/dhcpv4/search_subnet", "{}").await;
        assert!(listed["rows"].to_string().contains("192.0.2.10-192.0.2.20"), "{listed}");

        let bad_gw = send(
            &app,
            "POST",
            "/api/routing/settings/add_gateway",
            r#"{"gateway_item":{"name":"!!!","interface":"lan","gateway":"not-an-ip"}}"#,
        )
        .await;
        assert_eq!(bad_gw["result"], "failed", "{bad_gw}");
        let saved_gw = send(
            &app,
            "POST",
            "/api/routing/settings/add_gateway",
            r#"{"gateway_item":{"disabled":"0","name":"WAN_GW","interface":"lan","ipprotocol":"inet","gateway":"192.0.2.1","monitor_disable":"1","priority":"255","weight":"1"}}"#,
        )
        .await;
        assert_eq!(saved_gw["result"], "saved", "{saved_gw}");
        let gateways = send(&app, "POST", "/api/routing/settings/search_gateway", "{}").await;
        let row = gateways["rows"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["name"] == "WAN_GW"))
            .cloned()
            .expect("gateway");
        let recorded: Value = serde_json::from_str(
            &std::fs::read_to_string(format!(
                "{}/../../fixtures/status/gateway-status.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap(),
        )
        .unwrap();
        // searchGatewayAction: no `<if>` on lan means "No interface attached"; no dpinger status is "~".
        let _ = recorded;
        assert_eq!(row["status"], "No interface attached", "{row}");
        assert_eq!(row["delay"], "~", "{row}");

        let general = send(&app, "GET", "/api/monit/settings/get_general", "").await;
        assert_eq!(general["result"], "ok", "{general}");
        assert_eq!(general["monit"]["interval"], "120", "{general}");
        let bad_monit = send(
            &app,
            "POST",
            "/api/monit/settings/set",
            r#"{"monit":{"general":{"interval":"999999"}}}"#,
        )
        .await;
        assert_eq!(bad_monit["result"], "failed", "{bad_monit}");
        let saved_monit = send(
            &app,
            "POST",
            "/api/monit/settings/set",
            r#"{"monit":{"general":{"interval":"30"}}}"#,
        )
        .await;
        assert_eq!(saved_monit["result"], "saved", "{saved_monit}");
        let general = send(&app, "GET", "/api/monit/settings/get_general", "").await;
        assert_eq!(general["monit"]["interval"], "30", "{general}");
        // PHP setNodes() ignores keys that are not model nodes: a flat post changes nothing.
        let flat = send(&app, "POST", "/api/monit/settings/set", r#"{"monit":{"interval":"45"}}"#).await;
        assert_eq!(flat["result"], "saved", "{flat}");
        let general = send(&app, "GET", "/api/monit/settings/get_general", "").await;
        assert_eq!(general["monit"]["interval"], "30", "{general}");

        let bad_ids = send(
            &app,
            "POST",
            "/api/ids/settings/set",
            r#"{"ids":{"general":{"interfaces":"no-such","homenet":"not-a-net"}}}"#,
        )
        .await;
        assert_eq!(bad_ids["result"], "failed", "{bad_ids}");
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(!text.contains("no-such"), "{text}");
        let saved_ids = send(
            &app,
            "POST",
            "/api/ids/settings/set",
            r#"{"ids":{"general":{"enabled":"1","interfaces":"lan"}}}"#,
        )
        .await;
        assert_eq!(saved_ids["result"], "saved", "{saved_ids}");
        let ids = send(&app, "GET", "/api/ids/settings/get", "").await;
        assert_eq!(ids["ids"]["general"]["interfaces"]["lan"]["selected"], 1, "{ids}");
        // query_alerts asks configd (`ids query alerts`); without a socket PHP answers [].
        let alerts = send(&app, "POST", "/api/ids/service/query_alerts", "{}").await;
        assert_eq!(alerts, json!([]));
        let empty = send(&app, "GET", "/api/ids/service/query_alerts", "").await;
        assert_eq!(empty, json!([]));
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("keep-me"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ids_policy_and_gateway_group_reject_unknown_names() {
        let dir = std::env::temp_dir().join(format!("opn-ids-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>keep-me</hostname></system>
            <gateway_item uuid="11111111-1111-4111-8111-111111111111"><name>WAN_GW</name></gateway_item>
            </opnsense>"#,
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let app = app_on(&config);

        let rejected = app.clone().router().oneshot(
            axum::http::Request::builder()
                .method("POST")
                .uri("/api/ids/settings/add_policy")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"policy":{"enabled":"1","content":"nope.nope","new_action":"alert","description":"bad"}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
        let bad = body_json(rejected).await;
        assert_eq!(bad["result"], "failed", "{bad}");
        assert!(
            bad["validations"].to_string().contains("Policy rule not found"),
            "{bad}"
        );
        assert_eq!(std::fs::read(&config).unwrap(), before);

        let saved = app.clone().router().oneshot(
            axum::http::Request::builder()
                .method("POST")
                .uri("/api/ids/settings/add_policy")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"policy":{"enabled":"1","content":"classtype.trojan-activity","new_action":"alert","description":"lab"}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
        let ok = body_json(saved).await;
        assert_eq!(ok["result"], "saved", "{ok}");

        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("keep-me"), "{text}");
        let before_group = std::fs::read(&config).unwrap();
        let unknown = app.clone().router().oneshot(
            axum::http::Request::builder()
                .method("POST")
                .uri("/api/routing/group_settings/add")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"gateway_group":{"name":"LAB","trigger":"down","item":"NOPE"}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
        let group_bad = body_json(unknown).await;
        assert_eq!(group_bad["result"], "failed", "{group_bad}");
        assert!(
            group_bad["validations"].to_string().contains("NOPE"),
            "{group_bad}"
        );
        assert_eq!(std::fs::read(&config).unwrap(), before_group);

        let known = app.router().oneshot(
            axum::http::Request::builder()
                .method("POST")
                .uri("/api/routing/group_settings/add")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"gateway_group":{"name":"LAB","trigger":"down","item":"WAN_GW"}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
        let group_ok = body_json(known).await;
        assert_eq!(group_ok["result"], "saved", "{group_ok}");
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("WAN_GW"), "{text}");
        assert!(text.contains(">LAB<") || text.contains(">LAB</name>"), "{text}");
        assert!(text.contains("keep-me"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn activity_fixture_and_reboot_event_do_not_touch_the_host() {
        use std::io::{Read, Write};
        let dir = std::env::temp_dir().join(format!("opn-status-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(&config, "<opnsense><system><hostname>keep-me</hostname></system></opnsense>").unwrap();
        let app = app_on(&config);
        let response = app.clone().router().oneshot(
            axum::http::Request::builder()
                .method("GET")
                .uri("/api/diagnostics/activity/get_activity")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
        let activity = body_json(response).await;
        // ActivityController reads `system diag activity json`; without configd that is PHP's empty reply.
        assert_eq!(activity, json!([]), "{activity}");

        let path = std::env::temp_dir().join(format!("opn-power-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let recorded = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
            let mut buf = [0u8; 64];
            let size = stream.read(&mut buf).unwrap_or(0);
            stream.write_all(b"ok\n\n").unwrap();
            buf[..size].to_vec()
        });
        let router = App::with_socket(config, Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), path).router();
        let response = router
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/core/system/reboot")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let body = body_json(response).await;
        assert_eq!(body["status"], "ok", "{body}");
        assert_eq!(recorded.join().unwrap(), b"&system reboot");

        let path = std::env::temp_dir().join(format!("opn-halt-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let recorded = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
            let mut buf = [0u8; 64];
            let size = stream.read(&mut buf).unwrap_or(0);
            stream.write_all(b"ok\0\0\0").unwrap();
            buf[..size].to_vec()
        });
        let router = App::with_socket(
            dir.join("config.xml"),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        )
        .router();
        let halted = router
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/core/system/halt")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(body_json(halted).await["status"], "ok");
        assert_eq!(recorded.join().unwrap(), b"&system halt");

        let path = std::env::temp_dir().join(format!("opn-off-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let recorded = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
            let mut buf = [0u8; 64];
            let size = stream.read(&mut buf).unwrap_or(0);
            stream.write_all(b"ok\0\0\0").unwrap();
            buf[..size].to_vec()
        });
        let router = App::with_socket(
            dir.join("config.xml"),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        )
        .router();
        let off = router
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/core/firmware/poweroff")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(body_json(off).await["status"], "ok");
        // FirmwareController::poweroffAction runs the event detached.
        assert_eq!(recorded.join().unwrap(), b"&firmware poweroff");
        let text = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(text.contains("keep-me"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn fixture_reads_and_firewall_apply_match_the_recorded_event() {
        use std::io::{Read, Write};
        let dir = std::env::temp_dir().join(format!("opn-read-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            "<opnsense><system><hostname>keep-me</hostname></system></opnsense>",
        )
        .unwrap();
        let app = app_on(&config);
        let reads = [
            ("/api/core/firmware/license", "license.json"),
            ("/api/unbound/overview/totals", "unbound-overview.json"),
            ("/api/diagnostics/system/system_information", "system-info.json"),
            ("/api/i_psec/sessions/search_phase1", "ipsec-phase1.json"),
            ("/api/i_psec/sad/search", "ipsec-sad.json"),
            ("/api/i_psec/spd/search", "ipsec-spd.json"),
            ("/api/i_psec/leases/search", "ipsec-leases.json"),
            ("/api/open_vpn/service/search_sessions", "openvpn-sessions.json"),
        ];
        for (url, file) in reads {
            let response = app.clone().router().oneshot(
                axum::http::Request::builder()
                    .method("GET")
                    .uri(url)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
            let body = body_json(response).await;
            let expected: Value = serde_json::from_str(
                &std::fs::read_to_string(format!(
                    "{}/../../fixtures/status/{file}",
                    env!("CARGO_MANIFEST_DIR")
                ))
                .unwrap(),
            )
            .unwrap();
            assert_eq!(body, expected, "{url}");
        }
        let dashboard = send(&app, "GET", "/api/core/dashboard/get_dashboard", "").await;
        let widgets = dashboard["dashboard"]["widgets"].as_array().expect("widgets");
        assert!(widgets.iter().any(|widget| widget["id"] == "systeminformation"), "{dashboard}");
        // ARP/NDP/routes/netstat and the ping/capture job lists are read live from
        // configd now (areas::interfaces); they are no longer fixtures.

        let path = std::env::temp_dir().join(format!("opn-apply-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let recorded = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(2)))
                .unwrap();
            let mut buf = [0u8; 128];
            let size = stream.read(&mut buf).unwrap_or(0);
            stream.write_all(b"ok\n\n").unwrap();
            buf[..size].to_vec()
        });
        let router = App::with_socket(
            config,
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        )
        .router();
        let response = router
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/firewall/filter_base/reconfigure")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let body = body_json(response).await;
        assert_eq!(body["status"], "ok", "{body}");
        assert_eq!(body["event"], "filter reload skip_alias");
        assert_eq!(recorded.join().unwrap(), b"filter reload skip_alias");
        let rendered =
            std::fs::read_to_string(dir.join("render/filter-reload-skip_alias.txt")).unwrap();
        assert!(rendered.starts_with("# pf rules\n"), "{rendered}");
        assert!(rendered.contains("keep-me"), "{rendered}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    pub(crate) async fn send(app: &App, method: &str, uri: &str, body: &str) -> Value {
        send_as(app, method, uri, body, None).await
    }

    pub(crate) async fn send_as(app: &App, method: &str, uri: &str, body: &str, token: Option<&str>) -> Value {
        let mut builder = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json");
        // An API client, as our UI is: PHP answers clients that send an
        // Authorization header with raw JSON (an empty bearer is no session).
        builder = builder.header("authorization", format!("Bearer {}", token.unwrap_or("")));
        let response = app
            .clone()
            .router()
            .oneshot(builder.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        body_json(response).await
    }

    /// One request with optional bearer and cookie headers; status and JSON body.
    async fn raw_request(app: &App, method: &str, uri: &str, body: &str, token: Option<&str>, cookie: Option<&str>) -> (StatusCode, Value, Option<String>) {
        let mut builder = axum::http::Request::builder().method(method).uri(uri).header("content-type", "application/json");
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        if let Some(cookie) = cookie {
            builder = builder.header("cookie", cookie);
        }
        let response = app.clone().router().oneshot(builder.body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let set_cookie = response.headers().get("set-cookie").and_then(|value| value.to_str().ok()).map(str::to_string);
        (status, body_json(response).await, set_cookie)
    }

    #[tokio::test]
    async fn acl_checks_each_request_against_the_privilege_patterns() {
        let dir = std::env::temp_dir().join(format!("opn-acl-pages-{}", uuid_nonce()));
        let models = dir.join("models");
        std::fs::create_dir_all(models.join("OPNsense/Core/ACL")).unwrap();
        std::fs::write(
            models.join("OPNsense/Core/ACL/ACL.xml"),
            "<acl><user-config-readonly><name>System: Deny config write</name></user-config-readonly><page-system-login-logout><name>Lobby: Dashboard</name><patterns><pattern>index.php*</pattern><pattern>ui/core/dashboard</pattern><pattern>api/core/dashboard/*</pattern></patterns></page-system-login-logout><page-system-general-setup><name>System: Settings: General</name><patterns><pattern>ui/core/system/general</pattern><pattern>api/core/system/general*</pattern></patterns></page-system-general-setup><page-all><name>WebCfg - All pages</name><patterns><pattern>*</pattern></patterns></page-all></acl>",
        )
        .unwrap();
        MODELS_OVERRIDE.with(|cell| *cell.borrow_mut() = Some(models.clone()));
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>fw</hostname><domain>lab</domain><timezone>Etc/UTC</timezone><group><name>admins</name><member>0</member><priv>page-all</priv></group><group><name>auditors</name><member>2001</member><priv>page-all,user-config-readonly</priv></group><user><uid>0</uid><name>root</name><password>secret-pass</password></user><user><uid>2000</uid><name>ada</name><password>secret-pass</password><priv>page-system-login-logout</priv><dashboard/></user><user><uid>2001</uid><name>carl</name><password>secret-pass</password></user></system></opnsense>"#,
        )
        .unwrap();
        let app = App::enforced(config.clone(), Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), dir.join("missing.sock"), None);
        let login = |name: &'static str| {
            let app = app.clone();
            async move {
                let (_, body, cookie) = raw_request(&app, "POST", "/api/core/auth/login", &format!(r#"{{"username":"{name}","password":"secret-pass"}}"#), None, None).await;
                let token = body["token"].as_str().unwrap().to_string();
                (token, cookie.unwrap_or_default())
            }
        };

        // No session: GETs are refused like POSTs.
        let (status, body, _) = raw_request(&app, "GET", "/api/core/system/general", "", None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["status_msg"], "authentication required", "{body}");

        let (ada, cookie) = login("ada").await;
        assert_eq!(ada.len(), 64, "random hex token");
        assert!(cookie.starts_with(&format!("opn_session={ada};")) && cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"), "{cookie}");
        // page-system-login-logout covers the dashboard (GET and POST, with or without a trailing slash) ...
        let layout = r#"{"options":{},"widgets":[{"id":"cpu","x":0,"y":0,"w":2,"h":2}]}"#;
        let (status, saved, _) = raw_request(&app, "POST", "/api/core/dashboard/save_widgets", layout, Some(&ada), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(saved, json!({"result": "saved"}));
        let (_, saved, _) = raw_request(&app, "POST", "/api/core/dashboard/save_widgets/", layout, Some(&ada), None).await;
        assert_eq!(saved, json!({"result": "saved"}));
        let (status, _, _) = raw_request(&app, "GET", "/api/core/dashboard/get_dashboard", "", Some(&ada), None).await;
        assert_eq!(status, StatusCode::OK);
        // ... but not the general settings, read or write.
        let (status, body, _) = raw_request(&app, "GET", "/api/core/system/general", "", Some(&ada), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["status_msg"], "privilege denied", "{body}");
        let before = std::fs::read(&config).unwrap();
        let (status, _, _) = raw_request(&app, "POST", "/api/core/system/general", r#"{"general":{"hostname":"x"}}"#, Some(&ada), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(std::fs::read(&config).unwrap(), before);
        // The session cookie stands in for the header on GETs only (EventSource, downloads).
        let jar = format!("theme=dark; opn_session={ada}");
        let (status, _, _) = raw_request(&app, "GET", "/api/core/dashboard/get_dashboard", "", None, Some(&jar)).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, _) = raw_request(&app, "POST", "/api/core/dashboard/save_widgets", layout, None, Some(&jar)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "a cross-site form cannot write with the cookie alone");

        // page-all through a group; trailing slashes route like PHP's router.
        let (root, _) = login("root").await;
        let (status, general, _) = raw_request(&app, "GET", "/api/core/system/general/", "", Some(&root), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(general["general"]["hostname"], "fw", "{general}");

        // user-config-readonly: reads pass, the save is refused when it would be stored.
        let (carl, _) = login("carl").await;
        let (status, general, _) = raw_request(&app, "GET", "/api/core/system/general", "", Some(&carl), None).await;
        assert_eq!(status, StatusCode::OK, "{general}");
        let before = std::fs::read(&config).unwrap();
        let (_, refused, _) = raw_request(&app, "POST", "/api/core/system/general", r#"{"general":{"hostname":"changed","domain":"lab","timezone":"Etc/UTC"}}"#, Some(&carl), None).await;
        assert!(refused.to_string().contains("User carl denied for write access (user-config-readonly set)"), "{refused}");
        assert_eq!(std::fs::read(&config).unwrap(), before);

        // Logout drops the session and clears the cookie.
        let (_, out, clear) = raw_request(&app, "POST", "/api/core/auth/logout", &format!(r#"{{"token":"{ada}"}}"#), None, None).await;
        assert_eq!(out["status"], "ok");
        assert!(clear.unwrap_or_default().contains("Max-Age=0"));
        let (status, _, _) = raw_request(&app, "GET", "/api/core/dashboard/get_dashboard", "", Some(&ada), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        MODELS_OVERRIDE.with(|cell| *cell.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn empty_path_segments_route_like_php() {
        let dir = std::env::temp_dir().join(format!("opn-slash-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(&config, "<opnsense><system><hostname>fw</hostname><domain>lab</domain></system></opnsense>").unwrap();
        let app = App::new(config, Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap());
        let plain = send(&app, "GET", "/api/core/system/general", "").await;
        assert_eq!(plain["general"]["hostname"], "fw", "{plain}");
        for uri in ["/api/core/system/general/", "/api/core//system/general", "/api/core/system/general//", "/api/core/system/general/?x=1"] {
            assert_eq!(send(&app, "GET", uri, "").await, plain, "{uri}");
        }
        // Nothing answers: PHP's 404 "Endpoint not found", at every depth.
        for (method, uri) in [("GET", "/api/foo/bar/baz"), ("POST", "/api/core/firmware/nosuchaction"), ("GET", "/api/core/nosuchctl/get/a/b")] {
            let (status, body, _) = raw_request(&app, method, uri, "{}", Some(""), None).await;
            assert_eq!((status, body), (StatusCode::NOT_FOUND, json!({"errorMessage": "Endpoint not found"})), "{uri}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn login_password_logs_and_pf_rules() {
        let dir = std::env::temp_dir().join(format!("opn-auth-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>keep-me</hostname><user><name>root</name><password>secret-pass</password></user></system><OPNsense><Firewall><Filter><rules><rule uuid="11111111-1111-4111-8111-111111111111"><enabled>1</enabled><action>pass</action><interface>lan</interface><protocol>tcp</protocol><source_net>any</source_net><destination_net>any</destination_net><destination_port>443</destination_port><description>web</description></rule></rules></Filter></Firewall></OPNsense></opnsense>"#,
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let app = app_on(&config);
        let bad = send(&app, "POST", "/api/core/auth/login", r#"{"username":"root","password":"wrong-pass"}"#).await;
        assert_eq!(bad["status"], "failed", "{bad}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let ok = send(&app, "POST", "/api/core/auth/login", r#"{"username":"root","password":"secret-pass"}"#).await;
        assert_eq!(ok["status"], "ok", "{ok}");
        assert_eq!(ok["username"], "root");
        let token = ok["token"].as_str().unwrap().to_string();
        let gone = send(&app, "POST", "/api/core/auth/logout", &format!(r#"{{"token":"{token}"}}"#)).await;
        assert_eq!(gone["status"], "ok", "{gone}");
        let again = send(&app, "POST", "/api/core/auth/logout", &format!(r#"{{"token":"{token}"}}"#)).await;
        assert_eq!(again["status"], "failed", "{again}");

        let short = send(&app, "POST", "/api/core/auth/password", r#"{"username":"root","current":"secret-pass","password":"short"}"#).await;
        assert_eq!(short["result"], "failed", "{short}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let mismatch = send(&app, "POST", "/api/core/auth/password", r#"{"username":"root","current":"nope-pass","password":"longer-pass"}"#).await;
        assert_eq!(mismatch["result"], "failed", "{mismatch}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let changed = send(&app, "POST", "/api/core/auth/password", r#"{"username":"root","current":"secret-pass","password":"longer-pass"}"#).await;
        assert_eq!(changed["result"], "saved", "{changed}");
        let stored = std::fs::read_to_string(&config).unwrap();
        assert!(stored.contains("$argon2id$"), "{stored}");
        assert!(password::matches(
            stored.split("<password>").nth(1).unwrap_or("").split("</password>").next().unwrap_or(""),
            "longer-pass"
        ));
        assert!(!stored.contains("secret-pass"), "{stored}");
        assert!(stored.contains("keep-me"), "{stored}");
        let old = send(&app, "POST", "/api/core/auth/login", r#"{"username":"root","password":"secret-pass"}"#).await;
        assert_eq!(old["status"], "failed", "{old}");
        let fresh = send(&app, "POST", "/api/core/auth/login", r#"{"username":"root","password":"longer-pass"}"#).await;
        assert_eq!(fresh["status"], "ok", "{fresh}");

        for (url, file) in [
            ("/api/diagnostics/log/core/audit", "log-core-audit.json"),
            ("/api/diagnostics/log/core/configd", "log-core-configd.json"),
            ("/api/diagnostics/log/core/system", "log-core-system.json"),
            ("/api/diagnostics/log/core/boot", "log-core-boot.json"),
            ("/api/diagnostics/log/core/lighttpd", "log-core-lighttpd.json"),
        ] {
            // LogController answers GET (no export/live action) with an empty array.
            let _ = file;
            let body = send(&app, "GET", url, "").await;
            assert_eq!(body, json!([]), "{url}");
        }
        let cleared = send(&app, "POST", "/api/diagnostics/log/core/audit/clear", "{}").await;
        assert_eq!(cleared["status"], "ok", "{cleared}");
        // Clearing sends `system clear log`; without configd the log reads stay PHP's empty reply.

        let path = std::env::temp_dir().join(format!("opn-pf-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let recorded = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
            let mut buf = [0u8; 64];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(b"OK\0\0\0");
        });
        let router = App::with_socket(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let applied = send(&router, "POST", "/api/firewall/filter/reconfigure", "{}").await;
        assert_eq!(applied["status"], "ok", "{applied}");
        assert_eq!(applied["event"], "filter reload skip_alias");
        recorded.join().unwrap();
        let rules = std::fs::read_to_string(dir.join("render/filter-reload-skip_alias.txt")).unwrap();
        assert!(rules.starts_with("# pf rules\n"), "{rules}");
        assert!(rules.contains("pass in on lan proto TCP from any to any port 443 # web"), "{rules}");
        assert!(rules.contains("keep-me"), "{rules}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn probes_refuse_a_bad_host_and_return_the_recorded_output() {
        let dir = std::env::temp_dir().join(format!("opn-probe-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(&config, "<opnsense><system><hostname>keep-me</hostname></system></opnsense>").unwrap();
        let before = std::fs::read(&config).unwrap();
        let app = app_on(&config);
        // The tools now run their configd jobs (areas::interfaces::tools); without a
        // socket only the validation and the "ok" result are checked here.
        let cases = [
            ("/api/diagnostics/ping/set", "ping", r#"{"fam":"ip"}"#, r#"{"hostname":"192.0.2.1","fam":"ip"}"#),
            ("/api/diagnostics/traceroute/set", "traceroute", "{}", r#"{"hostname":"192.0.2.1","ipproto":"inet","protocol":"udp"}"#),
            ("/api/diagnostics/dns_diagnostics/set", "dns", "{}", r#"{"hostname":"example.com"}"#),
            ("/api/diagnostics/portprobe/set", "portprobe", r#"{"hostname":"192.0.2.10"}"#, r#"{"hostname":"192.0.2.10","port":"443","ipproto":"inet","showtext":"0"}"#),
        ];
        for (url, key, bad_settings, good_settings) in cases {
            let bad = send(&app, "POST", url, &format!(r#"{{"{key}":{{"settings":{bad_settings}}}}}"#)).await;
            assert_eq!(bad["result"], "failed", "{url} {bad}");
            assert!(bad.get("validations").is_some(), "{url} {bad}");
            assert_eq!(std::fs::read(&config).unwrap(), before);
            let good = send(&app, "POST", url, &format!(r#"{{"{key}":{{"settings":{good_settings}}}}}"#)).await;
            assert_eq!(good["result"], "ok", "{url} {good}");
            assert_eq!(std::fs::read(&config).unwrap(), before);
        }
        let bad_capture = send(&app, "POST", "/api/diagnostics/packet_capture/set", r#"{"packetcapture":{"settings":{}}}"#).await;
        assert_eq!(bad_capture["result"], "failed", "{bad_capture}");
        assert!(bad_capture["validations"].to_string().contains("interface") || bad_capture["validations"].to_string().contains("required"), "{bad_capture}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn service_apply_events_are_recorded() {
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};
        let dir = std::env::temp_dir().join(format!("opn-svc-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(&config, "<opnsense><system><hostname>keep-me</hostname></system></opnsense>").unwrap();
        let path = std::env::temp_dir().join(format!("opn-svc-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = seen.clone();
        let socket_thread = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            while std::time::Instant::now() < deadline && recorded.lock().unwrap().len() < 16 {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 128];
                        let size = stream.read(&mut buf).unwrap_or(0);
                        let _ = stream.write_all(b"OK\0\0\0");
                        recorded.lock().unwrap().push(String::from_utf8_lossy(&buf[..size]).to_string());
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        let app = App::with_socket(
            config,
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let calls = [
            ("/api/firewall/filter/reconfigure", "filter reload skip_alias", true),
            ("/api/dhc_relay/service/reconfigure", "dhcrelay configure", false),
            ("/api/open_vpn/service/reconfigure", "openvpn configure", false),
        ];
        // Gateways, routes and HA reconfigure are ported in areas/system (PHP replies, no render files).
        for (url, event, pf) in calls {
            let body = send(&app, "POST", url, "{}").await;
            assert_eq!(body["status"], "ok", "{url} {body}");
            assert_eq!(body["event"], event, "{url}");
            let file = event.replace([' ', '/'], "-");
            let text = std::fs::read_to_string(dir.join(format!("render/{file}.txt"))).unwrap();
            if pf {
                assert!(text.starts_with("# pf rules\n"), "{url} {text}");
            } else {
                assert!(text.starts_with(&format!("# {event}\n")), "{url} {text}");
            }
            assert!(text.contains("keep-me"), "{url}");
        }
        socket_thread.join().unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [
                "filter reload skip_alias",
                "dhcrelay configure",
                "openvpn configure",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn gap_routes_refuse_round_trip_and_record_the_configd_event() {
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};
        let dir = std::env::temp_dir().join(format!("opn-gap-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            "<opnsense><system><hostname>keep-me</hostname></system></opnsense>",
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!("opn-gap-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = seen.clone();
        let socket_thread = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            while std::time::Instant::now() < deadline && recorded.lock().unwrap().len() < 24 {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 256];
                        let size = stream.read(&mut buf).unwrap_or(0);
                        let event = String::from_utf8_lossy(&buf[..size]).to_string();
                        let reply = if event == "wireguard gen_keypair" {
                            br#"{"privkey":"yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=","pubkey":"HIgo9xNzJMWLKASShiTqIybxZ0U3wGLiUeJ1PKf8ykw="}"#.to_vec()
                        } else if event == "wireguard show" {
                            br#"{"records":[{"type":"interface","if":"wg0","public-key":"HIgo9xNzJMWLKASShiTqIybxZ0U3wGLiUeJ1PKf8ykw="}]}"#.to_vec()
                        } else {
                            b"OK".to_vec()
                        };
                        let mut bytes = reply;
                        bytes.extend_from_slice(b"\0\0\0");
                        let _ = stream.write_all(&bytes);
                        recorded.lock().unwrap().push(event);
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        let app = App::with_socket(
            config,
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let rejected = send(
            &app,
            "POST",
            "/api/firewall/alias/import",
            r#"{"data":{"aliases":{"alias":{"one":{"name":"imported","type":"host","content":"192.0.2.11","enabled":"1","description":"ok"},"two":{"name":"bad name","type":"host","content":"192.0.2.12","enabled":"1","description":"bad"}}}}}"#,
        )
        .await;
        assert_eq!(rejected["status"], "failed", "{rejected}");
        // PHP lists the generated aliases (bogons, sshlockout, ...) too; nothing was imported
        let empty = send(&app, "POST", "/api/firewall/alias/search_item", r#"{"searchPhrase":"imported"}"#).await;
        assert_eq!(empty["total"], 0, "{empty}");

        let imported = send(
            &app,
            "POST",
            "/api/firewall/alias/import",
            r#"{"data":{"aliases":{"alias":{"one":{"name":"imported","type":"host","content":"192.0.2.11","enabled":"1","description":"ok"}}}}}"#,
        )
        .await;
        assert_eq!(imported["status"], "ok", "{imported}");
        let listed = send(&app, "POST", "/api/firewall/alias/search_item", r#"{"searchPhrase":"imported"}"#).await;
        assert_eq!(listed["rows"][0]["name"], "imported", "{listed}");
        let geo = send(&app, "GET", "/api/firewall/alias/get_geo_ip", "").await;
        assert_eq!(geo["alias"]["geoip"]["usages"], 0, "{geo}");
        let bad_update = send(&app, "POST", "/api/firewall/alias/update/nope", "{}").await;
        assert_eq!(bad_update["status"], "failed", "{bad_update}");
        let updated = send(&app, "POST", "/api/firewall/alias/update/geoip", "{}").await;
        assert_eq!(updated["status"], "ok", "{updated}");
        assert_eq!(updated["message"], "Update completed", "{updated}");
        let bad_address = send(
            &app,
            "POST",
            "/api/firewall/alias_util/add/imported",
            r#"{"address":"not an address"}"#,
        )
        .await;
        assert_eq!(bad_address["status"], "not_an_address", "{bad_address}");
        let added = send(
            &app,
            "POST",
            "/api/firewall/alias_util/add/imported",
            r#"{"address":"192.0.2.55"}"#,
        )
        .await;
        assert_eq!(added["status"], "done", "{added}");
        let listed = send(&app, "POST", "/api/firewall/alias/search_item", r#"{"searchPhrase":"imported"}"#).await;
        assert!(listed["rows"][0]["content"].as_str().unwrap().contains("192.0.2.55"), "{listed}");

        let bad_forward = send(
            &app,
            "POST",
            "/api/unbound/settings/add_forward",
            r#"{"dot":{"enabled":"1","server":"not a server","port":"53","forward_tcp_upstream":"0","forward_first":"0"}}"#,
        )
        .await;
        assert_eq!(bad_forward["result"], "failed", "{bad_forward}");
        let forward = send(
            &app,
            "POST",
            "/api/unbound/settings/add_forward",
            r#"{"dot":{"enabled":"1","server":"192.0.2.53","port":"53","forward_tcp_upstream":"0","forward_first":"0","description":"lab"}}"#,
        )
        .await;
        assert_eq!(forward["result"], "saved", "{forward}");
        let forwards = send(&app, "POST", "/api/unbound/settings/search_forward", "{}").await;
        assert_eq!(forwards["rows"][0]["server"], "192.0.2.53", "{forwards}");
        assert_eq!(forwards["rows"][0]["type"], "forward");
        let bad_list = send(
            &app,
            "POST",
            "/api/unbound/settings/add_dnsbl",
            r#"{"blocklist":{"enabled":"1","description":"ads","cache_ttl":"72000","wildcards":"!!!"}}"#,
        )
        .await;
        assert_eq!(bad_list["result"], "failed", "{bad_list}");
        let list = send(
            &app,
            "POST",
            "/api/unbound/settings/add_dnsbl",
            r#"{"blocklist":{"enabled":"1","description":"ads","cache_ttl":"72000","type":"ag"}}"#,
        )
        .await;
        assert_eq!(list["result"], "saved", "{list}");
        let lists = send(&app, "POST", "/api/unbound/settings/search_dnsbl", "{}").await;
        assert_eq!(lists["rows"][0]["description"], "ads", "{lists}");
        let unbound = send(&app, "POST", "/api/unbound/service/reconfigure_general", "{}").await;
        assert_eq!(unbound["status"], "ok", "{unbound}");
        let unbound_text = std::fs::read_to_string(dir.join("render/unbound-reconfigure.txt")).unwrap();
        assert!(unbound_text.contains("192.0.2.53"), "{unbound_text}");
        assert!(unbound_text.contains("ads"), "{unbound_text}");

        let destination = send(
            &app,
            "POST",
            "/api/syslog/settings/add_destination",
            r#"{"destination":{"enabled":"1","transport":"udp4","hostname":"192.0.2.10","port":"514","description":"lab collector"}}"#,
        )
        .await;
        assert_eq!(destination["result"], "saved", "{destination}");
        // Syslog reconfigure is ApiMutableServiceControllerBase (template reload through configd), ported in areas/system.
        assert!(std::fs::read_to_string(dir.join("config.xml")).unwrap().contains("192.0.2.10"));

        let keys = send(&app, "GET", "/api/wireguard/server/key_pair", "").await;
        assert_eq!(keys["pubkey"], "HIgo9xNzJMWLKASShiTqIybxZ0U3wGLiUeJ1PKf8ykw=", "{keys}");
        let server = send(
            &app,
            "POST",
            "/api/wireguard/server/add_server",
            r#"{"server":{"enabled":"1","name":"home","pubkey":"HIgo9xNzJMWLKASShiTqIybxZ0U3wGLiUeJ1PKf8ykw=","privkey":"yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=","port":"51820","mtu":"1420","tunneladdress":"10.10.10.1/24","disableroutes":"0"}}"#,
        )
        .await;
        assert_eq!(server["result"], "saved", "{server}");
        // The VPN area answers WireGuard with the PHP controller shapes.
        let status = send(&app, "GET", "/api/wireguard/service/show", "").await;
        assert_eq!(status["rows"][0]["name"], "home", "{status}");
        assert_eq!(status["rows"][0]["if"], "wg0");
        let wireguard = send(&app, "POST", "/api/wireguard/service/reconfigure", "{}").await;
        assert_eq!(wireguard["result"], "ok", "{wireguard}");
        let stored = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(stored.contains("<hostname>keep-me</hostname>"), "{stored}");
        let bad_peer = send(
            &app,
            "POST",
            "/api/wireguard/client/add_client",
            r#"{"client":{"name":"bad name","pubkey":"HIgo9xNzJMWLKASShiTqIybxZ0U3wGLiUeJ1PKf8ykw=","tunneladdress":"10.10.10.2/32"}}"#,
        )
        .await;
        assert_eq!(bad_peer["result"], "failed", "{bad_peer}");
        let peer = send(
            &app,
            "POST",
            "/api/wireguard/client/add_client",
            r#"{"client":{"enabled":"1","name":"phone","pubkey":"HIgo9xNzJMWLKASShiTqIybxZ0U3wGLiUeJ1PKf8ykw=","tunneladdress":"10.10.10.2/32"}}"#,
        )
        .await;
        assert_eq!(peer["result"], "saved", "{peer}");
        let peers = send(&app, "POST", "/api/wireguard/client/search_client", "{}").await;
        assert_eq!(peers["rows"][0]["name"], "phone", "{peers}");

        socket_thread.join().unwrap();
        let events = seen.lock().unwrap().clone();
        assert_eq!(
            events,
            vec![
                "filter diag table_size",
                "filter diag table_size",
                "filter geoip stats",
                "filter update 'geoip'",
                "template reload OPNsense/Filter",
                "filter add table 'imported' '192.0.2.55'",
                "filter diag table_size",
                "dns reload",
                "unbound stop",
                "dhcpd restart",
                "wireguard gen_keypair",
                "wireguard show",
                "interface invoke registration",
                "template reload 'OPNsense/Wireguard'",
                "wireguard configure",
            ],
            "{events:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn general_schedules_hostwatch_and_vip_status() {
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};
        let dir = std::env::temp_dir().join(format!("opn-pages-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>fw</hostname><domain>lab</domain><marker>keep-me</marker></system><interfaces><lan><enable>1</enable><if>igb1</if><descr>Lab LAN</descr></lan></interfaces><gateways><gateway_item><name>WAN_GW</name></gateway_item></gateways></opnsense>"#,
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let path = std::env::temp_dir().join(format!("opn-pages-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = seen.clone();
        let socket_thread = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            while std::time::Instant::now() < deadline && recorded.lock().unwrap().len() < 7 {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 128];
                        let size = stream.read(&mut buf).unwrap_or(0);
                        let _ = stream.write_all(b"OK\0\0\0");
                        recorded
                            .lock()
                            .unwrap()
                            .push(String::from_utf8_lossy(&buf[..size]).trim_end_matches('\0').to_string());
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        let app = App::with_socket(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let bad_general = send(
            &app,
            "POST",
            "/api/core/system/general",
            r#"{"general":{"hostname":"!!!","domain":"bad domain","timezone":"Not/AZone","dns1":"nope","dns1gw":"nope","dnsallowoverride_exclude":"nope","picture":"!!!!"}}"#,
        )
        .await;
        assert_eq!(bad_general["result"], "failed", "{bad_general}");
        assert!(bad_general["validations"]["general.hostname"].as_str().unwrap_or("").contains("hostname"), "{bad_general}");
        assert_eq!(std::fs::read(&config).unwrap(), before);

        let saved = send(
            &app,
            "POST",
            "/api/core/system/general",
            r#"{"general":{"hostname":"edge","domain":"lab.example","timezone":"Etc/UTC","language":"en_US","dns1":"192.0.2.53","dns1gw":"WAN_GW","dnssearchdomain":"lab.example","prefer_ipv4":"1","dnsallowoverride":"1","dnsallowoverride_exclude":"lan","picture":"YQ=="}}"#,
        )
        .await;
        assert_eq!(saved["result"], "saved", "{saved}");
        assert_eq!(saved["status"], "ok", "{saved}");
        let stored = std::fs::read_to_string(&config).unwrap();
        assert!(stored.contains("<hostname>edge</hostname>"), "{stored}");
        assert!(stored.contains("<domain>lab.example</domain>"), "{stored}");
        assert!(stored.contains("<dnsserver>192.0.2.53</dnsserver>"), "{stored}");
        assert!(stored.contains("<dns1gw>WAN_GW</dns1gw>"), "{stored}");
        assert!(stored.contains("<marker>keep-me</marker>"), "{stored}");
        let rendered = std::fs::read_to_string(dir.join("render/system-general.txt")).unwrap();
        assert!(rendered.contains("hostname edge"), "{rendered}");
        assert!(rendered.contains("192.0.2.53"), "{rendered}");
        let again = send(&app, "GET", "/api/core/system/general", "").await;
        assert_eq!(again["general"]["hostname"], "edge", "{again}");
        assert_eq!(again["general"]["dns1"], "192.0.2.53", "{again}");
        assert_eq!(again["general"]["dns1gw"], "WAN_GW", "{again}");
        assert_eq!(again["general"]["picture"], "YQ==", "{again}");

        // Schedules: firewall_schedule_edit.php validation, list and delete by index.
        let bad_schedule = send(
            &app,
            "POST",
            "/api/firewall/schedule/add_schedule",
            r#"{"schedule":{"name":"LAN","descr":"no","timerange":[]}}"#,
        )
        .await;
        assert_eq!(bad_schedule["result"], "failed", "{bad_schedule}");
        assert!(!std::fs::read_to_string(&config).unwrap().contains("<schedules>"), "{bad_schedule}");
        let office = r#"{"schedule":{"name":"Office","descr":"weekdays","timerange":[{"schedule":"1,2,3,4,5","starttime":"9:00","stoptime":"17:00","timedescr":""}]}}"#;
        let schedule = send(&app, "POST", "/api/firewall/schedule/add_schedule", office).await;
        assert_eq!(schedule["result"], "saved", "{schedule}");
        let rows = send(&app, "POST", "/api/firewall/schedule/search_schedule", "{}").await;
        assert_eq!(rows["rows"][0]["name"], "Office", "{rows}");
        assert_eq!(rows["rows"][0]["timerange"][0]["hour"], "9:00-17:00", "{rows}");
        let duplicate = send(&app, "POST", "/api/firewall/schedule/add_schedule", office).await;
        assert_eq!(duplicate["result"], "failed", "{duplicate}");
        let removed = send(&app, "POST", "/api/firewall/schedule/del_schedule/0", "{}").await;
        assert_eq!(removed["result"], "deleted", "{removed}");
        let gone = send(&app, "POST", "/api/firewall/schedule/search_schedule", "{}").await;
        assert_eq!(gone["rowCount"], 0, "{gone}");

        let bad_watch = send(
            &app,
            "POST",
            "/api/hostdiscovery/settings/set",
            r#"{"hostdiscovery":{"general":{"enabled":"1","promisc":"0","verbose":"0","skip_nets":"not-a-net","expire4_interval":"1","expire6_interval":"3600","interface":"nope"}}}"#,
        )
        .await;
        assert_eq!(bad_watch["result"], "failed", "{bad_watch}");
        assert!(!std::fs::read_to_string(&config).unwrap().contains("not-a-net"), "{bad_watch}");
        let watch = send(
            &app,
            "POST",
            "/api/hostdiscovery/settings/set",
            r#"{"hostdiscovery":{"general":{"enabled":"1","promisc":"0","verbose":"0","skip_nets":"192.0.2.0/24","expire4_interval":"3600","expire6_interval":"7200","interface":"lan"}}}"#,
        )
        .await;
        assert_eq!(watch["result"], "saved", "{watch}");
        let watch_get = send(&app, "GET", "/api/hostdiscovery/settings/get", "").await;
        assert_eq!(watch_get["hostdiscovery"]["general"]["interface"]["lan"]["selected"], 1, "{watch_get}");
        assert_eq!(watch_get["hostdiscovery"]["general"]["expire4_interval"], "3600", "{watch_get}");
        assert_eq!(watch_get["hostdiscovery"]["general"]["skip_nets"]["192.0.2.0/24"]["selected"], 1, "{watch_get}");
        // Host rows, the overview, and the apply step follow the 26.7 controllers
        // (live configd); see areas::interfaces::tests.
        let watch_apply = send(&app, "POST", "/api/hostdiscovery/service/reconfigure", "{}").await;
        assert_eq!(watch_apply["status"], "ok", "{watch_apply}");
        let vip = send(&app, "POST", "/api/interfaces/vip_settings/reconfigure", "{}").await;
        assert_eq!(vip["status"], "ok", "{vip}");
        assert!(std::fs::read_to_string(&config).unwrap().contains("<marker>keep-me</marker>"));

        socket_thread.join().unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [
                "dns reload",
                "filter reload",
                "filter reload",
                "'hostwatch' stop",
                "template reload 'OPNsense/Hostdiscovery'",
                "'hostwatch' start",
                "interface vip configure",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn administration_ntp_and_opendns_follow_their_pages() {
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};
        let dir = std::env::temp_dir().join(format!("opn-legacy-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>fw</hostname><domain>lab</domain><marker>keep-me</marker></system><interfaces><lan><enable>1</enable><if>igb1</if></lan></interfaces></opnsense>"#,
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let path = std::env::temp_dir().join(format!("opn-legacy-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = seen.clone();
        let socket_thread = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            while std::time::Instant::now() < deadline && recorded.lock().unwrap().len() < 17 {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 128];
                        let size = stream.read(&mut buf).unwrap_or(0);
                        let _ = stream.write_all(b"OK\0\0\0");
                        recorded.lock().unwrap().push(
                            String::from_utf8_lossy(&buf[..size]).trim_end_matches('\0').to_string(),
                        );
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        let app = App::with_socket(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let bad_admin = send(
            &app,
            "POST",
            "/api/core/system/administration",
            r#"{"administration":{"webguiproto":"ftp","webguiport":"nope","althostnames":"bad host","compression":"3","sshport":"0"}}"#,
        )
        .await;
        assert_eq!(bad_admin["result"], "failed", "{bad_admin}");
        assert!(bad_admin["validations"]["administration.webguiproto"].as_str().unwrap_or("").contains("protocol"), "{bad_admin}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let admin = send(
            &app,
            "POST",
            "/api/core/system/administration",
            r#"{"administration":{"webguiproto":"https","webguiport":"8443","session_timeout":"30","althostnames":"fw","compression":"5","sshport":"22","enablesshd":"1"}}"#,
        )
        .await;
        assert_eq!(admin["result"], "saved", "{admin}");
        assert_eq!(admin["status"], "ok", "{admin}");
        let stored = std::fs::read_to_string(&config).unwrap();
        assert!(stored.contains("<protocol>https</protocol>"), "{stored}");
        assert!(stored.contains("<port>8443</port>"), "{stored}");
        assert!(stored.contains("<marker>keep-me</marker>"), "{stored}");
        let admin_text = std::fs::read_to_string(dir.join("render/administration.txt")).unwrap();
        assert!(admin_text.contains("protocol https"), "{admin_text}");
        let admin_get = send(&app, "GET", "/api/core/system/administration", "").await;
        assert_eq!(admin_get["administration"]["webguiport"], "8443", "{admin_get}");
        assert_eq!(admin_get["administration"]["enablesshd"], "1", "{admin_get}");

        let bad_misc = send(
            &app,
            "POST",
            "/api/core/system/miscellaneous",
            r#"{"miscellaneous":{"powerd_ac_mode":"nope","max_mfs_var":"150","thermal_hardware":"nope","crypto_hardware":"nope"}}"#,
        )
        .await;
        assert_eq!(bad_misc["result"], "failed", "{bad_misc}");
        assert!(!std::fs::read_to_string(&config).unwrap().contains("powerd_ac_mode"), "{bad_misc}");
        let misc = send(
            &app,
            "POST",
            "/api/core/system/miscellaneous",
            r#"{"miscellaneous":{"powerd_enable":"1","powerd_ac_mode":"max","max_mfs_var":"40","use_swap_file":"1","thermal_hardware":"coretemp"}}"#,
        )
        .await;
        assert_eq!(misc["result"], "saved", "{misc}");
        let misc_stored = std::fs::read_to_string(&config).unwrap();
        assert!(misc_stored.contains("<powerd_ac_mode>max</powerd_ac_mode>"), "{misc_stored}");
        assert!(misc_stored.contains("<use_swap_file>2048</use_swap_file>"), "{misc_stored}");
        assert!(misc_stored.contains("<marker>keep-me</marker>"), "{misc_stored}");

        let bad_ntp = send(
            &app,
            "POST",
            "/api/ntpd/settings/general",
            r#"{"ntpd":{"timeservers_host":["!!!"],"orphan":"99","maxclock":"1","interface":["nope"]}}"#,
        )
        .await;
        assert_eq!(bad_ntp["result"], "failed", "{bad_ntp}");
        assert!(!std::fs::read_to_string(&config).unwrap().contains("<timeservers>"), "{bad_ntp}");
        // services_ntpd.php form post (areas/services/legacy.rs): lists for servers and interfaces.
        let ntp = send(
            &app,
            "POST",
            "/api/ntpd/settings/general",
            r#"{"ntpd":{"timeservers_host":["0.pool.ntp.org"],"orphan":"12","maxclock":"10","interface":["lan"]}}"#,
        )
        .await;
        assert_eq!(ntp["result"], "saved", "{ntp}");
        let ntp_get = send(&app, "GET", "/api/ntpd/settings/general", "").await;
        assert_eq!(ntp_get["ntpd"]["timeservers_host"][0], "0.pool.ntp.org", "{ntp_get}");
        assert_eq!(ntp_get["ntpd"]["orphan"], "12", "{ntp_get}");

        let bad_gps = send(
            &app,
            "POST",
            "/api/ntpd/settings/gps",
            r#"{"gps":{"stratum":"99","port":"/dev/gps0"}}"#,
        )
        .await;
        assert_eq!(bad_gps["result"], "failed", "{bad_gps}");
        assert!(!std::fs::read_to_string(&config).unwrap().contains("/dev/gps0"), "{bad_gps}");
        let gps = send(
            &app,
            "POST",
            "/api/ntpd/settings/gps",
            r#"{"gps":{"stratum":"1","port":"/dev/gps0","initcmd":"hi"}}"#,
        )
        .await;
        assert_eq!(gps["result"], "saved", "{gps}");
        let gps_stored = std::fs::read_to_string(&config).unwrap();
        assert!(gps_stored.contains("<initcmd>aGk=</initcmd>"), "{gps_stored}");
        let gps_get = send(&app, "GET", "/api/ntpd/settings/gps", "").await;
        assert_eq!(gps_get["gps"]["initcmd"], "hi", "{gps_get}");
        assert_eq!(gps_get["gps"]["stratum"], "1", "{gps_get}");

        let bad_pps = send(
            &app,
            "POST",
            "/api/ntpd/settings/pps",
            r#"{"pps":{"stratum":"-1"}}"#,
        )
        .await;
        assert_eq!(bad_pps["result"], "failed", "{bad_pps}");
        let pps = send(
            &app,
            "POST",
            "/api/ntpd/settings/pps",
            r#"{"pps":{"stratum":"0","port":"/dev/pps0"}}"#,
        )
        .await;
        assert_eq!(pps["result"], "saved", "{pps}");
        assert!(std::fs::read_to_string(&config).unwrap().contains("<port>/dev/pps0</port>"));

        // /api/ntpd/service/status is read live from `ntpd status` (areas/services/ntpd.rs).

        let bad_dns = send(
            &app,
            "POST",
            "/api/opendns/settings/general",
            r#"{"opendns":{"enable":"1","username":"","password":"","host":"not a host"}}"#,
        )
        .await;
        assert_eq!(bad_dns["result"], "failed", "{bad_dns}");
        assert!(!std::fs::read_to_string(&config).unwrap().contains("<opendns>"), "{bad_dns}");
        let dns = send(
            &app,
            "POST",
            "/api/opendns/settings/general",
            r#"{"opendns":{"enable":"1","standalone":"0","username":"ada","password":"secret","host":"home.example"}}"#,
        )
        .await;
        assert_eq!(dns["result"], "saved", "{dns}");
        let dns_stored = std::fs::read_to_string(&config).unwrap();
        assert!(dns_stored.contains("<host>home.example</host>"), "{dns_stored}");
        assert!(dns_stored.contains("<dnsserver>208.67.222.222</dnsserver>"), "{dns_stored}");
        assert!(dns_stored.contains("<marker>keep-me</marker>"), "{dns_stored}");
        let dns_get = send(&app, "GET", "/api/opendns/settings/general", "").await;
        assert_eq!(dns_get["opendns"]["username"], "ada", "{dns_get}");

        socket_thread.join().unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [
                "filter reload",
                "service restart login",
                "dns reload",
                "plugins configure dns",
                "plugins configure dhcp",
                "openssh restart",
                "webgui restart 3",
                "dns reload",
                "cron restart",
                "service restart powerd",
                "service restart kernel",
                "service restart ntpd",
                "cron restart",
                "service restart ntpd",
                "service restart ntpd",
                "dns reload",
                "plugins configure dhcp",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn accounts_backups_firmware_and_ha() {
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};
        let dir = std::env::temp_dir().join(format!("opn-acct-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>fw</hostname><domain>lab</domain><marker>keep-me</marker></system><interfaces><lan><enable>1</enable><if>igb1</if></lan></interfaces></opnsense>"#,
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!("opn-acct-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = seen.clone();
        let socket_thread = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            while std::time::Instant::now() < deadline && recorded.lock().unwrap().len() < 9 {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 128];
                        let size = stream.read(&mut buf).unwrap_or(0);
                        let _ = stream.write_all(b"OK\0\0\0");
                        recorded.lock().unwrap().push(
                            String::from_utf8_lossy(&buf[..size]).trim_end_matches('\0').to_string(),
                        );
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        let app = App::with_socket(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let before = std::fs::read(&config).unwrap();
        let bad_firmware = send(
            &app,
            "POST",
            "/api/core/firmware/set",
            r#"{"firmware":{"mirror":"","type":"no-such-type"}}"#,
        )
        .await;
        // FirmwareController::setAction: validation failures are status "failure" + status_msg.
        assert_eq!(bad_firmware["status"], "failure", "{bad_firmware}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        // FirmwareController::setAction: {"status":"ok"}, then firmware flush + reload.
        let firmware = send(
            &app,
            "POST",
            "/api/core/firmware/set",
            r#"{"firmware":{"mirror":"https://pkg.example/opnsense","flavour":"latest"}}"#,
        )
        .await;
        assert_eq!(firmware, json!({"status": "ok"}), "{firmware}");
        let options = send(&app, "GET", "/api/core/firmware/get", "").await;
        assert_eq!(options["firmware"]["mirror"], "https://pkg.example/opnsense", "{options}");
        let upgrade_get = send(&app, "GET", "/api/core/firmware/upgrade", "").await;
        assert_eq!(upgrade_get["status"], "failure", "{upgrade_get}");
        let upgrade = send(&app, "POST", "/api/core/firmware/upgrade", "{}").await;
        assert_eq!(upgrade["status"], "ok", "{upgrade}");
        let changelog = send(&app, "GET", "/api/core/firmware/changelog/24.7", "").await;
        assert_eq!(changelog, json!({"status": "failure"}), "changelog is POST only");

        let user = send(
            &app,
            "POST",
            "/api/auth/user/add",
            r#"{"user":{"disabled":"0","name":"ada","scope":"user","scrambled_password":"0"}}"#,
        )
        .await;
        assert_eq!(user["result"], "saved", "{user}");
        let missing = send(&app, "POST", "/api/auth/user/add_api_key/nobody", "{}").await;
        assert_eq!(missing["result"], "failed", "{missing}");
        let unchanged = std::fs::read(&config).unwrap();
        let again = send(&app, "POST", "/api/auth/user/add_api_key/nobody", "{}").await;
        assert_eq!(again["result"], "failed", "{again}");
        assert_eq!(std::fs::read(&config).unwrap(), unchanged);
        let key = send(&app, "POST", "/api/auth/user/add_api_key/ada", "{}").await;
        assert_eq!(key["result"], "ok", "{key}");
        let secret = key["secret"].as_str().unwrap();
        let stored = std::fs::read_to_string(&config).unwrap();
        // ApiKeyField::add stores `key|crypt(secret, '$6$')`.
        assert!(stored.contains(&format!("{}|$6$", key["key"].as_str().unwrap())), "{stored}");
        assert!(!stored.contains(secret), "{stored}");
        let listed = send(&app, "POST", "/api/auth/user/search_api_key", "{}").await;
        assert_eq!(listed["rows"][0]["username"], "ada", "{listed}");
        assert_eq!(listed["rows"][0]["key"], key["key"], "{listed}");
        assert!(!listed.to_string().contains(secret), "{listed}");
        let id = listed["rows"][0]["id"].as_str().unwrap().replace('+', "%2B").replace('/', "%2F").replace('=', "%3D");
        let removed = send(&app, "POST", &format!("/api/auth/user/del_api_key/{id}"), "{}").await;
        assert_eq!(removed["result"], "deleted", "{removed}");

        // System: Access: Servers (areas/system/authservers.rs, system_authservers.php).
        let bad_server = send(&app, "POST", "/api/auth/server/add", r#"{"server":{"name":"!!!","type":"ldap","ldap_host":"not a host"}}"#).await;
        assert_eq!(bad_server["result"], "failed", "{bad_server}");
        assert!(!std::fs::read_to_string(&config).unwrap().contains("<authserver>"), "{bad_server}");
        let bad_test = send(&app, "POST", "/api/auth/server/test", r#"{"authmode":"lab","username":"ada","password":"x"}"#).await;
        assert_eq!(bad_test["result"], "failed", "{bad_test}");
        let server = send(
            &app,
            "POST",
            "/api/auth/server/add",
            r#"{"server":{"name":"lab","type":"ldap","ldap_host":"ldap.example","ldap_port":"389","ldap_urltype":"TCP - Standard","ldap_protver":"3","ldap_scope":"subtree","ldap_basedn":"dc=example","ldapauthcontainers":"dc=example","ldap_attr_user":"cn"}}"#,
        )
        .await;
        assert_eq!(server["result"], "saved", "{server}");
        let servers = send(&app, "GET", "/api/auth/server/search", "").await;
        assert_eq!(servers["rows"][0]["host"], "ldap.example", "{servers}");
        assert_eq!(std::fs::read_to_string(&config).unwrap().matches("<authserver>").count(), 1);

        let backup_dir = dir.join("backup");
        std::fs::create_dir_all(&backup_dir).unwrap();
        let snapshot = r#"<opnsense><revision><time>1700000000</time><description>lab snapshot</description><username>root</username></revision><system><hostname>backup-host</hostname><marker>from-backup</marker></system></opnsense>"#;
        std::fs::write(backup_dir.join("config-1700000000.xml"), snapshot).unwrap();
        let history = send(&app, "GET", "/api/core/backup/backups/this", "").await;
        // Every save above went through Config::save(), which keeps a backup
        // copy with its revision; the seeded snapshot is the oldest.
        let items = history["items"].as_array().unwrap();
        assert!(items.len() > 1, "{history}");
        assert!(items[..items.len() - 1].iter().all(|item| item["description"].as_str().unwrap().starts_with("/api/") && item["description"].as_str().unwrap().ends_with(" made changes")), "{history}");
        assert!(items.iter().any(|item| item["description"] == "/api/auth/server/add made changes"), "{history}");
        assert_eq!(items.last().unwrap()["description"], "lab snapshot", "{history}");
        assert_eq!(items.last().unwrap()["username"], "root", "{history}");
        let deleted = send(&app, "POST", "/api/core/backup/delete_backup/config.xml", "{}").await;
        assert_eq!(deleted["status"], "not_found", "{deleted}");
        assert!(config.exists());

        let bad_ha = send(
            &app,
            "POST",
            "/api/core/hasync/set",
            r#"{"hasync":{"disablepreempt":"0","disconnectppps":"0","pfsyncinterface":"nope","pfsyncpeerip":"not-an-ip","pfsyncversion":"nope","verifypeer":"0","syncitems":"not-an-item"}}"#,
        )
        .await;
        assert_eq!(bad_ha["result"], "failed", "{bad_ha}");
        let ha = send(
            &app,
            "POST",
            "/api/core/hasync/set",
            r#"{"hasync":{"disablepreempt":"0","disconnectppps":"0","pfsyncinterface":"lan","pfsyncpeerip":"192.0.2.2","pfsyncversion":"1500","verifypeer":"0","username":"root"}}"#,
        )
        .await;
        assert_eq!(ha["result"], "saved", "{ha}");
        let ha_get = send(&app, "GET", "/api/core/hasync/get", "").await;
        assert_eq!(ha_get["hasync"]["pfsyncpeerip"], "192.0.2.2", "{ha_get}");
        // syncitems is a JsonKeyValueStoreField: its options come from `system ha options`
        // (not JSON from this fake configd, so no options and "not-an-item" was refused);
        // getNodeOptions() with no options is PHP's empty array.
        assert_eq!(ha_get["hasync"]["syncitems"], json!([]), "{ha_get}");
        let ha_status = send(&app, "GET", "/api/core/hasync_status/services", "").await;
        assert_eq!(ha_status["total"], 0, "{ha_status}");
        let ha_apply = send(&app, "POST", "/api/core/hasync/reconfigure", "{}").await;
        assert_eq!(ha_apply["status"], "ok", "{ha_apply}");
        let reverted = send(&app, "POST", "/api/core/backup/revert_backup/config-1700000000.xml", "{}").await;
        assert_eq!(reverted["status"], "reverted", "{reverted}");
        let restored = std::fs::read_to_string(&config).unwrap();
        assert!(restored.contains("from-backup"), "{restored}");
        assert!(restored.contains("backup-host"), "{restored}");

        socket_thread.join().unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [
                "firmware flush",
                "firmware reload",
                "firmware flush",
                "&firmware upgrade",
                "auth sync user 'ada'",
                "system ha options",
                "system ha options",
                "system ha services_cached",
                "interface pfsync configure",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn defaults_snapshots_and_trust() {
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};
        let dir = std::env::temp_dir().join(format!("opn-setup-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>fw</hostname><domain>lab</domain><marker>keep-me</marker></system><interfaces><lan><enable>1</enable><if>igb1</if></lan></interfaces><hasync><pfsyncversion>1500</pfsyncversion></hasync><trigger_initial_wizard/></opnsense>"#,
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let path = std::env::temp_dir().join(format!("opn-setup-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = seen.clone();
        let socket_thread = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
            while std::time::Instant::now() < deadline && recorded.lock().unwrap().len() < 13 {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 160];
                        let size = stream.read(&mut buf).unwrap_or(0);
                        let _ = stream.write_all(b"OK\0\0\0");
                        recorded.lock().unwrap().push(
                            String::from_utf8_lossy(&buf[..size]).trim_end_matches('\0').to_string(),
                        );
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        let app = App::with_socket(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        // DefaultsController / InitialSetupController (areas::system::{defaults,wizard} test them in depth).
        let defaults = send(&app, "GET", "/api/core/defaults/get", "").await;
        assert!(defaults["default_ip"].is_string(), "{defaults}");
        let factory_get = send(&app, "GET", "/api/core/defaults/factory_defaults", "").await;
        assert_eq!(factory_get["status"], "failed", "{factory_get}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let factory = send(&app, "POST", "/api/core/defaults/factory_defaults", "{}").await;
        assert_eq!(factory, json!({"status": "ok"}), "{factory}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let reset = send(&app, "POST", "/api/core/defaults/reset", r#"{"items":["system"]}"#).await;
        assert_eq!(reset["status"], "ok", "{reset}");
        let reset_text = std::fs::read_to_string(&config).unwrap();
        assert!(reset_text.contains("<marker>keep-me</marker>"), "a section without a version tag stays: {reset_text}");

        let bad_wizard = send(
            &app,
            "POST",
            "/api/core/initial_setup/configure",
            r#"{"wizard":{"hostname":"!!!","domain":"lab","language":"en_US","timezone":"Etc/UTC","dnsallowoverride":"1","unbound":{"enabled":"1","dnssec":"0","dnssecstripped":"0"},"interfaces":{"wan":{"ipv4_type":"dhcp"},"lan":{"configure_dhcp":"1"}}}}"#,
        )
        .await;
        assert_eq!(bad_wizard["result"], "failed", "{bad_wizard}");
        assert!(std::fs::read_to_string(&config).unwrap().contains("<hostname>fw</hostname>"), "{bad_wizard}");

        let supported = send(&app, "GET", "/api/core/snapshots/is_supported", "").await;
        assert_eq!(supported["supported"], false, "{supported}");
        // SnapshotsController posts flat fields; boot environments live in ZFS (configd), not in config.
        let bad_snap = send(&app, "POST", "/api/core/snapshots/add", r#"{"name":"bad name","note":"x"}"#).await;
        assert_eq!(bad_snap["status"], "failed", "{bad_snap}");
        assert_eq!(bad_snap["validations"]["name"], "Invalid name specified", "{bad_snap}");
        let missing = send(&app, "POST", "/api/core/snapshots/del/nope", "{}").await;
        assert_eq!(missing["errorMessage"], "Snapshot not found", "{missing}");

        let bad_cert = send(&app, "POST", "/api/trust/cert/add", r#"{"cert":{"descr":"","crt":"not-a-cert"}}"#).await;
        assert_eq!(bad_cert["result"], "failed", "{bad_cert}");
        assert!(!std::fs::read_to_string(&config).unwrap().contains("not-a-cert"), "{bad_cert}");
        let cert = send(&app, "POST", "/api/trust/cert/add", r#"{"cert":{"descr":"lab","commonname":"lab.example"}}"#).await;
        assert_eq!(cert["result"], "saved", "{cert}");
        let certs = send(&app, "POST", "/api/trust/cert/search", "{}").await;
        assert_eq!(certs["rows"][0]["descr"], "lab", "{certs}");
        // CertController stores the PEM base64-encoded ("-----BEGIN" is "LS0tLS1CRUdJTi").
        assert!(std::fs::read_to_string(&config).unwrap().contains("<crt>LS0tLS1CRUdJTi"), "{certs}");
        let authority = send(&app, "POST", "/api/trust/ca/add", r#"{"ca":{"descr":"lab-ca","commonname":"lab-ca.example"}}"#).await;
        assert_eq!(authority["result"], "saved", "{authority}");
        let authorities = send(&app, "POST", "/api/trust/ca/search", "{}").await;
        assert_eq!(authorities["rows"][0]["descr"], "lab-ca", "{authorities}");

        let bad_trust = send(
            &app,
            "POST",
            "/api/trust/settings/set",
            r#"{"trust":{"store_intermediate_certs":"0","install_crls":"0","fetch_crls":"0","enable_legacy_sect":"1","enable_config_constraints":"0","MinProtocol":"nope"}}"#,
        )
        .await;
        assert_eq!(bad_trust["result"], "failed", "{bad_trust}");
        let trust = send(
            &app,
            "POST",
            "/api/trust/settings/set",
            r#"{"trust":{"store_intermediate_certs":"0","install_crls":"0","fetch_crls":"0","enable_legacy_sect":"1","enable_config_constraints":"0","MinProtocol":"TLSv1.2"}}"#,
        )
        .await;
        assert_eq!(trust["result"], "saved", "{trust}");
        let trust_get = send(&app, "GET", "/api/trust/settings/get", "").await;
        // getNodes(): option fields are {key: {value, selected}}.
        assert_eq!(trust_get["trust"]["MinProtocol"]["TLSv1.2"]["selected"], 1, "{trust_get}");
        let trust_apply = send(&app, "POST", "/api/trust/settings/reconfigure", "{}").await;
        assert_eq!(trust_apply, json!({"status": "ok"}), "{trust_apply}");
        assert!(std::fs::read_to_string(&config).unwrap().contains("<marker>keep-me</marker>"));

        socket_thread.join().unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [
                "&system reset_factory_defaults",
                "system list locales",
                "system list timezones",
                "zfs snapshot supported",
                "zfs snapshot list",
                "zfs snapshot list",
                // CertificatesField::getStaticChildren on search; CaController::addAction.
                "system trust ext_sources",
                "&system trust configure",
                // JsonKeyValueStoreField::actionPostLoadingEvent on settings/get.
                "system ssl ciphers-keyval pre-TLSv1.3",
                "system ssl ciphers-keyval TLSv1.3",
                "system tls groups",
                "&system trust configure",
                "&cron restart",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn assignments_firewall_settings_and_crls() {
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};
        let dir = std::env::temp_dir().join(format!("opn-assign-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>fw</hostname><marker>keep-me</marker></system><interfaces><lan><enable>1</enable><if>igb1</if><lock>0</lock></lan></interfaces></opnsense>"#,
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let path = std::env::temp_dir().join(format!("opn-assign-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = seen.clone();
        let socket_thread = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            while std::time::Instant::now() < deadline && recorded.lock().unwrap().len() < 4 {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 160];
                        let size = stream.read(&mut buf).unwrap_or(0);
                        let _ = stream.write_all(b"OK\0\0\0");
                        recorded.lock().unwrap().push(
                            String::from_utf8_lossy(&buf[..size]).trim_end_matches('\0').to_string(),
                        );
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        let app = App::with_socket(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );

        let assign_get = send(&app, "GET", "/api/interfaces/assignment/reconfigure", "").await;
        assert_eq!(assign_get["status"], "failed", "{assign_get}");
        let settings_get = send(&app, "GET", "/api/firewall/settings/reconfigure", "").await;
        assert_eq!(settings_get["status"], "failed", "{settings_get}");
        assert!(seen.lock().unwrap().is_empty());

        let bad_settings = send(
            &app,
            "POST",
            "/api/firewall/settings/set",
            r#"{"filter":{"settings":{"filter":{"optimization":"nope","source_tracking_timeout":"-1"}}}}"#,
        )
        .await;
        assert_eq!(bad_settings["result"], "failed", "{bad_settings}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let split = send(
            &app,
            "POST",
            "/api/firewall/settings/set",
            r#"{"filter":{"settings":{"filter":{"adaptive_start":"10"}}}}"#,
        )
        .await;
        assert_eq!(split["result"], "failed", "{split}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let settings = send(
            &app,
            "POST",
            "/api/firewall/settings/set",
            r#"{"filter":{"settings":{"filter":{"optimization":"aggressive","source_tracking_timeout":"30"}}}}"#,
        )
        .await;
        assert_eq!(settings["result"], "saved", "{settings}");
        let loaded = send(&app, "GET", "/api/firewall/settings/get", "").await;
        assert_eq!(loaded["filter"]["settings"]["filter"]["optimization"], "aggressive", "{loaded}");
        assert_eq!(loaded["filter"]["settings"]["filter"]["source_tracking_timeout"], "30", "{loaded}");
        let apply_settings = send(&app, "POST", "/api/firewall/settings/reconfigure", "{}").await;
        assert_eq!(apply_settings["status"], "ok", "{apply_settings}");
        let rendered = std::fs::read_to_string(dir.join("render/firewall-settings.txt")).unwrap();
        assert!(rendered.contains("optimization aggressive"), "{rendered}");
        assert!(rendered.starts_with("# filter reload skip_alias\n"), "{rendered}");

        // Interface assignments follow the 26.7 AssignmentController now; see
        // areas::interfaces::tests::assignments_match_php_and_queue_device_changes.

        // Revocation lists follow the 26.7 CrlController now; see
        // areas::system::crl::tests::revocation_lists_follow_the_crl_controller.

        socket_thread.join().unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [
                "cron restart",
                "service restart sysctl",
                "template reload OPNsense/Filter",
                "filter reload skip_alias",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Serves canned configd replies on a temp socket and records each event.
    /// Shared with the `areas` tests (`crate::tests::fake_configd`).
    pub(crate) fn fake_configd(reply: fn(&str) -> &'static str, expect: usize) -> (std::path::PathBuf, std::sync::Arc<std::sync::Mutex<Vec<String>>>, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let path = std::env::temp_dir().join(format!("opn-fake-configd-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let recorded = seen.clone();
        let thread = std::thread::spawn(move || {
            // Stop at `expect` events, after 30 s, or once nothing has arrived
            // for 3 s, so a test that over-counts does not wait the full deadline.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            let mut last = std::time::Instant::now();
            while std::time::Instant::now() < deadline
                && last.elapsed() < std::time::Duration::from_secs(3)
                && recorded.lock().unwrap().len() < expect
            {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 512];
                        let size = stream.read(&mut buf).unwrap_or(0);
                        let event = String::from_utf8_lossy(&buf[..size]).to_string();
                        let _ = stream.write_all(format!("{}\0\0\0", reply(&event)).as_bytes());
                        recorded.lock().unwrap().push(event);
                        last = std::time::Instant::now();
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        (path, seen, thread)
    }

    fn unbound_app(enabled: &str, socket: std::path::PathBuf) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-unbound-apply-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            format!("<opnsense><system><hostname>fw</hostname></system><OPNsense><unboundplus version=\"1.0.15\"><general><enabled>{enabled}</enabled></general></unboundplus></OPNsense></opnsense>"),
        )
        .unwrap();
        let app = App::with_socket(config, Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), socket);
        (app, dir)
    }

    #[tokio::test]
    async fn unbound_apply_follows_reconfigure_general() {
        // Enabled: PHP restarts the service (stop, start). dns reload and dhcpd
        // restart run around it and their replies do not decide the status.
        let (socket, seen, thread) = fake_configd(|event| if event.starts_with("dhcpd") || event.starts_with("dns") { "Action not allowed or missing" } else { "OK" }, 4);
        let (app, dir) = unbound_app("1", socket);
        let apply = send(&app, "POST", "/api/unbound/service/reconfigure_general", "{}").await;
        thread.join().unwrap();
        assert_eq!(apply["status"], "ok", "{apply}");
        assert_eq!(seen.lock().unwrap().as_slice(), ["dns reload", "unbound stop", "unbound start", "dhcpd restart"]);
        let _ = std::fs::remove_dir_all(&dir);

        // Disabled: only stopped, and the stop reply is the result.
        let (socket, seen, thread) = fake_configd(|_| "OK", 3);
        let (app, dir) = unbound_app("0", socket);
        let apply = send(&app, "POST", "/api/unbound/service/reconfigure_general", "{}").await;
        thread.join().unwrap();
        assert_eq!(apply["status"], "ok", "{apply}");
        assert_eq!(seen.lock().unwrap().as_slice(), ["dns reload", "unbound stop", "dhcpd restart"]);
        let _ = std::fs::remove_dir_all(&dir);

        // A start that does not answer OK fails the apply with PHP's message.
        let (socket, _seen, thread) = fake_configd(|event| if event == "unbound start" { "Execute error" } else { "OK" }, 4);
        let (app, dir) = unbound_app("1", socket);
        let apply = send(&app, "POST", "/api/unbound/service/reconfigure_general", "{}").await;
        thread.join().unwrap();
        assert_eq!(apply["status"], "failed", "{apply}");
        assert_eq!(apply["status_msg"], "Service \"unbound\" failed to start.", "{apply}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn unbound_general_and_advanced_round_trip() {
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};
        let dir = std::env::temp_dir().join(format!("opn-unbound-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>fw</hostname><marker>keep-me</marker></system></opnsense>"#,
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let path = std::env::temp_dir().join(format!("opn-unbound-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = seen.clone();
        let socket_thread = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
            while std::time::Instant::now() < deadline && recorded.lock().unwrap().len() < 6 {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 160];
                        let size = stream.read(&mut buf).unwrap_or(0);
                        // OPNsense 26.7 has no actions_dhcpd.conf; configd refuses the restart.
                        let reply: &[u8] = if buf[..size].starts_with(b"dhcpd") {
                            b"Action not allowed or missing\n\0\0\0"
                        } else {
                            b"OK\0\0\0"
                        };
                        let _ = stream.write_all(reply);
                        recorded.lock().unwrap().push(
                            String::from_utf8_lossy(&buf[..size]).trim_end_matches('\0').to_string(),
                        );
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        let app = App::with_socket(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let host = send(
            &app,
            "POST",
            "/api/unbound/settings/add_host_override",
            r#"{"host":{"enabled":"1","hostname":"printer","domain":"example.com","rr":"A","server":"192.0.2.10","description":"lab printer"}}"#,
        )
        .await;
        assert_eq!(host["result"], "saved", "{host}");
        let with_host = std::fs::read(&config).unwrap();
        let bad_port = send(
            &app,
            "POST",
            "/api/unbound/settings/set",
            r#"{"unbound":{"general":{"enabled":"1","port":"70000","local_zone_type":"nope"}}}"#,
        )
        .await;
        assert_eq!(bad_port["result"], "failed", "{bad_port}");
        assert_eq!(std::fs::read(&config).unwrap(), with_host);
        let bad_cache = send(
            &app,
            "POST",
            "/api/unbound/settings/set",
            r#"{"unbound":{"advanced":{"msgcachesize":"nope","logverbosity":"9"}}}"#,
        )
        .await;
        assert_eq!(bad_cache["result"], "failed", "{bad_cache}");
        assert_eq!(std::fs::read(&config).unwrap(), with_host);
        let general = send(
            &app,
            "POST",
            "/api/unbound/settings/set",
            r#"{"unbound":{"general":{"enabled":"1","port":"5353","local_zone_type":"static"}}}"#,
        )
        .await;
        assert_eq!(general["result"], "saved", "{general}");
        let advanced = send(
            &app,
            "POST",
            "/api/unbound/settings/set",
            r#"{"unbound":{"advanced":{"msgcachesize":"4m","logverbosity":"2"}}}"#,
        )
        .await;
        assert_eq!(advanced["result"], "saved", "{advanced}");
        let loaded = send(&app, "GET", "/api/unbound/settings/get", "").await;
        assert_eq!(loaded["unbound"]["general"]["port"], "5353", "{loaded}");
        assert_eq!(loaded["unbound"]["general"]["local_zone_type"]["static"]["selected"], 1, "{loaded}");
        assert_eq!(loaded["unbound"]["advanced"]["msgcachesize"], "4m", "{loaded}");
        // json_encode(): option keys 0..5 make a JSON list.
        assert_eq!(loaded["unbound"]["advanced"]["logverbosity"][2]["selected"], 1, "{loaded}");
        let hosts = send(&app, "POST", "/api/unbound/settings/search_host_override", "{}").await;
        assert_eq!(hosts["rows"][0]["hostname"], "printer", "{hosts}");
        let apply = send(&app, "POST", "/api/unbound/service/reconfigure_general", "{}").await;
        assert_eq!(apply["status"], "ok", "{apply}");
        let stored = std::fs::read_to_string(&config).unwrap();
        assert!(stored.contains("<marker>keep-me</marker>"), "{stored}");
        assert!(stored.contains("<hostname>printer</hostname>"), "{stored}");
        assert_ne!(stored.as_bytes(), before.as_slice());
        socket_thread.join().unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            // Unbound::performValidation() asks `service list` for DNS ports when enabled/port change.
            ["service list", "service list", "dns reload", "unbound stop", "unbound start", "dhcpd restart"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn interface_ppp_states_and_nested_aliases() {
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};
        let dir = std::env::temp_dir().join(format!("opn-if-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>fw</hostname><marker>keep-me</marker></system><interfaces><lan><enable>1</enable><if>igb1</if></lan></interfaces></opnsense>"#,
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let path = std::env::temp_dir().join(format!("opn-if-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = seen.clone();
        let socket_thread = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
            while std::time::Instant::now() < deadline && recorded.lock().unwrap().len() < 17 {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 160];
                        let size = stream.read(&mut buf).unwrap_or(0);
                        let _ = stream.write_all(b"OK\0\0\0");
                        recorded.lock().unwrap().push(
                            String::from_utf8_lossy(&buf[..size]).trim_end_matches('\0').to_string(),
                        );
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        let app = App::with_socket(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let settings_get = send(&app, "GET", "/api/interfaces/settings/reconfigure", "").await;
        assert_eq!(settings_get["status"], "failed", "{settings_get}");
        let states_get = send(&app, "GET", "/api/diagnostics/firewall/query_states", "").await;
        assert_eq!(states_get["rowCount"], 0, "{states_get}");
        let flush_get = send(&app, "GET", "/api/diagnostics/firewall/flush_states", "").await;
        assert_eq!(flush_get["result"], "failed", "{flush_get}");
        assert!(seen.lock().unwrap().is_empty());

        let bad_duid = send(
            &app,
            "POST",
            "/api/interfaces/settings/set",
            r#"{"settings":{"dhcp6_duid":"nope","disablevlanhwfilter":"9"}}"#,
        )
        .await;
        assert_eq!(bad_duid["result"], "failed", "{bad_duid}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let duid = "00:03:00:01:aa:bb:cc:dd:ee:ff";
        let settings = send(
            &app,
            "POST",
            "/api/interfaces/settings/set",
            &format!(r#"{{"settings":{{"dhcp6_duid":"{duid}"}}}}"#),
        )
        .await;
        assert_eq!(settings["result"], "saved", "{settings}");
        assert!(std::fs::read_to_string(&config).unwrap().contains(duid));
        let apply_settings = send(&app, "POST", "/api/interfaces/settings/reconfigure", "{}").await;
        assert_eq!(apply_settings["status"], "ok", "{apply_settings}");
        // Assignments and PPP links follow the 26.7 controllers / legacy pages now;
        // see areas::interfaces::tests.

        // The firewall area answers these live from configd ("OK" is not JSON here).
        let states = send(&app, "POST", "/api/diagnostics/firewall/query_states", "{}").await;
        assert_eq!(states, json!({"rows": [], "rowCount": 0, "total": 0, "current": 0}), "{states}");
        let missed = send(
            &app,
            "POST",
            "/api/diagnostics/firewall/query_states",
            r#"{"searchPhrase":"no-such-state"}"#,
        )
        .await;
        assert_eq!(missed["rowCount"], 0, "{missed}");
        let top = send(&app, "POST", "/api/diagnostics/firewall/query_pf_top", "{}").await;
        assert_eq!(top["total"], 0, "{top}");
        let size = send(&app, "GET", "/api/diagnostics/firewall/pf_states", "").await;
        assert!(size.get("current").is_some() || size["result"] == "failed", "{size}");
        // configd answers "OK" here, which is not JSON: PHP's json_decode gives null
        let tables = send(&app, "GET", "/api/firewall/alias_util/aliases", "").await;
        assert!(tables.is_null(), "{tables}");
        let bad_ref = send(&app, "POST", "/api/firewall/alias_util/find_references", r#"{"ip":"not an ip"}"#).await;
        assert_eq!(bad_ref["status"], "Not an IP address!", "{bad_ref}");
        let refs = send(&app, "POST", "/api/firewall/alias_util/find_references", r#"{"ip":"192.0.2.10"}"#).await;
        assert!(refs.is_null(), "{refs}");
        let flush = send(&app, "POST", "/api/diagnostics/firewall/flush_states", "{}").await;
        assert_eq!(flush["result"], "ok", "{flush}");
        let idle = send(&app, "POST", "/api/diagnostics/firewall/kill_states", "{}").await;
        assert_eq!(idle["result"], "failed", "{idle}");
        let killed = send(
            &app,
            "POST",
            "/api/diagnostics/firewall/kill_states",
            r#"{"filter":"192.0.2.10","ruleid":"a1"}"#,
        )
        .await;
        // No configd answer: PHP's json_decode(null) path.
        assert_eq!(killed["result"], "failed", "{killed}");
        // PHP sanitizes the ids (alphanumerics) and returns configd's reply.
        let dropped = send(&app, "POST", "/api/diagnostics/firewall/del_state/nope/zz", "{}").await;
        assert_eq!(dropped["result"], "OK", "{dropped}");
        let one = send(&app, "POST", "/api/diagnostics/firewall/del_state/ab/cd", "{}").await;
        assert_eq!(one["result"], "OK", "{one}");
        let sources = send(&app, "POST", "/api/diagnostics/firewall/flush_sources", "{}").await;
        assert_eq!(sources["result"], "ok", "{sources}");
        let cache = send(&app, "POST", "/api/diagnostics/firewall/flush_pf_top_cache", "{}").await;
        assert_eq!(cache["status"], "ok", "{cache}");

        let host = send(
            &app,
            "POST",
            "/api/firewall/alias/add_item",
            r#"{"alias":{"enabled":"1","name":"web_hosts","type":"host","content":"192.0.2.10","description":"Web"}}"#,
        )
        .await;
        assert_eq!(host["result"], "saved", "{host}");
        let with_alias = std::fs::read(&config).unwrap();
        let missing = send(
            &app,
            "POST",
            "/api/firewall/alias/add_item",
            r#"{"alias":{"enabled":"1","name":"nested","type":"networkgroup","content":"missing_alias","description":"nope"}}"#,
        )
        .await;
        assert_eq!(missing["result"], "failed", "{missing}");
        assert_eq!(std::fs::read(&config).unwrap(), with_alias);
        let nested = send(
            &app,
            "POST",
            "/api/firewall/alias/add_item",
            r#"{"alias":{"enabled":"1","name":"nested","type":"networkgroup","content":"web_hosts","description":"Uses web"}}"#,
        )
        .await;
        assert_eq!(nested["result"], "saved", "{nested}");
        let uses = send(
            &app,
            "POST",
            "/api/firewall/alias/add_item",
            r#"{"alias":{"enabled":"1","name":"uses_web","type":"host","content":"web_hosts","description":"Nested host"}}"#,
        )
        .await;
        assert_eq!(uses["result"], "saved", "{uses}");
        let empty_list = send(&app, "POST", "/api/firewall/alias_util/list/missing", "{}").await;
        assert_eq!(empty_list["rowCount"], 0, "{empty_list}");
        let listed = send(&app, "POST", "/api/firewall/alias_util/list/web_hosts", "{}").await;
        assert_eq!(listed["rowCount"], 0, "{listed}");
        let removed = send(
            &app,
            "POST",
            "/api/firewall/alias_util/delete/web_hosts",
            r#"{"address":"192.0.2.55"}"#,
        )
        .await;
        assert_eq!(removed["status"], "done", "{removed}");
        assert!(std::fs::read_to_string(&config).unwrap().contains("192.0.2.10"), "{removed}");
        assert!(std::fs::read_to_string(&config).unwrap().contains("<marker>keep-me</marker>"));

        socket_thread.join().unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [
                "interface settings configure",
                "filter list states '' '9999' '0' '' ''",
                "filter list states 'no-such-state' '9999' '0' '' ''",
                "filter diag top",
                "filter diag state_size",
                "filter list tables",
                "filter find_table_references '192.0.2.10'",
                "filter flush states",
                "filter kill states '192.0.2.10' 'a1'",
                "filter kill state 'nope' 'zz'",
                "filter kill state 'ab' 'cd'",
                "filter flush sources",
                "!filter diag top",
                "filter list table 'missing'",
                "filter list table 'web_hosts'",
                "filter delete table 'web_hosts' '192.0.2.55'",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn session_privilege_and_firmware_save_keeps_the_stored_version() {
        let dir = std::env::temp_dir().join(format!("opn-acl-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        let hash = password::seal("secret-pass");
        assert!(hash.starts_with("$argon2id$"), "{hash}");
        assert!(password::matches(&hash, "secret-pass"));
        assert!(!password::matches(&hash, "other-pass"));
        std::fs::write(
            &config,
            format!(
                r#"<opnsense><system><hostname>fw</hostname><domain>lab</domain><user><name>root</name><password>{hash}</password><priv>page-all</priv></user><user><name>ada</name><password>{hash}</password><priv>page-dashboard</priv></user><firmware version="1.0.0"><flavour>latest</flavour><mirror>https://opnsense-update.deciso.com/abc</mirror></firmware></system></opnsense>"#
            ),
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let app = App::enforced(config.clone(), Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), std::env::temp_dir().join("opn-missing.sock"), None);
        let anonymous = send(&app, "POST", "/api/core/firmware/set", r#"{"firmware":{"reboot":"1"}}"#).await;
        assert_eq!(anonymous["result"], "failed", "{anonymous}");
        assert_eq!(anonymous["status_msg"], "authentication required", "{anonymous}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let root = send(&app, "POST", "/api/core/auth/login", r#"{"username":"root","password":"secret-pass"}"#).await;
        assert_eq!(root["status"], "ok", "{root}");
        let token = root["token"].as_str().unwrap();
        let ada = send(&app, "POST", "/api/core/auth/login", r#"{"username":"ada","password":"secret-pass"}"#).await;
        assert_eq!(ada["status"], "ok", "{ada}");
        let ada_token = ada["token"].as_str().unwrap();
        let denied = send_as(&app, "POST", "/api/core/firmware/set", r#"{"firmware":{"reboot":"1"}}"#, Some(ada_token)).await;
        assert_eq!(denied["status_msg"], "privilege denied", "{denied}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let bad = send_as(
            &app,
            "POST",
            "/api/core/firmware/set",
            r#"{"firmware":{"mirror":"https://mirror.example.org/opnsense","subscription":"not-a-key"}}"#,
            Some(token),
        )
        .await;
        // Firmware::performValidation(): a custom mirror validates the subscription it is given.
        assert_eq!(bad["status"], "failure", "{bad}");
        assert!(bad["status_msg"].to_string().contains("A valid subscription is required for this firmware mirror"), "{bad}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        // A PHP save never migrates (only run_migrations.php does, through pluginctl): the stored
        // version 1.0.0 is written back, and the mirror and flavour stay as they were.
        let saved = send_as(&app, "POST", "/api/core/firmware/set", r#"{"firmware":{"reboot":"0"}}"#, Some(token)).await;
        assert_eq!(saved["status"], "ok", "{saved}");
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains(r#"<firmware version="1.0.0" persisted_at=""#), "{text}");
        assert!(text.contains("<mirror>https://opnsense-update.deciso.com/abc</mirror>"), "{text}");
        assert!(text.contains("<flavour>latest</flavour>"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn system_general_getpic_serves_the_picture_as_php() {
        use tower::ServiceExt;
        let dir = std::env::temp_dir().join(format!("opn-getpic-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        let get = |app: App, uri: &'static str| async move {
            let response = app.router().oneshot(axum::http::Request::builder().uri(uri).body(Body::empty()).unwrap()).await.unwrap();
            let status = response.status();
            let header = |name: &str| response.headers().get(name).and_then(|value| value.to_str().ok()).unwrap_or("").to_string();
            let (kind, disposition, location) = (header("content-type"), header("content-disposition"), header("location"));
            let bytes = response.into_body().collect().await.unwrap().to_bytes().to_vec();
            (status, kind, disposition, location, bytes)
        };
        // "iVBORw0KGgo=" is the PNG signature.
        std::fs::write(&config, "<opnsense><system><hostname>fw</hostname><picture>iVBORw0KGgo=</picture><picture_filename>logo.png</picture_filename></system></opnsense>").unwrap();
        let (status, kind, disposition, _, bytes) = get(app_on(&config), "/system_general.php?getpic=true").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(kind, "image/png");
        assert_eq!(disposition, r#"inline; filename="logo.png""#);
        assert_eq!(bytes, b"\x89PNG\r\n\x1a\n");
        // No picture: PHP still answers 200 with an empty body and "image/".
        std::fs::write(&config, "<opnsense><system><hostname>fw</hostname></system></opnsense>").unwrap();
        let (status, kind, disposition, _, bytes) = get(app_on(&config), "/system_general.php?getpic=true").await;
        assert_eq!((status, kind.as_str(), disposition.as_str(), bytes.len()), (StatusCode::OK, "image/", r#"inline; filename="""#, 0));
        // The page itself is the React one; `getpic=0` is empty() in PHP.
        let (status, _, _, location, _) = get(app_on(&config), "/system_general.php?getpic=0").await;
        assert!(status.is_redirection(), "{status}");
        assert_eq!(location, "/#/system_general.php?getpic=0");
        // Without a session the stock GUI shows its login form; the page route does that here.
        let enforced = App::enforced(config.clone(), Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), dir.join("missing.sock"), None);
        let (status, kind, _, location, _) = get(enforced, "/system_general.php?getpic=true").await;
        assert!(status.is_redirection() && !kind.starts_with("image/"), "{status} {kind}");
        assert_eq!(location, "/#/system_general.php?getpic=true");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_new_tab_adopts_the_cookie_session_like_php() {
        let dir = std::env::temp_dir().join(format!("opn-tab-session-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        let hash = password::seal("secret-pass");
        std::fs::write(&config, format!(r#"<opnsense><system><hostname>fw</hostname><domain>lab</domain><user><name>root</name><password>{hash}</password><priv>page-all</priv></user></system></opnsense>"#)).unwrap();
        let app = App::enforced(config.clone(), Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), dir.join("missing.sock"), None);
        let (_, login, set_cookie) = raw_request(&app, "POST", "/api/core/auth/login", r#"{"username":"root","password":"secret-pass"}"#, None, None).await;
        let cookie = set_cookie.unwrap().split(';').next().unwrap().to_string();
        let (status, adopted, _) = raw_request(&app, "GET", "/api/core/auth/session", "", None, Some(&cookie)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!((adopted["status"].as_str(), adopted["username"].as_str(), adopted["token"].as_str()), (Some("ok"), Some("root"), login["token"].as_str()), "{adopted}");
        let (_, none, _) = raw_request(&app, "GET", "/api/core/auth/session", "", None, None).await;
        assert_eq!(none["status"], "failed", "{none}");
        // After sign-out the cookie names no session any more.
        let _ = send(&app, "POST", "/api/core/auth/logout", &format!(r#"{{"token":"{}"}}"#, login["token"].as_str().unwrap())).await;
        let (_, gone, _) = raw_request(&app, "GET", "/api/core/auth/session", "", None, Some(&cookie)).await;
        assert_eq!(gone["status"], "failed", "{gone}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn sessions_survive_a_restart_like_php_session_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("opn-sessions-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        let hash = password::seal("secret-pass");
        std::fs::write(&config, format!(r#"<opnsense><system><hostname>fw</hostname><domain>lab</domain><user><name>root</name><password>{hash}</password><priv>page-all</priv></user></system></opnsense>"#)).unwrap();
        let store = dir.join("sessions.json");
        let start = || App::enforced(config.clone(), Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), dir.join("missing.sock"), None).persist_sessions(store.clone());
        let first = start();
        let login = send(&first, "POST", "/api/core/auth/login", r#"{"username":"root","password":"secret-pass"}"#).await;
        let token = login["token"].as_str().unwrap().to_string();
        assert_eq!(std::fs::metadata(&store).unwrap().permissions().mode() & 0o777, 0o600);
        // A new process on the same store still knows the session.
        let restarted = start();
        let anonymous = send_as(&restarted, "POST", "/api/core/firmware/set", r#"{"firmware":{"reboot":"0"}}"#, None).await;
        assert_eq!(anonymous["status_msg"], "authentication required", "{anonymous}");
        let known = send_as(&restarted, "POST", "/api/core/firmware/set", r#"{"firmware":{"reboot":"0"}}"#, Some(&token)).await;
        assert_ne!(known["status_msg"], "authentication required", "{known}");
        // Logging out removes it from the file too.
        let out = send(&restarted, "POST", "/api/core/auth/logout", &format!(r#"{{"token":"{token}"}}"#)).await;
        assert_eq!(out["status"], "ok", "{out}");
        let again = send_as(&start(), "POST", "/api/core/firmware/set", r#"{"firmware":{"reboot":"0"}}"#, Some(&token)).await;
        assert_eq!(again["status_msg"], "authentication required", "{again}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn core_model_save_keeps_versions_rejects_and_reloads() {
        use std::io::{Read, Write};
        let dir = std::env::temp_dir().join(format!("opn-core-save-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>keep-me</hostname><sharednet>1</sharednet></system><hasync version="1.0.0"><disablepreempt>0</disablepreempt><disconnectppps>0</disconnectppps><pfsyncinterface>lan</pfsyncinterface><pfsyncversion>1500</pfsyncversion><verifypeer>0</verifypeer></hasync><sysctl version="1.0.1"></sysctl></opnsense>"#,
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let path = std::env::temp_dir().join(format!("opn-core-save-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let mut events = Vec::new();
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
                let mut buf = [0u8; 64];
                let size = stream.read(&mut buf).unwrap_or(0);
                stream.write_all(b"ok\0\0\0").unwrap();
                events.push(String::from_utf8_lossy(&buf[..size]).trim_end_matches('\0').to_string());
            }
            events
        });
        let app = App::with_socket(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let bad = send(
            &app,
            "POST",
            "/api/core/hasync/set",
            r#"{"hasync":{"pfsyncversion":"nope"}}"#,
        )
        .await;
        assert_eq!(bad["result"], "failed", "{bad}");
        assert!(bad["validations"].to_string().contains("pfsyncversion") || bad["validations"].as_object().is_some(), "{bad}");
        assert_eq!(std::fs::read(&config).unwrap(), before, "rejected hasync save wrote the file");
        let saved = send(
            &app,
            "POST",
            "/api/core/hasync/set",
            r#"{"hasync":{"disablepreempt":"1","disconnectppps":"0","pfsyncversion":"1500","verifypeer":"0"}}"#,
        )
        .await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let applied = send(&app, "POST", "/api/core/hasync/reconfigure", "{}").await;
        assert_eq!(applied["status"], "ok", "{applied}");
        // No MHA1_0_1 in a save: the stored version stays and the unchanged pfsyncinterface
        // is neither validated nor cleared (performValidation() checks changed fields only).
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains(r#"<hasync version="1.0.0" persisted_at=""#), "{text}");
        assert!(text.contains("<pfsyncinterface>lan</pfsyncinterface>"), "{text}");
        assert!(text.contains("<disablepreempt>1</disablepreempt>"), "{text}");
        assert!(text.contains("sharednet"), "{text}");
        let model = Model::load_file(
            "/tmp/opnsense-core/src/opnsense/mvc/app/models/OPNsense/Core/Tunables.xml",
        )
        .unwrap();
        let record = grid::suggest_record(&model, "item").expect("tunable sample");
        let added = send(
            &app,
            "POST",
            "/api/core/tunables/add_item",
            &serde_json::to_string(&json!({"sysctl": record})).unwrap(),
        )
        .await;
        assert_eq!(added["result"], "saved", "{added}");
        let restarted = send(&app, "POST", "/api/core/tunables/reconfigure", "{}").await;
        assert_eq!(restarted["status"], "ok", "{restarted}");
        // No TUN1_0_2 in a save either: system/sharednet stays, the section keeps version 1.0.1.
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(!text.contains("log_arp_movements"), "{text}");
        assert!(text.contains("<sharednet>1</sharednet>"), "{text}");
        assert!(text.contains(r#"<sysctl version="1.0.1" persisted_at=""#), "{text}");
        assert!(text.contains("<hostname>keep-me</hostname>"), "{text}");
        assert_eq!(
            server.join().unwrap(),
            vec![
                "interface pfsync configure".to_string(),
                "service restart 'login'".to_string(),
                "service restart 'sysctl'".to_string(),
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn firmware_status_comes_from_configd_not_the_fixture() {
        use std::io::{Read, Write};
        let path = std::env::temp_dir().join(format!("opn-fwstatus-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
            let mut buf = [0u8; 64];
            let size = stream.read(&mut buf).unwrap_or(0);
            let event = String::from_utf8_lossy(&buf[..size]).to_string();
            let mut reply = br#"{"product_name":"OPNsense","product_version":"26.7"}"#.to_vec();
            reply.extend_from_slice(&[0, 0, 0]);
            stream.write_all(&reply).unwrap();
            event
        });
        let dir = std::env::temp_dir().join(format!("opn-fwstatus-cfg-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(&config, "<opnsense><system><hostname>fw</hostname></system></opnsense>").unwrap();
        let app = App::with_socket(
            config,
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let body = send(&app, "GET", "/api/core/firmware/status", "").await;
        assert_eq!(server.join().unwrap(), "firmware product");
        // FirmwareController::statusAction nests the product and reports "none" before a check.
        assert_eq!(body["product"]["product_version"], "26.7", "{body}");
        assert_eq!(body["status"], "none", "{body}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn group_member_uid_grants_page_all() {
        let dir = std::env::temp_dir().join(format!("opn-uid-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            r#"<opnsense><system><hostname>OPNsense</hostname><group><name>admins</name><priv>page-all</priv><member>0</member></group><user><uid>0</uid><name>root</name><password>opnsense</password><priv></priv></user></system></opnsense>"#,
        )
        .unwrap();
        let before = std::fs::read(&config).unwrap();
        let app = App::enforced(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            std::env::temp_dir().join("opn-missing-uid.sock"),
            None,
        );
        let denied = send(&app, "POST", "/api/core/system/general", r#"{"general":{"hostname":"changed"}}"#).await;
        assert_eq!(denied["status_msg"], "authentication required", "{denied}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let root = send(&app, "POST", "/api/core/auth/login", r#"{"username":"root","password":"opnsense"}"#).await;
        assert_eq!(root["status"], "ok", "{root}");
        let token = root["token"].as_str().unwrap();
        let bad = send_as(
            &app,
            "POST",
            "/api/core/system/general",
            r#"{"general":{"hostname":"bad host name"}}"#,
            Some(token),
        )
        .await;
        assert_eq!(bad["result"], "failed", "{bad}");
        assert_eq!(std::fs::read(&config).unwrap(), before);
        let saved = send_as(
            &app,
            "POST",
            "/api/core/system/general",
            r#"{"general":{"hostname":"labhost","domain":"internal","timezone":"Etc/UTC"}}"#,
            Some(token),
        )
        .await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("<hostname>labhost</hostname>"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn general_save_returns_each_configd_reply() {
        use std::io::{Read, Write};
        let dir = std::env::temp_dir().join(format!("opn-general-reply-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            "<opnsense><system><hostname>OPNsense</hostname><domain>internal</domain><timezone>Etc/UTC</timezone></system></opnsense>",
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!("opn-general-reply-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let mut events = Vec::new();
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
                let mut buf = [0u8; 64];
                let size = stream.read(&mut buf).unwrap_or(0);
                stream.write_all(b"OK\n\0\0\0").unwrap();
                events.push(String::from_utf8_lossy(&buf[..size]).trim_end_matches('\0').to_string());
            }
            events
        });
        let app = App::with_socket(
            config.clone(),
            Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(),
            path,
        );
        let saved = send(
            &app,
            "POST",
            "/api/core/system/general",
            r#"{"general":{"hostname":"labfw","domain":"internal","timezone":"Etc/UTC"}}"#,
        )
        .await;
        assert_eq!(saved["result"], "saved", "{saved}");
        assert_eq!(saved["status"], "ok", "{saved}");
        let replies = saved["replies"].as_array().unwrap();
        assert_eq!(replies.len(), 2, "{saved}");
        assert!(replies.iter().all(|item| item["reply"].as_str().unwrap().contains("OK")), "{saved}");
        assert!(std::fs::read_to_string(&config).unwrap().contains("<hostname>labfw</hostname>"));
        assert_eq!(
            server.join().unwrap(),
            vec!["dns reload".to_string(), "filter reload".to_string()]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shell_uses_the_opnsense_palette_and_regions() {
        // The shell keeps the stock accent and OPNsense's own menu tree
        // (generated from core Menu.xml), with a modernised neutral palette.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/src");
        let css = std::fs::read_to_string(root.join("styles.css")).unwrap();
        let app = std::fs::read_to_string(root.join("App.jsx")).unwrap();
        let sidebar = std::fs::read_to_string(root.join("components/Sidebar.jsx")).unwrap();
        let meta = std::fs::read_to_string(root.join("generated/meta.json")).unwrap();
        assert!(css.to_ascii_lowercase().contains("--ember: #c03e14"), "stock OPNsense orange");
        assert!(!css.contains("Palatino"), "{css}");
        assert!(!css.contains("#1c1915"), "{css}");
        assert!(!css.contains("#f4f0e8"), "{css}");
        let shell = format!("{app}{sidebar}");
        for region in ["menu", "search", "user", "hostname", "content"] {
            assert!(shell.contains(&format!("data-region=\"{region}\"")), "{region}");
        }
        assert!(app.contains("Search pages"), "{app}");
        for level in ["category", "function", "configuration"] {
            assert!(sidebar.contains(&format!("data-level=\"{level}\"")), "{level}");
        }
        for section in ["\"Lobby\"", "\"Firewall\"", "\"Services\"", "\"Power\""] {
            assert!(meta.contains(section), "menu from Menu.xml lacks {section}");
        }
    }

    pub(crate) fn uuid_nonce() -> String {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
            .to_string()
    }

    #[tokio::test]
    async fn demo_check_runs_a_ported_field() {
        let Json(ok) = demo_check(Json(json!({
            "type": ".\\UsernameField",
            "value": "ada",
            "siblings": {"shell": "1"}
        })))
        .await;
        assert_eq!(ok["ok"], true, "{ok}");

        let Json(bad) = demo_check(Json(json!({
            "type": ".\\UsernameField",
            "value": "has space",
            "siblings": {"shell": "1"}
        })))
        .await;
        assert_eq!(bad["ok"], false, "{bad}");
        assert!(bad["messages"][0].as_str().unwrap_or("").contains("32"));
    }

    #[tokio::test]
    async fn reconfigure_uses_the_configd_socket_when_it_answers() {
        use std::io::{Read, Write};
        let path = std::env::temp_dir().join(format!("opn-configd-{}.sock", uuid_nonce()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let recorded = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(2)))
                .unwrap();
            let mut buf = [0u8; 64];
            let size = stream.read(&mut buf).unwrap_or(0);
            stream.write_all(b"ok\n\n").unwrap();
            buf[..size].to_vec()
        });

        let dir = std::env::temp_dir().join(format!("opn-cron-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(&config, include_str!("../../../fixtures/config.xml")).unwrap();
        let model = Model::parse(include_str!("../../../fixtures/Cron.xml")).unwrap();
        let router = App::with_socket(config, model, path.clone()).router();
        let response = router
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/cron/service/reconfigure")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let body = body_json(response).await;
        assert_eq!(body["status"], "ok");
        let seen = recorded.join().unwrap();
        assert_eq!(seen, b"cron restart");

        let missing = std::env::temp_dir().join(format!("opn-missing-{}.sock", uuid_nonce()));
        let model = Model::parse(include_str!("../../../fixtures/Cron.xml")).unwrap();
        let router = App::with_socket(dir.join("config.xml"), model, missing).router();
        let response = router
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/cron/service/reconfigure")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        // Cron ServiceController ignores the configd reply.
        let body = body_json(response).await;
        assert_eq!(body["status"], "ok");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Diagnostics reads answered from configd (`diag_live`). Replies are real
    // configd output captured from the 26.7 guest; expected bodies under
    // testdata/php are the stock PHP GUI's answers on that guest.

    const DIAG_TRAFFIC: &str = include_str!("../testdata/configd/interface_show_traffic.txt");
    const DIAG_TOP: &str = include_str!("../testdata/configd/interface_show_top.txt");
    const DIAG_HEALTH_LIST: &str = include_str!("../testdata/configd/health_list.txt");
    const DIAG_HEALTH_FETCH: &str = include_str!("../testdata/configd/health_fetch_system_processor.txt");
    const DIAG_VMSTAT: &str = include_str!("../testdata/configd/system_show_vmstat_mem.txt");
    const DIAG_RESOURCES: &str = include_str!("../testdata/configd/system_sysctl_resources.txt");
    const DIAG_DISK: &str = include_str!("../testdata/configd/system_diag_disk.txt");
    const DIAG_MBUF: &str = include_str!("../testdata/configd/system_show_mbuf.txt");
    const DIAG_SWAP: &str = include_str!("../testdata/configd/system_show_swapinfo.txt");
    const DIAG_FILTER_LOG: &str = include_str!("../testdata/configd/filter_read_log_40.txt");
    const DIAG_CPU: &str = include_str!("../testdata/configd/system_sysctl_cpu.txt");

    fn php_reference(name: &str) -> Value {
        let path = format!("{}/testdata/php/{name}.json", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// The guest's interfaces: `lan` on vtnet0 without a description, `lo0`
    /// described as Loopback, plus a `wan` that is not enabled.
    fn diag_app(socket: std::path::PathBuf) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-diag-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            "<opnsense><interfaces><lan><enable>1</enable><if>vtnet0</if></lan><lo0><descr>Loopback</descr><enable>1</enable><if>lo0</if></lo0></interfaces></opnsense>",
        )
        .unwrap();
        let app = App::with_socket(config, Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), socket);
        (app, dir)
    }

    fn diag_app_wan(socket: std::path::PathBuf) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-diag-wan-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::write(
            &config,
            "<opnsense><interfaces><lan><enable>1</enable><if>vtnet0</if></lan><wan><if>vtnet1</if></wan><opt1><enable>1</enable><descr>DMZ</descr><if>vtnet2</if></opt1></interfaces></opnsense>",
        )
        .unwrap();
        let app = App::with_socket(config, Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), socket);
        (app, dir)
    }

    fn missing_socket() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("opn-diag-missing-{}.sock", uuid_nonce()))
    }

    async fn send_raw(app: &App, method: &str, uri: &str) -> (StatusCode, Vec<u8>) {
        let response = app
            .clone()
            .router()
            .oneshot(axum::http::Request::builder().method(method).uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, bytes.to_vec())
    }

    #[tokio::test]
    async fn diag_traffic_interface_is_configd_interface_show_traffic() {
        let (socket, seen, thread) = fake_configd(|_| DIAG_TRAFFIC, 1);
        let (app, dir) = diag_app(socket);
        let body = send(&app, "GET", "/api/diagnostics/traffic/interface", "").await;
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["interface show traffic"]);
        let expected: Value = serde_json::from_str(DIAG_TRAFFIC.trim()).unwrap();
        assert_eq!(body, expected);
        assert_eq!(body["interfaces"]["lan"]["device"], "vtnet0");
        assert_eq!(body["time"].as_f64(), Some(1794709536.631876));
        let _ = std::fs::remove_dir_all(&dir);

        // PHP returns json_decode(null) and the controller writes no body.
        let (app, dir) = diag_app(missing_socket());
        let (status, bytes) = send_raw(&app, "GET", "/api/diagnostics/traffic/interface").await;
        assert_eq!(status, StatusCode::OK);
        assert!(bytes.is_empty(), "{}", String::from_utf8_lossy(&bytes));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn diag_traffic_top_asks_by_device_and_answers_by_name() {
        let (socket, seen, thread) = fake_configd(|_| DIAG_TOP, 1);
        let (app, dir) = diag_app_wan(socket);
        // wan is not enabled and nope is not configured: only lan is asked.
        let body = send(&app, "GET", "/api/diagnostics/traffic/top/lan,wan,nope", "").await;
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["interface show top 'vtnet0'"]);
        let reply: Value = serde_json::from_str(DIAG_TOP.trim()).unwrap();
        assert_eq!(body, json!({"lan": reply["vtnet0"]}));
        assert_eq!(body["lan"]["records"][0]["address"], "10.0.2.2");
        let _ = std::fs::remove_dir_all(&dir);

        // Several interfaces go in one comma list; devices configd does not
        // report are left out.
        let (socket, seen, thread) = fake_configd(|_| DIAG_TOP, 1);
        let (app, dir) = diag_app_wan(socket);
        let body = send(&app, "GET", "/api/diagnostics/traffic/top/opt1,lan", "").await;
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["interface show top 'vtnet2,vtnet0'"]);
        assert_eq!(body.as_object().unwrap().keys().collect::<Vec<_>>(), ["lan"]);
        let _ = std::fs::remove_dir_all(&dir);

        // No usable interface: PHP's empty array, and configd is not asked.
        let (app, dir) = diag_app_wan(missing_socket());
        assert_eq!(send(&app, "GET", "/api/diagnostics/traffic/top/wan", "").await, json!([]));
        let _ = std::fs::remove_dir_all(&dir);

        // configd down: the empty array as well.
        let (app, dir) = diag_app_wan(missing_socket());
        assert_eq!(send(&app, "GET", "/api/diagnostics/traffic/top/lan", "").await, json!([]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn diag_rrd_list_and_interfaces_match_php() {
        let (socket, seen, thread) = fake_configd(|_| DIAG_HEALTH_LIST, 1);
        let (app, dir) = diag_app(socket);
        let body = send(&app, "GET", "/api/diagnostics/systemhealth/get_rrd_list", "").await;
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["health list"]);
        assert_eq!(body, php_reference("get_rrd_list"));
        assert_eq!(
            send(&app, "GET", "/api/diagnostics/systemhealth/get_interfaces", "").await,
            php_reference("get_interfaces")
        );
        let _ = std::fs::remove_dir_all(&dir);

        // packets and traffic are ordered by interface description.
        let (socket, _seen, thread) = fake_configd(
            |_| r#"{"lan-traffic":{"topic":"traffic","itemName":"lan","filename":"lan-traffic.rrd"},"opt1-traffic":{"topic":"traffic","itemName":"opt1","filename":"opt1-traffic.rrd"},"wan-traffic":{"topic":"traffic","itemName":"wan","filename":"wan-traffic.rrd"}}"#,
            1,
        );
        let (app, dir) = diag_app_wan(socket);
        let body = send(&app, "GET", "/api/diagnostics/systemhealth/get_rrd_list", "").await;
        thread.join().unwrap();
        assert_eq!(body["data"]["traffic"], json!(["opt1", "lan", "wan"]));
        let _ = std::fs::remove_dir_all(&dir);

        // configd down: empty lists, interfaces from config.xml.
        let (app, dir) = diag_app(missing_socket());
        let body = send(&app, "GET", "/api/diagnostics/systemhealth/get_rrd_list", "").await;
        assert_eq!(
            body,
            json!({"data": [], "files": [], "interfaces": php_reference("get_interfaces"), "result": "ok"})
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn diag_system_health_picks_the_resolution_set() {
        fn reply(event: &str) -> &'static str {
            match event {
                "health list" => DIAG_HEALTH_LIST,
                "health fetch 'system-processor'" => DIAG_HEALTH_FETCH,
                _ => "{}",
            }
        }
        let fetched: Value = serde_json::from_str(DIAG_HEALTH_FETCH.trim()).unwrap();
        // The key is itemName-topic, so the processor graph is processor-system.
        for (detail, step) in [(0, 60), (1, 300), (2, 3600), (3, 86400)] {
            let (socket, seen, thread) = fake_configd(reply, 2);
            let (app, dir) = diag_app(socket);
            let body = send(
                &app,
                "GET",
                &format!("/api/diagnostics/systemhealth/get_system_health/processor-system/{detail}"),
                "",
            )
            .await;
            thread.join().unwrap();
            assert_eq!(seen.lock().unwrap().as_slice(), ["health list", "health fetch 'system-processor'"]);
            let ds = fetched["sets"][detail]["ds"].as_array().unwrap();
            assert_eq!(body["set"]["count"], 5, "{detail}");
            assert_eq!(body["set"]["step_size"], step);
            assert_eq!(body["set"]["data"].as_array().unwrap().len(), ds.len());
            assert_eq!(body["set"]["data"][0]["key"], "user");
            assert_eq!(
                body["set"]["data"][0]["values"].as_array().unwrap().len(),
                ds[0]["values"].as_array().unwrap().len()
            );
            assert_eq!(body["title"], " System Information - Utilization and Processes | Processor");
            assert_eq!(body["y-axis_label"], "[U]tilization ,  [#]Number");
            assert_eq!(body["step"], 60);
            assert_eq!(body["lastupdate"], fetched["lastupdate"]);
            assert!(body.get("sets").is_none());
            let keys: Vec<&String> = body.as_object().unwrap().keys().collect();
            // PHP: configd's keys in order, sets unset, then set, title, y-axis_label.
            assert_eq!(keys, ["step", "lastupdate", "set", "title", "y-axis_label"]);
            let _ = std::fs::remove_dir_all(&dir);
        }

        // PHP re-encodes the 0.0 samples as 0.
        let (socket, _seen, thread) = fake_configd(reply, 2);
        let (app, dir) = diag_app(socket);
        let body = send(&app, "GET", "/api/diagnostics/systemhealth/get_system_health/processor-system/0", "").await;
        thread.join().unwrap();
        let nice = &body["set"]["data"][1];
        assert_eq!(nice["key"], "nice");
        assert!(nice["values"].as_array().unwrap().iter().any(|point| point[1].is_i64()));
        assert!(!body.to_string().contains(".0]"), "zero fractions left in the body");
        let _ = std::fs::remove_dir_all(&dir);

        // No detail, or one that is not an index: the set is empty.
        for uri in [
            "/api/diagnostics/systemhealth/get_system_health/processor-system",
            "/api/diagnostics/systemhealth/get_system_health/processor-system/x",
            "/api/diagnostics/systemhealth/get_system_health/processor-system/9",
        ] {
            let (socket, _seen, thread) = fake_configd(reply, 2);
            let (app, dir) = diag_app(socket);
            let body = send(&app, "GET", uri, "").await;
            thread.join().unwrap();
            assert_eq!(body["set"], json!({"count": 0, "data": [], "step_size": 0}), "{uri}");
            assert_eq!(body["title"], " System Information - Utilization and Processes | Processor");
            let _ = std::fs::remove_dir_all(&dir);
        }

        // An item with no title is just the item name.
        let (socket, _seen, thread) = fake_configd(
            |event| if event == "health list" { DIAG_HEALTH_LIST } else { DIAG_HEALTH_FETCH },
            2,
        );
        let (app, dir) = diag_app(socket);
        let body = send(&app, "GET", "/api/diagnostics/systemhealth/get_system_health/memory-system/0", "").await;
        thread.join().unwrap();
        assert_eq!(body["title"], "Memory");
        assert_eq!(body["y-axis_label"], "");
        let _ = std::fs::remove_dir_all(&dir);

        // The health list key is not the rrd key: PHP fetches '' and gets {}.
        let (socket, seen, thread) = fake_configd(reply, 2);
        let (app, dir) = diag_app(socket);
        let body = send(&app, "GET", "/api/diagnostics/systemhealth/get_system_health/system-processor/0", "").await;
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["health list", "health fetch ''"]);
        assert_eq!(body, php_reference("get_system_health_not_found"));
        let _ = std::fs::remove_dir_all(&dir);

        // configd down: the same error body.
        let (app, dir) = diag_app(missing_socket());
        let body = send(&app, "GET", "/api/diagnostics/systemhealth/get_system_health/processor-system/0", "").await;
        assert_eq!(body, php_reference("get_system_health_not_found"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn diag_system_memory_resources_disk_mbuf_swap() {
        fn reply(event: &str) -> &'static str {
            match event {
                "system show vmstat_mem" => DIAG_VMSTAT,
                "system diag disk" => DIAG_DISK,
                "system show mbuf" => DIAG_MBUF,
                "system show swapinfo" => DIAG_SWAP,
                _ if event.starts_with("system sysctl values ") => DIAG_RESOURCES,
                _ => "",
            }
        }
        let (socket, seen, thread) = fake_configd(reply, 5);
        let (app, dir) = diag_app(socket);
        let memory = send(&app, "GET", "/api/diagnostics/system/memory", "").await;
        let resources = send(&app, "GET", "/api/diagnostics/system/system_resources", "").await;
        let disk = send(&app, "GET", "/api/diagnostics/system/system_disk", "").await;
        let mbuf = send(&app, "GET", "/api/diagnostics/system/system_mbuf", "").await;
        let swap = send(&app, "GET", "/api/diagnostics/system/system_swap", "").await;
        thread.join().unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [
                "system show vmstat_mem",
                "system sysctl values 'hw.physmem,vm.stats.vm.v_page_count,vm.stats.vm.v_inactive_count,vm.stats.vm.v_cache_count,vm.stats.vm.v_free_count,kstat.zfs.misc.arcstats.size'",
                "system diag disk",
                "system show mbuf",
                "system show swapinfo",
            ]
        );
        // 26.7 nests the statistics under `vmstat`, so PHP's totals do not apply.
        assert_eq!(memory, serde_json::from_str::<Value>(DIAG_VMSTAT.trim()).unwrap());
        assert_eq!(memory["vmstat"]["malloc-statistics"]["memory"][0]["type"], "CAM periph");
        // (500501 - (27967 + 0 + 331025)) / 500501 * 2096521216, rounded.
        assert_eq!(
            resources,
            json!({"memory": {"total": "2096521216", "total_frmt": "1999", "used": 592759297, "used_frmt": "565"}})
        );
        assert_eq!(disk, php_reference("system_disk"));
        assert_eq!(mbuf, serde_json::from_str::<Value>(DIAG_MBUF.trim()).unwrap());
        assert_eq!(swap, json!({"swap": []}));
        let _ = std::fs::remove_dir_all(&dir);

        // PHP's own totals when the statistics are at the top level.
        let (socket, _seen, thread) = fake_configd(
            |_| r#"{"malloc-statistics":{"memory":[{"type":"a","memory-use":1024},{"type":"b","memory-use":2000000}]},"memory-zone-statistics":{"zone":[{"name":"z","used":5}]}}"#,
            1,
        );
        let (app, dir) = diag_app(socket);
        let memory = send(&app, "GET", "/api/diagnostics/system/memory", "").await;
        thread.join().unwrap();
        assert_eq!(memory["malloc-statistics"]["memory"][0], json!({"name": "a", "memory-use": 1024}));
        assert_eq!(memory["malloc-statistics"]["totals"], json!({"used": 2001024, "used_fmt": "2,001,024 k"}));
        assert_eq!(memory["memory-zone-statistics"]["totals"], json!({"used": 5, "used_fmt": "5 k"}));
        let _ = std::fs::remove_dir_all(&dir);

        // ARC size is reported when the sysctl is present.
        let (socket, _seen, thread) = fake_configd(
            |_| r#"{"hw.physmem":"1073741824","vm.stats.vm.v_page_count":"1000","vm.stats.vm.v_inactive_count":"100","vm.stats.vm.v_cache_count":"0","vm.stats.vm.v_free_count":"400","kstat.zfs.misc.arcstats.size":"52428800"}"#,
            1,
        );
        let (app, dir) = diag_app(socket);
        let resources = send(&app, "GET", "/api/diagnostics/system/system_resources", "").await;
        thread.join().unwrap();
        assert_eq!(
            resources,
            json!({"memory": {"total": "1073741824", "total_frmt": "1024", "used": 536870912, "used_frmt": "512", "arc": "52428800", "arc_frmt": "50", "arc_txt": "ARC size 50 MB"}})
        );
        let _ = std::fs::remove_dir_all(&dir);

        // configd down: PHP's empty answers.
        let (app, dir) = diag_app(missing_socket());
        assert_eq!(send(&app, "GET", "/api/diagnostics/system/memory", "").await, json!([]));
        assert_eq!(
            send(&app, "GET", "/api/diagnostics/system/system_resources", "").await,
            json!({"memory": {"used": "N/A"}})
        );
        assert_eq!(send(&app, "GET", "/api/diagnostics/system/system_disk", "").await, json!([]));
        for uri in ["/api/diagnostics/system/system_mbuf", "/api/diagnostics/system/system_swap"] {
            let (status, bytes) = send_raw(&app, "GET", uri).await;
            assert_eq!(status, StatusCode::OK);
            assert!(bytes.is_empty(), "{uri}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn diag_firewall_stats_counts_the_filter_log() {
        let (socket, seen, thread) = fake_configd(|_| DIAG_FILTER_LOG, 4);
        let (app, dir) = diag_app(socket);
        let by_interface = send(&app, "GET", "/api/diagnostics/firewall/stats", "").await;
        let by_port = send(&app, "GET", "/api/diagnostics/firewall/stats?group_by=dstport&limit=40", "").await;
        let by_source = send(&app, "GET", "/api/diagnostics/firewall/stats?group_by=srcport&limit=0", "").await;
        let by_missing = send(&app, "GET", "/api/diagnostics/firewall/stats?group_by=nosuchfield", "").await;
        thread.join().unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            ["filter read log '5000'", "filter read log '40'", "filter read log '5000'", "filter read log '5000'"]
        );
        // vtnet0 is labelled with the interface key, since lan has no descr.
        assert_eq!(by_interface, json!([{"label": "lan", "value": 40}]));
        // Numeric keys become PHP integer keys, so the labels are numbers.
        assert_eq!(by_port, json!([{"label": 443, "value": 29}, {"label": 22, "value": 11}]));
        // 40 distinct source ports: the first ten seen, then "other".
        let rows: Value = serde_json::from_str(DIAG_FILTER_LOG.trim()).unwrap();
        let first: Vec<Value> = rows.as_array().unwrap()[..10]
            .iter()
            .map(|row| json!({"label": row["srcport"].as_str().unwrap().parse::<i64>().unwrap(), "value": 1}))
            .collect();
        let mut expected = first;
        expected.push(json!({"label": "other", "value": 30}));
        assert_eq!(by_source, Value::Array(expected));
        assert_eq!(by_missing, json!([]));
        let _ = std::fs::remove_dir_all(&dir);

        // Only GET answers; PHP returns null to anything else.
        let (socket, seen, thread) = fake_configd(|_| DIAG_FILTER_LOG, 1);
        let (app, dir) = diag_app(socket);
        let (status, bytes) = send_raw(&app, "POST", "/api/diagnostics/firewall/stats").await;
        assert_eq!(status, StatusCode::OK);
        assert!(bytes.is_empty());
        let _ = send(&app, "GET", "/api/diagnostics/firewall/stats?group_by=interface", "").await;
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["filter read log '5000'"]);
        let _ = std::fs::remove_dir_all(&dir);

        // configd down: an empty list.
        let (app, dir) = diag_app(missing_socket());
        assert_eq!(send(&app, "GET", "/api/diagnostics/firewall/stats", "").await, json!([]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn diag_cpu_type_formats_the_sysctls() {
        let (socket, seen, thread) = fake_configd(|_| DIAG_CPU, 1);
        let (app, dir) = diag_app(socket);
        let body = send(&app, "GET", "/api/diagnostics/cpu_usage/get_c_p_u_type", "").await;
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["system sysctl values hw.model,kern.smp.cpus,kern.smp.cores"]);
        assert_eq!(body, php_reference("get_c_p_u_type"));
        let _ = std::fs::remove_dir_all(&dir);

        // configd down: PHP formats the missing values as empty strings.
        let (app, dir) = diag_app(missing_socket());
        assert_eq!(
            send(&app, "GET", "/api/diagnostics/cpu_usage/get_c_p_u_type", "").await,
            json!([" ( cores,  threads)"])
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ported_diagnostics_reads_are_not_fixtures() {
        for (module, controller, action) in [
            ("diagnostics", "traffic", "interface"),
            ("diagnostics", "traffic", "top"),
            ("diagnostics", "systemhealth", "get_rrd_list"),
            ("diagnostics", "systemhealth", "get_interfaces"),
            ("diagnostics", "systemhealth", "get_system_health"),
            ("diagnostics", "system", "memory"),
            ("diagnostics", "system", "system_resources"),
            ("diagnostics", "system", "system_disk"),
            ("diagnostics", "system", "system_mbuf"),
            ("diagnostics", "system", "system_swap"),
            ("diagnostics", "firewall", "stats"),
            ("diagnostics", "cpu_usage", "get_c_p_u_type"),
        ] {
            assert!(fixture_status(module, controller, action).is_none(), "{controller}/{action}");
        }
    }
}
