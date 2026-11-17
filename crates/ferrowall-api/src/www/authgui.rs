//! `www/authgui.inc`: signing in through the login form, logging out, the session timeout,
//! the DNS-rebind and `HTTP_REFERER` checks, and which legacy page a user may open.

use std::net::{IpAddr, SocketAddr};

use bytes::Bytes;
use ferrowall_model::syslog::{self, Facility, Severity};
use ferrowall_model::{Document, Element};
use http_body_util::Full;
use hyper::{Response, StatusCode};
use serde_json::Value;

use crate::auth::authentication_factory::Service;
use crate::auth::local;
use crate::base::controller_root::{now, session_timeout};
use crate::mvc::request::parse_str;
use crate::mvc::response::{htmlspecialchars_quotes, redirect, response, HTML};
use crate::mvc::security;
use crate::mvc::session::Session;
use crate::AppState;

/// What a legacy request brings to `session_auth()`.
pub(crate) struct Visit<'a> {
    pub uri: &'a str,
    pub path: &'a str,
    pub query: &'a str,
    pub post: &'a Value,
    pub remote: IpAddr,
    pub host: &'a str,
    pub local: Option<SocketAddr>,
    pub referer: Option<&'a str>,
}

/// `auth_log()`: ident `audit` on `LOG_AUTH`, the message after the script name.
fn auth_log(severity: Severity, path: &str, message: &str) {
    let script = if path == "/" { "/index.php" } else { path };
    syslog::log(
        Facility::Auth,
        severity,
        "audit",
        &format!("{script}: {message}"),
    );
}

fn webgui(doc: &Document, name: &str) -> Option<String> {
    doc.root
        .child("system")
        .and_then(|system| system.child("webgui"))
        .and_then(|webgui| webgui.child(name))
        .map(Element::text)
}

fn system(doc: &Document, name: &str) -> String {
    doc.root
        .child("system")
        .and_then(|system| system.child(name))
        .map(Element::text)
        .unwrap_or_default()
}

/// The firewall's own names: `hostname.domain`, `hostname`, and `althostnames`.
fn own_names(doc: &Document, with_localhost: bool) -> Vec<String> {
    let hostname = system(doc, "hostname");
    let mut names = vec![format!("{hostname}.{}", system(doc, "domain")), hostname];
    if with_localhost {
        names.push("localhost".to_string());
    }
    if let Some(alternatives) = webgui(doc, "althostnames").filter(|names| !names.is_empty()) {
        names.extend(alternatives.split(' ').map(str::to_string));
    }
    names
}

/// `check_security_dns_rebind()`: a request by a host name the firewall doesn't call itself
/// is refused, unless it came to a loopback address or by IP address.
fn dns_rebind(doc: &Document, visit: &Visit) -> bool {
    if webgui(doc, "nodnsrebindcheck").is_some() {
        return false;
    }
    let host = if visit.host.contains(']') {
        let parts: Vec<&str> = visit.host.split(']').collect();
        let parts = if parts.len() > 1 {
            &parts[..parts.len() - 1]
        } else {
            &parts[..]
        };
        parts.join(":").replace(['[', ']'], "")
    } else {
        visit.host.split(':').next().unwrap_or("").to_string()
    };
    let loopback = visit.local.is_some_and(|local| local.ip().is_loopback());
    if host.parse::<IpAddr>().is_ok() || loopback {
        return false;
    }
    !own_names(doc, true)
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&host))
}

/// `check_security_http_referer_enforcement()`: a request referred from a host the firewall
/// doesn't know as itself is refused. `isAuthLocalIP()` asks for the live interface
/// addresses; here they are the configured ones, the VIPs and the address the request came to.
fn foreign_referer(doc: &Document, visit: &Visit) -> bool {
    if webgui(doc, "nohttpreferercheck").is_some() {
        return false;
    }
    let Some(referer) = visit.referer else {
        return false;
    };
    let host = referer
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .map(|authority| authority.rsplit('@').next().unwrap_or(authority))
        .map(|authority| {
            if authority.starts_with('[') {
                authority
                    .split(']')
                    .next()
                    .unwrap_or("")
                    .trim_start_matches('[')
                    .to_string()
            } else {
                authority.split(':').next().unwrap_or("").to_string()
            }
        })
        .unwrap_or_default();
    if host.is_empty() {
        return true;
    }
    let known = own_names(doc, false)
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&host))
        || local_addresses(doc, visit)
            .iter()
            .any(|address| address.eq_ignore_ascii_case(&host))
        || host == "127.0.0.1"
        || host == "localhost";
    !known
}

fn local_addresses(doc: &Document, visit: &Visit) -> Vec<String> {
    let mut addresses: Vec<String> = doc
        .root
        .child("interfaces")
        .into_iter()
        .flat_map(Element::elements)
        .flat_map(|node| {
            ["ipaddr", "ipaddrv6"]
                .map(|name| node.child(name).map(Element::text).unwrap_or_default())
        })
        .chain(
            doc.root
                .child("virtualip")
                .into_iter()
                .flat_map(Element::elements)
                .map(|vip| vip.child("subnet").map(Element::text).unwrap_or_default()),
        )
        .filter(|address| !address.is_empty())
        .collect();
    if let Some(local) = visit.local {
        addresses.push(local.ip().to_canonical().to_string());
    }
    addresses
}

