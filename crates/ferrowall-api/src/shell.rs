//! ferrowall's own endpoints for its UI, under `/ferrowall/`. They have no PHP twin: the stock
//! GUI renders these into its pages on the server, and ferrowall's UI reads them instead.
//!
//! - `shell`: the signed-in user, the host, the language, and where the PHP GUI listens;
//! - `translations`: the user's catalog, for the UI's own texts;
//! - `forms/<Vendor>/<Module>/<name>` and `…/grid/<id>`: `getForm()` and `getFormGrid()`.
//!
//! They need a signed-in session but no page privilege: they serve the installed package's
//! definitions, the same for every user, and the data behind them stays behind the ACL.

use std::net::IpAddr;

use bytes::Bytes;
use ferrowall_model::{Document, Element};
use http_body_util::Full;
use hyper::{Method, Response, StatusCode};
use serde_json::{json, Map, Value};

use crate::base::controller_root::{language, signed_in};
use crate::mvc::response::json;
use crate::mvc::session::Session;
use crate::{forms, AppState};

/// What a request to `/ferrowall/` brings.
pub(crate) struct Request<'a> {
    pub method: &'a Method,
    pub path: &'a str,
    pub uri: &'a str,
    pub remote: IpAddr,
}

/// The answer to `request`, with `session` renewed or, when expired, signed out.
pub(crate) fn answer(
    state: &AppState,
    doc: &Document,
    session: Option<&mut Session>,
    request: &Request,
) -> Response<Full<Bytes>> {
    let Some(session) = signed_in(state, doc, session, request.uri, request.remote) else {
        return reply(
            StatusCode::UNAUTHORIZED,
            &json!({"status": 401, "message": "Authentication Failed"}),
        );
    };
    let user = session.username().unwrap_or_default().to_string();
    let language = language(doc, Some(&user));
    let catalog = state.catalog(&language);
    let segments: Vec<&str> = request
        .path
        .trim_start_matches("/ferrowall/")
        .split('/')
        .collect();
    let named = segments.iter().all(|segment| is_name(segment));
    let found = match (request.method == Method::GET && named, segments.as_slice()) {
        (true, ["shell"]) => Some(shell(doc, &user, &language)),
        (true, ["translations"]) => Some(Value::Object(
            catalog
                .entries()
                .map(|(msgid, msgstr)| (msgid.to_string(), Value::String(msgstr.to_string())))
                .collect::<Map<_, _>>(),
        )),
        (true, ["forms", vendor, module, name]) => forms::form(
            &state.app_dir,
            &format!("{vendor}/{module}"),
            name,
            &catalog,
        )
        .ok(),
        (true, ["forms", vendor, module, name, "grid", id]) => forms::form_grid(
            &state.app_dir,
            &format!("{vendor}/{module}"),
            name,
            Some(id),
            None,
            &catalog,
        )
        .ok(),
        _ => None,
    };
    match found {
        Some(value) => reply(StatusCode::OK, &value),
        None => reply(
            StatusCode::NOT_FOUND,
            &json!({"errorMessage": "Endpoint not found"}),
        ),
    }
}

/// A path segment naming a vendor, module, form or grid: letters, digits and `_`.
fn is_name(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// JSON as is: the UI shows text as text, and form help only through its sanitizer.
fn reply(status: StatusCode, value: &Value) -> Response<Full<Bytes>> {
    let mut answer = json(status, value, false);
    answer.headers_mut().insert(
        hyper::header::CACHE_CONTROL,
        hyper::header::HeaderValue::from_static("no-store"),
    );
    answer
}

/// `hostname.domain`, as the stock page title names the system; the hostname alone without
/// a domain.
pub(crate) fn host_name(doc: &Document) -> String {
    let system = doc.root.child("system");
    let text = |name: &str| {
        system
            .and_then(|system| system.child(name))
            .map(Element::text)
            .unwrap_or_default()
    };
    let (hostname, domain) = (text("hostname"), text("domain"));
    if domain.is_empty() {
        hostname
    } else {
        format!("{hostname}.{domain}")
    }
}

/// The shell's facts: the user, `hostname.domain` as the stock page title shows it, the
/// language, and the PHP GUI's `system/webgui` protocol and port (the protocol's own when
/// empty).
fn shell(doc: &Document, user: &str, language: &str) -> Value {
    let system = doc.root.child("system");
    let text = |parent: Option<&Element>, name: &str| {
        parent
            .and_then(|parent| parent.child(name))
            .map(Element::text)
            .unwrap_or_default()
    };
    let host = host_name(doc);
    let webgui = system.and_then(|system| system.child("webgui"));
    let protocol = match text(webgui, "protocol").as_str() {
        "http" => "http",
        _ => "https",
    };
    let port = match text(webgui, "port") {
        port if port.is_empty() => if protocol == "http" { "80" } else { "443" }.to_string(),
        port => port,
    };
    json!({
        "user": user,
        "hostname": host,
        "language": language,
        "php_gui": {"protocol": protocol, "port": port},
    })
}
