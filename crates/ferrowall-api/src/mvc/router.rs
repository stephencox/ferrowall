//! `Mvc/Router.php`: a request URI to a namespace, controller, action and parameters, and the
//! table of the API actions ferrowall answers.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;

use hyper::{Method, StatusCode};
use serde_json::Value;

use crate::AppState;

/// A routed request, with names as `Router::parsePath()` builds them: `firewall_nat` becomes
/// `FirewallNat`, `alias_util` becomes `AliasUtilController`, and `search_item` becomes
/// `searchItemAction`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub namespace: String,
    pub controller: String,
    pub action: String,
    /// The path segments after the action, as sent: they are not URL-decoded.
    pub params: Vec<String>,
}

impl Route {
    /// `Router::routeRequest()` up to dispatch: the path of the raw URI (no query), which
    /// must start with `prefix`, split on `/` with empty segments dropped. The action
    /// defaults to `indexAction`; under `/ui/` the controller defaults to `IndexController`,
    /// as `www/index.php` sets it. `None` when there is no namespace or controller.
    pub fn parse(prefix: &str, request_uri: &str) -> Option<Route> {
        let path = request_uri.split(['?', '#']).next().unwrap_or("");
        let path = format!("/{}", path.trim_start_matches('/'));
        let rest = path.strip_prefix(prefix)?;
        let mut segments = rest.split('/').filter(|segment| !segment.is_empty());
        let namespace = camel(segments.next()?);
        let controller = match segments.next() {
            Some(segment) => format!("{}Controller", camel(segment)),
            None if prefix == "/ui/" => "IndexController".to_string(),
            None => return None,
        };
        let action = match segments.next() {
            Some(segment) => format!("{}Action", lcfirst(&camel(segment))),
            None => "indexAction".to_string(),
        };
        Some(Route {
            namespace,
            controller,
            action,
            params: segments.map(String::from).collect(),
        })
    }
}

/// `str_replace('_', '', ucwords($segment, '_'))`.
pub(crate) fn camel(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    let mut upper = true;
    for c in segment.chars() {
        if c == '_' {
            upper = true;
            continue;
        }
        out.push(if upper { c.to_ascii_uppercase() } else { c });
        upper = false;
    }
    out
}

