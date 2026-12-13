//! The ferrowall server: OPNsense's web GUI API and pages, answered the way the stock PHP GUI
//! answers them.
//!
//! A request is handled in `www/api.php`'s order: the route is resolved (an unknown one is
//! 404 before anything else), the action runs, and its answer is encoded as `Mvc\Response`
//! encodes it.
#![forbid(unsafe_code)]

pub mod acl;
pub mod auth;
pub mod backend;
pub mod backup;
pub mod base;
pub mod captiveportal;
pub mod core;
pub mod cron;
pub mod dhcrelay;
pub mod diagnostics;
pub mod dnsmasq;
pub mod firewall;
pub mod forms;
pub mod guard;
pub mod hostdiscovery;
pub mod ids;
pub mod interfaces;
pub mod ipsec;
pub mod kea;
pub mod menu;
pub mod monit;
pub mod mvc;
pub mod ntpd;
pub mod openvpn;
pub mod php;
pub mod radvd;
pub mod read_cache;
pub mod routes;
pub mod routing;
pub mod server;
mod shell;
mod static_files;
pub mod syslog;
pub mod trafficshaper;
pub mod trust;
pub mod unbound;
pub mod wireguard;
pub mod www;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Body;
use hyper::{Request, Response, StatusCode};
use mvc::stream::AnyBody;

use ferrowall_model::gettext::Catalog;
use ferrowall_model::{Config, Document};
use mvc::response::{api_error, json, response, HTML};
use mvc::router::{ui_page_exists, Call, Endpoints, Reply, Route};

/// The largest request body read. Bodies are read before routing or signing in, so this bounds
/// what an anonymous request makes the server hold; API bodies are small, and uploads (a config
/// restore, a firmware file) will stream when their areas are ported.
pub const MAX_BODY: usize = 4 * 1024 * 1024;

/// An upload's body: a backup restore (System: Configuration: Backups posts the whole file)
/// or a Captive Portal template (its zip as base64 in JSON): the stock GUI's `post_max_size`
/// (200M), and room for the JSON escaping.
pub const UPLOAD_BODY: usize = 256 * 1024 * 1024;

/// The POSTs that carry an upload, read up to [`UPLOAD_BODY`].
const UPLOADS: [&str; 2] = [
    "/ferrowall/www/diag_backup.php",
    "/api/captiveportal/template/save_template",
];

/// The largest body read for a request: [`UPLOAD_BODY`] for the uploads' POSTs only.
pub fn body_limit(method: &hyper::Method, path: &str) -> usize {
    if method == hyper::Method::POST && UPLOADS.contains(&path) {
        UPLOAD_BODY
    } else {
        MAX_BODY
    }
}

