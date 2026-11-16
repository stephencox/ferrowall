//! Pages ported area by area from the PHP GUI, one module per top-level menu
//! section. Every `/api/...` route asks `answer` first, so an area can take
//! over an action (or add a new one) without touching the older handlers in
//! `lib.rs`. An area returns `None` for anything it does not own.

use axum::http::Uri;
use axum::response::Response;
use serde_json::Value;

use crate::App;

pub(crate) mod firewall;
mod interfaces;
mod lobby;
mod services;
pub(crate) use services::Access;
mod system;
pub(crate) use system::save_config;
pub(crate) use system::general_picture;
pub(crate) use system::{configdp, md5_hex, php_floats as system_php_floats, portal_authenticate, portal_group_allowed, url_decode, value_text};
mod vpn;
pub(crate) mod whole;

/// One API call as the PHP router sees it: `/api/<module>/<controller>/<action>/<args...>`.
pub struct Request<'a> {
    pub is_get: bool,
    pub module: &'a str,
    pub controller: &'a str,
    pub action: &'a str,
    pub args: &'a [&'a str],
    pub uri: &'a Uri,
    pub body: Option<&'a Value>,
}

impl Request<'_> {
    /// The path segment after the action, as PHP passes `$uuid`/`$name` arguments.
    pub fn arg(&self, index: usize) -> Option<&str> {
        self.args.get(index).copied()
    }

    /// A query-string parameter (`?group_by=...`), as PHP's `$this->request->get()`.
    pub fn query(&self, name: &str) -> Option<String> {
        self.uri.query().and_then(|query| {
            query.split('&').find_map(|pair| {
                let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                (key == name).then(|| value.to_string())
            })
        })
    }
}

/// `CaptivePortal\Api\AccessController` (no session; see `services::portal_access`).
pub(crate) async fn captive_access(app: &App, action: &str, access: &services::Access<'_>) -> Response {
    services::portal_access_answer(app, action, access).await
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if let Some(response) = lobby::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = system::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = interfaces::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = firewall::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = vpn::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = services::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = whole::answer(app, request).await {
        return Some(response);
    }
    system::generic_get(app, request)
}

/// An app on a temp copy of `config` that talks to `socket` (for area tests).
#[cfg(test)]
pub(crate) fn system_testing_app(config: &str, socket: std::path::PathBuf) -> (App, std::path::PathBuf) {
    system::testing_app(config, socket)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_reads_args_and_query() {
        let uri: Uri = "/api/diagnostics/firewall/stats?group_by=dstport&limit=200".parse().unwrap();
        let request = Request { is_get: true, module: "diagnostics", controller: "firewall", action: "stats", args: &["lan"], uri: &uri, body: None };
        assert_eq!(request.arg(0), Some("lan"));
        assert_eq!(request.arg(1), None);
        assert_eq!(request.query("group_by").as_deref(), Some("dstport"));
        assert_eq!(request.query("limit").as_deref(), Some("200"));
        assert_eq!(request.query("missing"), None);
        assert!(request.is_get && request.body.is_none());
        assert_eq!((request.module, request.controller, request.action), ("diagnostics", "firewall", "stats"));
    }
}
