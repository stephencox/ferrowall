//! `ApiControllerBase::beforeExecuteRoute()`: an API call comes with an API key in its
//! `Authorization` header, or with the session of a signed-in browser and, for writes, its
//! CSRF token. Each gets its own answer when refused.

use std::net::IpAddr;
use std::sync::Arc;

use base64::Engine;
use bytes::Bytes;
use ferrowall_model::syslog::{self, Facility, Severity};
use ferrowall_model::{Backend, Document};
use http_body_util::Full;
use hyper::{Method, Response, StatusCode};
use serde_json::{json, Value};

use super::controller_root::{do_auth, Refusal};
use crate::auth::{api, User};
use crate::mvc::request::parse_input;
use crate::mvc::response::{json as json_response, response, HTML};
use crate::mvc::security;
use crate::mvc::session::Session;
use crate::AppState;

/// Who an authorized call came from.
#[derive(Debug, Clone)]
pub enum Caller {
    Session(Session),
    /// An API key, which gets raw JSON (`isExternalClient()`).
    Key(String),
}

/// An authorized call: its user, how they came, and `$_POST`.
#[derive(Debug, Clone)]
pub struct Authorized {
    pub user: User,
    pub caller: Caller,
    pub post: Value,
    pub should_change_password: bool,
}

/// `getLogger()`: ident `api` on `LOG_LOCAL4`.
/// `runInterfaceRegistration()`: the interfaces registered, and configd's cached list of
/// assignable devices refreshed (`!` runs it past its cache).
pub(crate) fn run_interface_registration(state: &AppState) {
    let _ = state.configd.configd_run("interface invoke registration");
    let _ = state.configd.configd_run("!interface list assign-opts");
}

fn api_log(severity: Severity, message: &str) {
    syslog::log(Facility::Local4, severity, "api", message);
}

/// A refusal to an API key client, `{"status": …, "message": …}`.
fn refuse(status: StatusCode, message: &str) -> Response<Full<Bytes>> {
    json_response(
        status,
        &json!({ "status": status.as_u16(), "message": message }),
        true,
    )
}

/// The request body as `$_POST`, as `parseJsonBodyData()` reads it; `Err` for an empty body
/// sent as JSON ("Invalid JSON syntax").
fn parse_body(content_type: &str, body: &[u8]) -> Result<Value, &'static str> {
    let kind = content_type.replace(' ', "").to_ascii_lowercase();
    match kind.as_str() {
        "application/json" | "application/json;charset=utf-8" => {
            let decoded: Option<Value> = serde_json::from_slice(body).ok();
            let empty = |value: &Option<Value>| match value {
                None | Some(Value::Null) => true,
                Some(Value::Array(items)) => items.is_empty(),
                Some(Value::Object(fields)) => fields.is_empty(),
                Some(Value::String(text)) => text.is_empty() || text == "0",
                Some(Value::Bool(flag)) => !flag,
                Some(Value::Number(number)) => number.as_f64() == Some(0.0),
            };
            if body.is_empty() && empty(&decoded) {
                return Err("Invalid JSON syntax");
            }
            Ok(match decoded {
                Some(value @ (Value::Object(_) | Value::Array(_))) => value,
                _ => Value::Array(Vec::new()),
            })
        }
        "application/x-www-form-urlencoded" | "application/x-www-form-urlencoded;charset=utf-8" => {
            Ok(parse_input(&String::from_utf8_lossy(body)))
        }
        _ => {
            if !body.is_empty() {
                api_log(
                    Severity::Warning,
                    &format!("unparsable Content-Type:{content_type} received"),
                );
            }
            Ok(Value::Array(Vec::new()))
        }
    }
}

/// What `beforeExecuteRoute()` needs from the request.
pub(crate) struct Request<'a> {
    pub method: &'a Method,
    pub uri: &'a str,
    pub remote: IpAddr,
    pub authorization: Option<&'a str>,
    pub csrf_header: Option<&'a str>,
    pub content_type: &'a str,
    pub body: &'a [u8],
}

pub(crate) async fn before_execute_route(
    state: &AppState,
    doc: Arc<Document>,
    session: Option<Session>,
    request: Request<'_>,
) -> Result<Authorized, Refusal> {
    match request.authorization.filter(|header| !header.is_empty()) {
        Some(header) => key_client(state, doc, header, &request).await,
        None => session_client(state, &doc, session, &request),
    }
}

async fn key_client(
    state: &AppState,
    doc: Arc<Document>,
    header: &str,
    request: &Request<'_>,
) -> Result<Authorized, Refusal> {
    // explode(' ', $header)[1], base64-decoded, then explode(':', …); the scheme isn't read.
    let decoded = header
        .split(' ')
        .nth(1)
        .map(|token| {
            base64::engine::general_purpose::STANDARD
                .decode(token.trim())
                .unwrap_or_default()
        })
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let Some((key, secret)) = decoded.as_deref().and_then(|text| {
        let parts: Vec<&str> = text.split(':').collect();
        (parts.len() > 1).then(|| (parts[0].to_string(), parts[1].to_string()))
    }) else {
        return Err(Box::new(refuse(
            StatusCode::UNAUTHORIZED,
            "Authentication Failed",
        )));
    };
    let (checked, checked_key, checked_secret) = (Arc::clone(&doc), key.clone(), secret);
    let found = state
        .auth
        .attempt(move || api::authenticate(&checked, &checked_key, &checked_secret))
        .await;
    let Some(user) = found else {
        api_log(
            Severity::Error,
            &format!(
                "uri {} authentication failed for api key {key}",
                request.uri
            ),
        );
        return Err(Box::new(refuse(
            StatusCode::UNAUTHORIZED,
            "Authentication Failed",
        )));
    };
    if !state
        .acl()
        .is_page_accessible(&doc, &user.name, request.remote, request.uri, false)
    {
        api_log(
            Severity::Error,
            &format!(
                "uri {} not accessible for user {} using api key {key}",
                request.uri, user.name
            ),
        );
        return Err(Box::new(refuse(StatusCode::FORBIDDEN, "Forbidden")));
    }
    let post = parse_body(request.content_type, request.body)
        .map_err(|message| Box::new(refuse(StatusCode::BAD_REQUEST, message)))?;
    Ok(Authorized {
        user,
        caller: Caller::Key(key),
        post,
        should_change_password: false,
    })
}

fn session_client(
    state: &AppState,
    doc: &Document,
    mut session: Option<Session>,
    request: &Request<'_>,
) -> Result<Authorized, Refusal> {
    do_auth(state, doc, session.as_mut(), request.uri, request.remote)?;
    let session = session.unwrap_or_else(|| state.sessions.start());
    let writes = matches!(*request.method, Method::POST | Method::PUT | Method::DELETE);
    if writes && !security::check_api_token(&session, request.csrf_header) {
        api_log(Severity::Error, "no matching csrf found for request");
        return Err(Box::new(response(StatusCode::FORBIDDEN, HTML, "")));
    }
    // Here a body that isn't valid JSON just gives an empty $_POST.
    let post = parse_body(request.content_type, request.body).unwrap_or(Value::Array(Vec::new()));
    let name = session.username().unwrap_or_default().to_string();
    let user = crate::auth::User::find(doc, &name).unwrap_or(User {
        name,
        uid: String::new(),
        privileges: Vec::new(),
        disabled: false,
        expires: String::new(),
        landing_page: None,
        should_change_password: false,
    });
    Ok(Authorized {
        should_change_password: session.flag("user_shouldChangePassword"),
        user,
        caller: Caller::Session(session),
        post,
    })
}