/// What every request reads: where OPNsense's MVC tree, `config.xml` and the UI are, configd,
/// and the ACL read from the MVC tree.
#[derive(Debug)]
pub struct AppState {
    /// `/usr/local/opnsense/mvc/app`: models, controllers (for forms and UI routes), menus
    /// and ACLs.
    pub app_dir: PathBuf,
    pub config_path: PathBuf,
    /// AppConfig's `configDefault`, the factory `config.xml`.
    pub config_default: PathBuf,
    /// `pluginctl`, which the legacy pages run for the hooks configd has no action for.
    pub pluginctl: PathBuf,
    /// `getent`, which looks an address up as `gethostbyaddr()` does (the system's
    /// resolver, by nsswitch.conf).
    pub getent: PathBuf,
    /// `/boot/kernel`, where Miscellaneous settings looks for the modules it offers.
    pub kernel_dir: PathBuf,
    /// `/dev`, where the Point-to-Point page looks for serial ports (`/dev/cua*`).
    pub dev_dir: PathBuf,
    /// AppConfig's `contribDir`, `/usr/local/opnsense/contrib`: the mobile providers list.
    pub contrib_dir: PathBuf,
    /// `/etc/regdomain.xml`, the wireless regulatory domains and countries.
    pub regdomain: PathBuf,
    /// The core's version file, which `opnsense-version` reads.
    pub version_file: PathBuf,
    /// The update guard over the installed OPNsense (`/usr/local`), against the verified
    /// manifests.
    pub guard: guard::state::Guard,
    /// `php_uname('v')`: the kernel's version string.
    pub uname_version: String,
    /// The crash reporter's files: `/var/crash`, PHP's error log, and the boot messages.
    pub crash_dir: PathBuf,
    pub php_errors_log: PathBuf,
    pub dmesg_boot: PathBuf,
    /// `/usr/local/opnsense/www/themes`, the GUI themes General settings offers.
    pub themes_dir: PathBuf,
    /// `php_uname('s')` and `php_uname('r')`: the system's name and release.
    pub uname: (String, String),
    pub ui_dir: Option<PathBuf>,
    /// `/usr/local/www`, the legacy pages, which the Firewall menu looks for.
    pub www_dir: PathBuf,
    /// `/usr/local/opnsense/www/js/widgets`, the dashboard's widgets and their `Metadata/`.
    pub widgets_dir: PathBuf,
    /// Whether ferrowall serves TLS, which sets the session cookie's `Secure`.
    pub tls: bool,
    pub configd: backend::Configd,
    /// `/etc/protocols`, `/etc/services` and the country list, for the field types reading them.
    pub system: ferrowall_model::fields::SystemFiles,
    pub sessions: mvc::session::SessionStore,
    pub auth: auth::authentication_factory::AuthenticationFactory,
    /// `/usr/local/share/locale`, where OPNsense installs its catalogs.
    pub locale_dir: PathBuf,
    /// The box's time zone (`/etc/localtime`), as PHP's `date()` and diff print times.
    pub zone: jiff::tz::TimeZone,
    /// Slow reads' answers, kept a few seconds and emptied by every request that isn't a read.
    pub reads: read_cache::ReadCache,
    acl: Mutex<(Instant, Arc<acl::Acl>)>,
    catalogs: Mutex<HashMap<String, Arc<Catalog>>>,
}

/// How long the ACL read from the MVC tree is kept, as `ACL::$aclCacheTTL`.
const ACL_LIFETIME: Duration = Duration::from_secs(3600);

impl AppState {
    pub fn new(
        app_dir: PathBuf,
        config_path: PathBuf,
        ui_dir: Option<PathBuf>,
        tls: bool,
        configd: backend::Configd,
    ) -> AppState {
        let acl = Arc::new(acl::Acl::load(&app_dir));
        AppState {
            app_dir,
            config_path,
            config_default: PathBuf::from("/usr/local/etc/config.xml"),
            pluginctl: PathBuf::from("/usr/local/sbin/pluginctl"),
            getent: PathBuf::from("/usr/bin/getent"),
            themes_dir: PathBuf::from("/usr/local/opnsense/www/themes"),
            kernel_dir: PathBuf::from("/boot/kernel"),
            dev_dir: PathBuf::from("/dev"),
            contrib_dir: PathBuf::from("/usr/local/opnsense/contrib"),
            regdomain: PathBuf::from("/etc/regdomain.xml"),
            version_file: PathBuf::from("/usr/local/opnsense/version/core"),
            guard: guard::state::Guard::new(
                PathBuf::from("/usr/local"),
                PathBuf::from("/usr/local/opnsense/version/core"),
                guard::manifest::verified(),
            ),
            uname_version: rustix::system::uname()
                .version()
                .to_string_lossy()
                .into_owned(),
            crash_dir: PathBuf::from("/var/crash"),
            php_errors_log: PathBuf::from("/var/lib/php/tmp/PHP_errors.log"),
            dmesg_boot: PathBuf::from("/var/run/dmesg.boot"),
            uname: {
                let uname = rustix::system::uname();
                (
                    uname.sysname().to_string_lossy().into_owned(),
                    uname.release().to_string_lossy().into_owned(),
                )
            },
            ui_dir,
            www_dir: PathBuf::from("/usr/local/www"),
            widgets_dir: PathBuf::from("/usr/local/opnsense/www/js/widgets"),
            tls,
            configd,
            system: ferrowall_model::fields::SystemFiles::installed(),
            sessions: mvc::session::SessionStore::installed(),
            auth: auth::authentication_factory::AuthenticationFactory::new(),
            locale_dir: PathBuf::from("/usr/local/share/locale"),
            zone: jiff::tz::TimeZone::system(),
            reads: read_cache::ReadCache::installed(),
            acl: Mutex::new((Instant::now(), acl)),
            catalogs: Mutex::new(HashMap::new()),
        }
    }