/// `SanitizeFilter::filter_local_uri()`: a path on this host, or nothing. Its control
/// characters (`[\x00-\x1F\x7F]`) are stripped before it is decoded, as PHP strips them; one
/// decoded from `%09` and the like refuses it, where PHP lets it through: browsers drop tabs
/// and newlines from a URL, so `/%09/evil.example` would leave this host.
fn local_uri(input: &str) -> Option<String> {
    let ascii_control = |c: char| c.is_ascii_control();
    let input: String = percent_decode(&input.replace(ascii_control, ""));
    if input.contains(ascii_control) {
        return None;
    }
    let one_slash = input.starts_with('/') && !input[1..].starts_with('/');
    if !one_slash || input.contains('\\') || input.contains("..") || input.contains("://") {
        return None;
    }
    let (rest, fragment) = input
        .split_once('#')
        .map_or((input.as_str(), None), |(rest, fragment)| {
            (rest, Some(fragment))
        });
    let (path, query) = rest
        .split_once('?')
        .map_or((rest, None), |(path, query)| (path, Some(query)));
    let mut result = path.to_string();
    if let Some(query) = query.filter(|query| !query.is_empty()) {
        result.push('?');
        result.push_str(query);
    }
    if let Some(fragment) = fragment.filter(|fragment| !fragment.is_empty()) {
        result.push('#');
        result.push_str(fragment);
    }
    Some(result)
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = text
            .get(at + 1..at + 3)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What `session_auth()` decided.
pub(crate) enum Outcome {
    /// Signed in: go on to the page.
    SignedIn,
    /// Answered here: a redirect, the login page, or an error page.
    Answer(Response<Full<Bytes>>),
    /// Logged out: the session is gone and its cookie expired.
    LoggedOut(Response<Full<Bytes>>),
}

fn post_text<'a>(post: &'a Value, name: &str) -> &'a str {
    post.get(name).and_then(Value::as_str).unwrap_or("")
}

/// `session_auth()`.
pub(crate) async fn session_auth(
    state: &AppState,
    doc: &std::sync::Arc<Document>,
    session: &mut Session,
    visit: &Visit<'_>,
) -> Outcome {
    let protocol = webgui(doc, "protocol").unwrap_or_default();
    let login = visit.post.get("login").is_some();
    if !login && session.username().is_some() && session.text("protocol").unwrap_or("") != protocol
    {
        return Outcome::Answer(login_page(session, visit.uri, None));
    }
    if session.username().is_none() {
        if dns_rebind(doc, visit) {
            return Outcome::Answer(error_page("A potential <a href=\"http://en.wikipedia.org/wiki/DNS_rebinding\">DNS Rebind attack</a> has been detected.<br />Try to access the router by IP address instead of by hostname. You can disable this check if needed under System: Settings: Administration."));
        }
        if foreign_referer(doc, visit) {
            return Outcome::Answer(error_page(&format!(
                "The HTTP_REFERER \"{}\" does not match the predefined settings. You can disable this check if needed under System: Settings: Administration.",
                htmlspecialchars_quotes(visit.referer.unwrap_or(""))
            )));
        }
    }
    let (user, password) = (
        post_text(visit.post, "usernamefld"),
        post_text(visit.post, "passwordfld"),
    );
    if login && !user.is_empty() && !password.is_empty() {
        if let Some(answer) = sign_in(state, doc, session, visit, user, password, &protocol).await {
            return Outcome::Answer(answer);
        }
        auth_log(
            Severity::Error,
            visit.path,
            &format!(
                "Web GUI authentication error for '{user}' from {}",
                visit.remote
            ),
        );
    }
    let Some(name) = session.username().map(str::to_string) else {
        let message = (!user.is_empty()).then_some("Wrong username or password.");
        return Outcome::Answer(login_page(session, visit.uri, message));
    };
    let timed_out = session.number("last_access").unwrap_or(0) < now() - session_timeout(doc);
    if timed_out {
        session.set("Logout", true);
    } else {
        session.set("last_access", now());
    }
    let logout = timed_out || parse_str(visit.query).get("logout").is_some();
    if logout {
        let message = if session.flag("Logout") {
            format!("Session timed out for user '{name}' from: {}", visit.remote)
        } else {
            format!("User logged out for user '{name}' from: {}", visit.remote)
        };
        auth_log(Severity::Notice, visit.path, &message);
        state.sessions.destroy(&session.id);
        let mut answer = redirect("/");
        if let Ok(cookie) = crate::mvc::session::expire_cookie(state.tls).parse() {
            answer
                .headers_mut()
                .append(hyper::header::SET_COOKIE, cookie);
        }
        return Outcome::LoggedOut(answer);
    }
    let _ = state.sessions.save(session);
    Outcome::SignedIn
}