fn lcfirst(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_ascii_lowercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// One API request, as an action sees it.
#[derive(Debug, Clone)]
pub struct Call {
    /// The server's paths and configd.
    pub state: Arc<AppState>,
    pub route: Route,
    pub method: Method,
    /// The raw request URI (`REQUEST_URI`).
    pub uri: String,
    /// The raw query string.
    pub query: String,
    /// `$_POST`: the decoded JSON body, or the `parse_str()` of a form.
    pub post: Value,
    /// The signed-in user, or the owner of the API key.
    pub user: Option<crate::auth::User>,
    pub remote: std::net::IpAddr,
    /// The session's `user_shouldChangePassword`.
    pub should_change_password: bool,
    /// The API key the call came with, if any.
    pub api_key: Option<String>,
    /// The language `setLang()` chose for this call.
    pub catalog: Arc<ferrowall_model::gettext::Catalog>,
}

impl Call {
    /// configd for this call: a read takes the listed actions' answers from the read cache,
    /// decided as the router decided whether to empty it.
    pub fn configd(&self) -> crate::backend::RequestConfigd {
        let read = crate::read_cache::is_read_request(&self.method, &self.uri);
        crate::backend::RequestConfigd::new(&self.state.configd, read.then_some(&self.state.reads))
    }

    /// `Config::getRevisionContext()` for this call: `user@address`, the request URI, the
    /// API key for a key client, and `description` when the caller gives one.
    pub fn revision(&self, description: Option<String>) -> ferrowall_model::Revision {
        let name = self
            .user
            .as_ref()
            .map_or("(root)", |user| user.name.as_str());
        let username = if name.contains('@') {
            name.to_string()
        } else {
            format!("{name}@{}", self.remote)
        };
        ferrowall_model::Revision {
            username,
            uri: self.uri.clone(),
            extra: Vec::new(),
            description,
            api_token: self.api_key.clone(),
        }
    }
}

/// What an action answers: an array (encoded by `Mvc\Response`), text sent as it is, or
/// configd's output streamed.
#[derive(Debug)]
pub enum Reply {
    Json(StatusCode, Value),
    Text(StatusCode, String),
    /// An error as `api.php`'s `error_output()` writes it (`errorMessage`, and a
    /// `UserException`'s `errorTitle` and `errorLevel`).
    Error(StatusCode, Value),
    Stream(super::stream::Streamed),
}

impl Reply {
    /// What `afterExecuteRoute()` sends for an action's result: an array as JSON, a string as
    /// it is, anything else (null, a number, `true`) as an empty body.
    pub fn from_php(value: Option<Value>) -> Reply {
        match value {
            Some(value @ (Value::Object(_) | Value::Array(_))) => {
                Reply::Json(StatusCode::OK, value)
            }
            Some(Value::String(text)) => Reply::Text(StatusCode::OK, text),
            _ => Reply::Text(StatusCode::OK, String::new()),
        }
    }
}

pub type Handler = fn(Call) -> Pin<Box<dyn Future<Output = Reply> + Send>>;

struct Entry {
    namespace: String,
    controller: String,
    /// `None` for a controller's `__call()`: any action it has no method for.
    action: Option<String>,
    handler: Handler,
}

/// The API actions ferrowall answers, by module, controller and action in URL form.
#[derive(Default)]
pub struct Endpoints {
    entries: Vec<Entry>,
}

impl Reply {
    /// PHP's answer when there is no action to call: no method by that name, or one called
    /// without a required argument (`setItemAction($uuid)` without a uuid).
    pub fn not_found() -> Reply {
        Reply::Error(
            hyper::StatusCode::NOT_FOUND,
            serde_json::json!({ "errorMessage": "Endpoint not found" }),
        )
    }

    /// PHP's answer to an Error the action threw (an ArgumentCountError from `__call()`
    /// passing no argument on, a TypeError).
    pub fn unexpected() -> Reply {
        Reply::Error(
            hyper::StatusCode::INTERNAL_SERVER_ERROR,
            serde_json::json!({ "errorMessage": "Unexpected error, check log for details" }),
        )
    }
}

/// A required route argument (`$uuid`): the first parameter, when given and not empty.
pub fn required(call: &Call) -> Option<String> {
    call.route
        .params
        .first()
        .cloned()
        .filter(|uuid| !uuid.is_empty())
}

impl Endpoints {
    /// Adds `/api/<module>/<controller>/<action>`, for example
    /// `route("core", "menu", "search", core::menu::search)`.
    pub fn route(&mut self, module: &str, controller: &str, action: &str, handler: Handler) {
        self.entries.push(Entry {
            namespace: camel(module),
            controller: format!("{}Controller", camel(controller)),
            action: Some(format!("{}Action", lcfirst(&camel(action)))),
            handler,
        });
    }

    /// Adds a controller's `__call()`: every `/api/<module>/<controller>/<name>` without a
    /// route of its own goes to `handler`, which finds `<name>Action` in `call.route.action`.
    pub fn route_prefix(&mut self, module: &str, controller: &str, handler: Handler) {
        self.entries.push(Entry {
            namespace: camel(module),
            controller: format!("{}Controller", camel(controller)),
            action: None,
            handler,
        });
    }

    /// The handler for a route. As in PHP, the namespace matches in any case (the router's
    /// case-insensitive directory search), the controller only exactly (its file name on a
    /// case-sensitive disk), and the action in any case (PHP method names).
    pub fn resolve(&self, route: &Route) -> Option<Handler> {
        let ours = |entry: &&Entry| {
            entry.namespace.eq_ignore_ascii_case(&route.namespace)
                && entry.controller == route.controller
        };
        // A method of its own first, then `__call()`.
        self.entries
            .iter()
            .filter(ours)
            .find(|entry| {
                entry
                    .action
                    .as_ref()
                    .is_some_and(|action| action.eq_ignore_ascii_case(&route.action))
            })
            .or_else(|| {
                self.entries
                    .iter()
                    .filter(ours)
                    .find(|entry| entry.action.is_none())
            })
            .map(|entry| entry.handler)
    }
}

/// `Router::resolveNamespace()` for a UI page: whether some vendor under `controllers/` has
/// `<Namespace>/<Controller>.php`, the namespace directory found in any case. ferrowall only
/// looks for the file; it never runs it.
pub(crate) fn ui_page_exists(app_dir: &Path, route: &Route) -> bool {
    let Ok(vendors) = std::fs::read_dir(app_dir.join("controllers")) else {
        return false;
    };
    vendors.flatten().any(|vendor| {
        let Ok(namespaces) = std::fs::read_dir(vendor.path()) else {
            return false;
        };
        namespaces.flatten().any(|namespace| {
            namespace
                .file_name()
                .to_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(&route.namespace))
                && namespace
                    .path()
                    .join(format!("{}.php", route.controller))
                    .is_file()
        })
    })
}