    /// OPNsense's catalog for `language` (`de_DE`), read once. A language that isn't a
    /// locale name, or has no catalog installed, is English, as gettext answers with the
    /// msgid when it finds no catalog.
    pub fn catalog(&self, language: &str) -> Arc<Catalog> {
        let is_locale = (2..=16).contains(&language.len())
            && language
                .bytes()
                .all(|byte| byte.is_ascii_alphabetic() || byte == b'_');
        if !is_locale {
            return Arc::new(Catalog::default());
        }
        let mut catalogs = self
            .catalogs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let catalog = catalogs.entry(language.to_string()).or_insert_with(|| {
            let path = self
                .locale_dir
                .join(language)
                .join("LC_MESSAGES/OPNsense.mo");
            Arc::new(Catalog::load(&path).unwrap_or_else(|err| {
                if language != "en_US" {
                    ferrowall_model::syslog::log(
                        ferrowall_model::syslog::Facility::Local4,
                        ferrowall_model::syslog::Severity::Warning,
                        "ferrowall",
                        &format!("no catalog for {language}, using English: {err}"),
                    );
                }
                Catalog::default()
            }))
        });
        Arc::clone(catalog)
    }

    /// `config.xml` as it is now, read off the request workers.
    pub async fn document(&self) -> Result<Arc<Document>, ferrowall_model::Error> {
        let path = self.config_path.clone();
        tokio::task::spawn_blocking(move || {
            Config::open(&path).map(|config| Arc::new(config.document))
        })
        .await
        .map_err(|_| ferrowall_model::Error::Model("reading config.xml did not finish".into()))?
    }

    /// The ACL, read again from the MVC tree once it is an hour old, so an update's new
    /// privileges arrive without a restart.
    pub fn acl(&self) -> Arc<acl::Acl> {
        let mut cached = self
            .acl
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if cached.0.elapsed() > ACL_LIFETIME {
            *cached = (Instant::now(), Arc::new(acl::Acl::load(&self.app_dir)));
        }
        Arc::clone(&cached.1)
    }
}

/// The request handler: the state and the API table.
#[derive(Clone)]
pub struct Router {
    state: Arc<AppState>,
    api: Arc<Endpoints>,
}

pub fn router(state: Arc<AppState>, api: Endpoints) -> Router {
    Router {
        state,
        api: Arc::new(api),
    }
}

/// The address a connection came in on, which the DNS-rebind check reads (`SERVER_ADDR`).
#[derive(Debug, Clone, Copy)]
pub struct Connection {
    pub local: SocketAddr,
}

/// The API actions ferrowall answers.
pub fn endpoints() -> Endpoints {
    let mut api = Endpoints::default();
    auth::routes(&mut api);
    trust::routes(&mut api);
    core::routes(&mut api);
    cron::routes(&mut api);
    routing::routes(&mut api);
    routes::routes(&mut api);
    interfaces::routes(&mut api);
    firewall::routes(&mut api);
    ipsec::routes(&mut api);
    wireguard::routes(&mut api);
    unbound::routes(&mut api);
    radvd::routes(&mut api);
    dhcrelay::routes(&mut api);
    kea::routes(&mut api);
    captiveportal::routes(&mut api);
    dnsmasq::routes(&mut api);
    ids::routes(&mut api);
    monit::routes(&mut api);
    ntpd::routes(&mut api);
    openvpn::routes(&mut api);
    trafficshaper::routes(&mut api);
    hostdiscovery::routes(&mut api);
    diagnostics::routes(&mut api);
    syslog::routes(&mut api);
    api
}

