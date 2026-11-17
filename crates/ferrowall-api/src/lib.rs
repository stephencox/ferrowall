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
pub mod core;
pub mod forms;
pub mod menu;
pub mod mvc;
pub mod server;
mod static_files;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Body;
use hyper::header::CONTENT_TYPE;
use hyper::{Request, Response, StatusCode};

use mvc::request::post_data;
use mvc::response::{api_error, json, response, HTML};
use mvc::router::{ui_page_exists, Call, Endpoints, Reply, Route};

/// The largest request body read, as a bound on what one request may make the server hold.
const MAX_BODY: usize = 64 * 1024 * 1024;

/// What every request reads: where OPNsense's MVC tree, `config.xml` and the UI are, configd,
/// and the ACL read from the MVC tree.
#[derive(Debug)]
pub struct AppState {
    /// `/usr/local/opnsense/mvc/app`: models, controllers (for forms and UI routes), menus
    /// and ACLs.
    pub app_dir: PathBuf,
    pub config_path: PathBuf,
    pub ui_dir: Option<PathBuf>,
    /// `/usr/local/www`, the legacy pages, which the Firewall menu looks for.
    pub www_dir: PathBuf,
    /// Whether ferrowall serves TLS, which sets the session cookie's `Secure`.
    pub tls: bool,
    pub configd: backend::Configd,
    acl: Mutex<(Instant, Arc<acl::Acl>)>,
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
            ui_dir,
            www_dir: PathBuf::from("/usr/local/www"),
            tls,
            configd,
            acl: Mutex::new((Instant::now(), acl)),
        }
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

impl Router {
    pub async fn handle<B>(&self, request: Request<B>, _remote: SocketAddr) -> Response<Full<Bytes>>
    where
        B: Body + Send + 'static,
        B::Data: Send,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let uri = request.uri().path_and_query().map_or_else(
            || request.uri().path().to_string(),
            |raw| raw.as_str().to_string(),
        );
        let path = request.uri().path().to_string();
        if path.starts_with("/api/") {
            self.api(request, uri).await
        } else if path.starts_with("/ui/") {
            self.ui(&uri)
        } else {
            self.state
                .ui_dir
                .as_deref()
                .and_then(|ui| static_files::file(ui, &path))
                .unwrap_or_else(static_files::not_found)
        }
    }

    async fn api<B>(&self, request: Request<B>, uri: String) -> Response<Full<Bytes>>
    where
        B: Body + Send + 'static,
        B::Data: Send,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let Some(route) = Route::parse("/api/", &uri) else {
            return api_error(StatusCode::NOT_FOUND, "Endpoint not found");
        };
        let Some(handler) = self.api.resolve(&route) else {
            return api_error(StatusCode::NOT_FOUND, "Endpoint not found");
        };
        let (parts, body) = request.into_parts();
        let Ok(body) = Limited::new(body, MAX_BODY).collect().await else {
            return response(StatusCode::PAYLOAD_TOO_LARGE, HTML, "");
        };
        let content_type = parts
            .headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok());
        let call = Call {
            state: Arc::clone(&self.state),
            route,
            method: parts.method.clone(),
            query: parts.uri.query().unwrap_or("").to_string(),
            uri,
            post: post_data(content_type, &body.to_bytes()),
        };
        // An action that fails is api.php's catch-all: 500, and the details only in the log.
        match tokio::spawn(handler(call)).await {
            Ok(Reply::Json(status, value)) => json(status, &value, true),
            Ok(Reply::Text(status, text)) => response(status, HTML, text),
            Err(_) => api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unexpected error, check log for details",
            ),
        }
    }

    fn ui(&self, uri: &str) -> Response<Full<Bytes>> {
        let page =
            Route::parse("/ui/", uri).filter(|route| ui_page_exists(&self.state.app_dir, route));
        match (page, self.state.ui_dir.as_deref()) {
            (Some(_), Some(ui)) => static_files::index(ui).unwrap_or_else(static_files::not_found),
            _ => static_files::not_found(),
        }
    }
}