/// A login that verified: a new session id, the session filled, and the redirect.
async fn sign_in(
    state: &AppState,
    doc: &std::sync::Arc<Document>,
    session: &mut Session,
    visit: &Visit<'_>,
    user: &str,
    password: &str,
    protocol: &str,
) -> Option<Response<Full<Bytes>>> {
    let found = state
        .auth
        .authenticate(std::sync::Arc::clone(doc), Service::WebGui, user, password)
        .await?;
    state.sessions.regenerate(session);
    session.set("Username", found.name.clone());
    session.set("last_access", now());
    session.set("protocol", protocol);
    if local::should_change_password(doc, &found.name, Some(password)) {
        session.set("user_shouldChangePassword", true);
    }
    let _ = state.sessions.save(session);
    if webgui(doc, "quietlogin").is_none() {
        auth_log(
            Severity::Notice,
            visit.path,
            &format!("Successful login for user '{user}' from: {}", visit.remote),
        );
    }
    let target = parse_str(visit.query)
        .get("url")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(str::to_string);
    let answer = if let Some(url) = target {
        // An unsafe target gets no redirect at all, as PHP sends none.
        match local_uri(&url) {
            Some(uri) => redirect(&uri),
            None => response(StatusCode::OK, HTML, ""),
        }
    } else if session.flag("user_shouldChangePassword") {
        redirect("/ui/user_portal")
    } else if visit.uri == "/" {
        let page = state
            .acl()
            .landing_page(doc, &found.name, visit.remote, false)
            .unwrap_or_default();
        redirect(&format!("/{page}"))
    } else {
        redirect(visit.uri)
    };
    Some(answer)
}

/// The legacy page's own check after signing in (`authgui.inc`, after `session_auth()`):
/// a user other than root who may not open it goes to their landing page.
pub(crate) fn page_access(
    state: &AppState,
    doc: &Document,
    session: &Session,
    visit: &Visit,
) -> Option<Response<Full<Bytes>>> {
    let user = session.username().unwrap_or_default();
    let page = if visit.uri == "/" {
        "/index.php".to_string()
    } else if visit.query.is_empty() {
        visit.path.to_string()
    } else {
        format!("{}?{}", visit.path, visit.query)
    };
    let should_change = session.flag("user_shouldChangePassword");
    if user == "root"
        || state
            .acl()
            .is_page_accessible(doc, user, visit.remote, &page, should_change)
    {
        return None;
    }
    match state
        .acl()
        .landing_page(doc, user, visit.remote, should_change)
    {
        Some(landing) => {
            syslog::log(
                Facility::Auth,
                Severity::Notice,
                "audit",
                &format!(
                    "{}: {user}@{} attempted to access {} but does not have access to that page. Redirecting to {landing}.",
                    visit.path, visit.remote, visit.uri
                ),
            );
            Some(redirect(&format!("/{landing}")))
        }
        None => Some(error_page(
            "No page assigned to this user! Click here to logout.",
        )),
    }
}

/// ferrowall's login page: the fields and button the stock page names (`usernamefld`,
/// `passwordfld`, `login`), and the session's CSRF field as `csrf.inc` writes it.
pub(crate) fn login_page(
    session: &mut Session,
    uri: &str,
    message: Option<&str>,
) -> Response<Full<Bytes>> {
    let (key, token) = security::tokens(session);
    let message = message
        .map(|message| format!("    <p class=\"login-error\">{message}</p>\n"))
        .unwrap_or_default();
    let page = format!(
        "<!doctype html>\n<html lang=\"en-US\">\n  <head>\n    <meta charset=\"UTF-8\" />\n    <title>Login</title>\n  </head>\n  <body>\n    <form method=\"post\" action=\"{}\">\n<input type=\"hidden\" name=\"{key}\" value=\"{token}\" autocomplete=\"new-password\" />\n{message}      <label for=\"usernamefld\">Username</label>\n      <input id=\"usernamefld\" type=\"text\" name=\"usernamefld\" autocomplete=\"username\" />\n      <label for=\"passwordfld\">Password</label>\n      <input id=\"passwordfld\" type=\"password\" name=\"passwordfld\" autocomplete=\"current-password\" />\n      <button type=\"submit\" name=\"login\" value=\"1\">Login</button>\n    </form>\n  </body>\n</html>\n",
        htmlspecialchars_quotes(uri)
    );
    response(StatusCode::OK, HTML, page)
}

/// `display_error_form()`: a message on its own page.
fn error_page(message: &str) -> Response<Full<Bytes>> {
    response(
        StatusCode::OK,
        HTML,
        format!("<!doctype html>\n<html lang=\"en-US\">\n  <head>\n    <meta charset=\"UTF-8\" />\n    <title>Error</title>\n  </head>\n  <body>\n    <p>{message}</p>\n    <p><a href=\"/index.php?logout\">Logout</a></p>\n  </body>\n</html>\n"),
    )
}