/// The pieces of a request every path reads.
struct Incoming {
    method: hyper::Method,
    uri: String,
    path: String,
    query: String,
    headers: hyper::HeaderMap,
    local: Option<SocketAddr>,
    body: Bytes,
}

/// Headers as lighttpd hands them to PHP. Over HTTP/2 a browser sends no `Host` (hyper puts
/// `:authority` in the URI), and each cookie in its own `cookie` field, which HTTP/1.1's single
/// header joins with `; ` (RFC 9113 §8.2.3).
fn normalize_headers(parts: &mut hyper::http::request::Parts) {
    if !parts.headers.contains_key(hyper::header::HOST) {
        if let Some(authority) = parts.uri.authority() {
            if let Ok(value) = hyper::header::HeaderValue::from_str(authority.as_str()) {
                parts.headers.insert(hyper::header::HOST, value);
            }
        }
    }
    let cookies: Vec<&[u8]> = parts
        .headers
        .get_all(hyper::header::COOKIE)
        .iter()
        .map(hyper::header::HeaderValue::as_bytes)
        .collect();
    if cookies.len() > 1 {
        let joined = cookies.join(&b"; "[..]);
        if let Ok(value) = hyper::header::HeaderValue::from_bytes(&joined) {
            parts.headers.insert(hyper::header::COOKIE, value);
        }
    }
}

impl Incoming {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }
}

impl Router {
    /// A request that isn't a read empties the read cache before it is routed, whatever its
    /// route (API, legacy page, upload) and even if it is then refused, and again once it is
    /// answered, so a read sent while it ran keeps nothing that predates it.
    pub async fn handle<B>(&self, request: Request<B>, remote: SocketAddr) -> Response<AnyBody>
    where
        B: Body + Send + 'static,
        B::Data: Send,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let uri = request.uri().path_and_query().map_or_else(
            || request.uri().path().to_string(),
            |raw| raw.as_str().to_string(),
        );
        if read_cache::is_read_request(request.method(), &uri) {
            return self.route(request, remote, uri).await;
        }
        self.state.reads.forget_all();
        let answer = self.route(request, remote, uri).await;
        self.state.reads.forget_all();
        answer
    }

    async fn route<B>(
        &self,
        request: Request<B>,
        remote: SocketAddr,
        uri: String,
    ) -> Response<AnyBody>
    where
        B: Body + Send + 'static,
        B::Data: Send,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let remote = remote.ip().to_canonical();
        let path = request.uri().path().to_string();
        let local = request
            .extensions()
            .get::<Connection>()
            .map(|connection| connection.local);
        let (mut parts, body) = request.into_parts();
        normalize_headers(&mut parts);
        let limit = body_limit(&parts.method, &path);
        let Ok(body) = Limited::new(body, limit).collect().await else {
            return response(StatusCode::PAYLOAD_TOO_LARGE, HTML, "").map(AnyBody::from);
        };
        let incoming = Incoming {
            query: parts.uri.query().unwrap_or("").to_string(),
            method: parts.method,
            headers: parts.headers,
            uri,
            path,
            local,
            body: body.to_bytes(),
        };
        if incoming.path.starts_with("/api/") {
            return self.api(incoming, remote).await;
        }
        let answer = if incoming.path.starts_with("/ui/") {
            self.ui(&incoming, remote).await
        } else if incoming.path.starts_with("/ferrowall/www/") {
            self.legacy_data(&incoming, remote).await
        } else if incoming.path.starts_with("/ferrowall/") {
            self.shell(&incoming, remote).await
        } else if incoming.path == "/" || incoming.path.ends_with(".php") {
            self.legacy(&incoming, remote).await
        } else {
            self.state
                .ui_dir
                .as_deref()
                .and_then(|ui| static_files::file(ui, &incoming.path))
                .unwrap_or_else(static_files::not_found)
        };
        answer.map(AnyBody::from)
    }

    fn session(&self, incoming: &Incoming) -> Option<mvc::session::Session> {
        mvc::session::cookie(incoming.header("cookie")).and_then(|id| self.state.sessions.find(&id))
    }

    async fn api(&self, incoming: Incoming, remote: std::net::IpAddr) -> Response<AnyBody> {
        let Some(route) = Route::parse("/api/", &incoming.uri) else {
            return api_error(StatusCode::NOT_FOUND, "Endpoint not found").map(AnyBody::from);
        };
        let Some(handler) = self.api.resolve(&route) else {
            return api_error(StatusCode::NOT_FOUND, "Endpoint not found").map(AnyBody::from);
        };
        let Ok(doc) = self.state.document().await else {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unexpected error, check log for details",
            )
            .map(AnyBody::from);
        };
        let request = base::api_controller_base::Request {
            method: &incoming.method,
            uri: &incoming.uri,
            remote,
            authorization: incoming.header("authorization"),
            csrf_header: incoming.header("x-csrftoken"),
            content_type: incoming.header("content-type").unwrap_or(""),
            body: &incoming.body,
        };
        let authorized = match base::api_controller_base::before_execute_route(
            &self.state,
            Arc::clone(&doc),
            self.session(&incoming),
            request,
        )
        .await
        {
            Ok(authorized) => authorized,
            Err(answer) => return answer.map(AnyBody::from),
        };
        let api_key = match &authorized.caller {
            base::api_controller_base::Caller::Key(key) => Some(key.clone()),
            base::api_controller_base::Caller::Session(_) => None,
        };
        let escaped = api_key.is_none();
        // setLang(): a session's language; an API key call never reaches it and is answered
        // untranslated.
        let language = match api_key {
            Some(_) => "en_US".to_string(),
            None => base::controller_root::language(&doc, Some(authorized.user.name.as_str())),
        };
        let catalog = self.state.catalog(&language);
        let call = Call {
            state: Arc::clone(&self.state),
            route,
            method: incoming.method.clone(),
            query: incoming.query.clone(),
            uri: incoming.uri.clone(),
            post: authorized.post,
            user: Some(authorized.user),
            remote,
            should_change_password: authorized.should_change_password,
            api_key,
            catalog,
        };
        // An action that fails is api.php's catch-all: 500, and the details only in the log.
        let answer = match tokio::spawn(handler(call)).await {
            Ok(Reply::Json(status, value)) => json(status, &value, escaped),
            Ok(Reply::Text(status, text)) => response(status, HTML, text),
            Ok(Reply::Error(status, value)) => mvc::response::api_error_value(status, &value),
            Ok(Reply::Stream(streamed)) => return mvc::response::streamed(streamed),
            Err(_) => api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unexpected error, check log for details",
            ),
        };
        answer.map(AnyBody::from)
    }

    /// A legacy page's data and save (`www/legacy.rs`), off the request workers: a save may
    /// wait for the config lock.
    async fn legacy_data(
        &self,
        incoming: &Incoming,
        remote: std::net::IpAddr,
    ) -> Response<Full<Bytes>> {
        let Ok(doc) = self.state.document().await else {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unexpected error, check log for details",
            );
        };
        let state = Arc::clone(&self.state);
        let mut session = self.session(incoming);
        let (method, path, uri, body) = (
            incoming.method.clone(),
            incoming.path.clone(),
            incoming.uri.clone(),
            incoming.body.clone(),
        );
        let csrf = incoming.header("x-csrftoken").map(String::from);
        let host = incoming.header("host").unwrap_or("").to_string();
        let user_agent = incoming.header("user-agent").map(String::from);
        tokio::task::spawn_blocking(move || {
            let request = www::legacy::Request {
                method: &method,
                path: &path,
                uri: &uri,
                remote,
                csrf_header: csrf.as_deref(),
                host: &host,
                user_agent: user_agent.as_deref(),
                body: &body,
            };
            www::legacy::answer(&state, &doc, session.as_mut(), &request)
        })
        .await
        .unwrap_or_else(|_| {
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unexpected error, check log for details",
            )
        })
    }

    /// One of ferrowall's own endpoints for its UI (`shell.rs`), which read the installed
    /// menus and forms off the request workers.
    async fn shell(&self, incoming: &Incoming, remote: std::net::IpAddr) -> Response<Full<Bytes>> {
        let Ok(doc) = self.state.document().await else {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unexpected error, check log for details",
            );
        };
        let state = Arc::clone(&self.state);
        let mut session = self.session(incoming);
        let (method, path, uri) = (
            incoming.method.clone(),
            incoming.path.clone(),
            incoming.uri.clone(),
        );
        tokio::task::spawn_blocking(move || {
            let request = shell::Request {
                method: &method,
                path: &path,
                uri: &uri,
                remote,
            };
            shell::answer(&state, &doc, session.as_mut(), &request)
        })
        .await
        .unwrap_or_else(|_| {
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unexpected error, check log for details",
            )
        })
    }

    /// An MVC page: `doAuth()`, then the page must exist, a POST must carry the CSRF token in
    /// its form (403; the header doesn't count) and HEAD, PUT, DELETE, PATCH and OPTIONS are
    /// refused (405), then the UI with the session's CSRF token.
    async fn ui(&self, incoming: &Incoming, remote: std::net::IpAddr) -> Response<Full<Bytes>> {
        let exists = Route::parse("/ui/", &incoming.uri)
            .is_some_and(|route| ui_page_exists(&self.state.app_dir, &route));
        if !exists && incoming.uri == "/ui/user_portal" {
            // index.php: the unroutable user portal is the legacy password page, before any
            // controller's sign-in check (authgui sends a must-change-password user here).
            return mvc::response::redirect("/system_usermanager_passwordmg.php");
        }
        let Ok(doc) = self.state.document().await else {
            return response(StatusCode::INTERNAL_SERVER_ERROR, HTML, "");
        };
        let mut session = self.session(incoming);
        if let Err(answer) = base::controller_root::do_auth(
            &self.state,
            &doc,
            session.as_mut(),
            &incoming.uri,
            remote,
        ) {
            return *answer;
        }
        let Some(mut session) = session.filter(|_| exists) else {
            return static_files::not_found();
        };
        if incoming.method == hyper::Method::POST {
            // `$_POST`: a urlencoded or multipart form; any other body leaves it empty.
            let kind = incoming
                .header("content-type")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let post = if kind.starts_with("application/x-www-form-urlencoded") {
                mvc::request::parse_input(&String::from_utf8_lossy(&incoming.body))
            } else if kind.starts_with("multipart/form-data") {
                let header = incoming.header("content-type").unwrap_or_default();
                mvc::request::parse_multipart(&incoming.body, header)
            } else {
                serde_json::Value::Array(Vec::new())
            };
            if !www::csrf::check(&session, &post, None) {
                return response(StatusCode::FORBIDDEN, HTML, "");
            }
        }
        let refused = [
            hyper::Method::HEAD,
            hyper::Method::PUT,
            hyper::Method::DELETE,
            hyper::Method::PATCH,
            hyper::Method::OPTIONS,
        ];
        if refused.contains(&incoming.method) {
            return response(StatusCode::METHOD_NOT_ALLOWED, HTML, "");
        }
        // 26.7.10's one server-side UI action: the rule lookup's redirect.
        let lookup = Route::parse("/ui/", &incoming.uri).is_some_and(|route| {
            route.namespace == "Diagnostics"
                && route.controller == "FirewallController"
                && route.action == "ruleLookupAction"
        });
        if lookup {
            let query = incoming.uri.split_once('?').map_or("", |(_, query)| query);
            let query = query.split('#').next().unwrap_or_default();
            return diagnostics::firewall::rule_lookup(&self.state, &doc, &incoming.method, query);
        }
        self.ui_page(&mut session)
    }

    /// The UI's page with the session's CSRF token in its `csrf-token` meta tag, as the stock
    /// layout writes it into its script setup.
    fn ui_page(&self, session: &mut mvc::session::Session) -> Response<Full<Bytes>> {
        let (_, token) = mvc::security::tokens(session);
        let _ = self.state.sessions.save(session);
        let Some(ui) = self.state.ui_dir.as_deref() else {
            return static_files::not_found();
        };
        match std::fs::read_to_string(ui.join("index.html")) {
            Ok(page) => response(
                StatusCode::OK,
                HTML,
                page.replace(
                    "<meta name=\"csrf-token\" content=\"\"",
                    &format!("<meta name=\"csrf-token\" content=\"{token}\""),
                ),
            ),
            Err(_) => static_files::not_found(),
        }
    }

    /// A legacy page (`/`, `*.php`): `csrf.inc`, `authgui.inc`, the page's own access check,
    /// then the UI.
    async fn legacy(&self, incoming: &Incoming, remote: std::net::IpAddr) -> Response<Full<Bytes>> {
        let Ok(doc) = self.state.document().await else {
            return response(StatusCode::INTERNAL_SERVER_ERROR, HTML, "");
        };
        let mut session = self
            .session(incoming)
            .unwrap_or_else(|| self.state.sessions.start());
        let urlencoded = incoming.header("content-type").is_some_and(|kind| {
            kind.to_ascii_lowercase()
                .starts_with("application/x-www-form-urlencoded")
        });
        let post = if urlencoded {
            mvc::request::parse_input(&String::from_utf8_lossy(&incoming.body))
        } else {
            serde_json::Value::Array(Vec::new())
        };
        let answer = if incoming.method != hyper::Method::GET
            && !www::csrf::check(&session, &post, incoming.header("x-csrftoken"))
        {
            www::csrf::refused()
        } else {
            let visit = www::authgui::Visit {
                uri: &incoming.uri,
                path: &incoming.path,
                query: &incoming.query,
                post: &post,
                remote,
                host: incoming.header("host").unwrap_or(""),
                local: incoming.local,
                referer: incoming.header("referer"),
            };
            match www::authgui::session_auth(&self.state, &doc, &mut session, &visit).await {
                www::authgui::Outcome::LoggedOut(answer) => return answer,
                www::authgui::Outcome::Answer(answer) => answer,
                www::authgui::Outcome::SignedIn => {
                    match www::authgui::page_access(&self.state, &doc, &session, &visit) {
                        Some(answer) => answer,
                        None if incoming.path == "/system_general.php"
                            && incoming.method == hyper::Method::GET
                            && wants_picture(&incoming.query) =>
                        {
                            www::system_general::picture(&doc)
                        }
                        None if incoming.path == "/getserviceproviders.php" => {
                            // `$_REQUEST`: the posted values over the query's.
                            let mut request = serde_json::Map::new();
                            for found in [mvc::request::parse_input(&incoming.query), post.clone()]
                            {
                                if let serde_json::Value::Object(fields) = found {
                                    request.extend(fields);
                                }
                            }
                            let request = serde_json::Value::Object(request);
                            let (kind, body) =
                                www::getserviceproviders::answer(&self.state.contrib_dir, &request);
                            mvc::response::response(StatusCode::OK, kind, body)
                        }
                        None => self.ui_page(&mut session),
                    }
                }
            }
        };
        let _ = self.state.sessions.save(&session);
        self.with_cookie(answer, &session)
    }

    /// The session's cookie on an answer, when the session is new to the browser.
    fn with_cookie(
        &self,
        mut answer: Response<Full<Bytes>>,
        session: &mvc::session::Session,
    ) -> Response<Full<Bytes>> {
        if session.is_new {
            if let Ok(cookie) = mvc::session::set_cookie(&session.id, self.state.tls).parse() {
                answer
                    .headers_mut()
                    .append(hyper::header::SET_COOKIE, cookie);
            }
        }
        answer
    }
}

/// `!empty($_GET['getpic'])`: the query names `getpic` with a value PHP's `empty()` takes for
/// set (not `""` or `"0"`; an array when it holds anything).
fn wants_picture(query: &str) -> bool {
    match mvc::request::parse_input(query).get("getpic") {
        Some(serde_json::Value::String(text)) => !php::empty_text(text),
        Some(serde_json::Value::Array(items)) => !items.is_empty(),
        Some(serde_json::Value::Object(items)) => !items.is_empty(),
        _ => false,
    }
}
