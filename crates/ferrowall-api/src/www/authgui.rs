//! `www/authgui.inc`: signing in through the login form, logging out, the session timeout,
//! the DNS-rebind and `HTTP_REFERER` checks, and which legacy page a user may open.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use bytes::Bytes;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::syslog::{self, Facility, Severity};
use ferrowall_model::{sprintf, Document, Element};
use http_body_util::Full;
use hyper::{Response, StatusCode};
use serde_json::Value;

use crate::auth::authentication_factory::Service;
use crate::auth::local;
use crate::base::controller_root::{language, now, session_timeout};
use crate::mvc::request::parse_str;
use crate::mvc::response::{htmlspecialchars_quotes, redirect, response, HTML};
use crate::mvc::security;
use crate::mvc::session::Session;
use crate::shell::host_name;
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
    syslog::log(Facility::Auth, severity, "audit", &auth_line(path, message));
}

/// The message `auth_log()` writes: the script name (`/index.php` for `/`), then the text.
fn auth_line(path: &str, message: &str) -> String {
    let script = if path == "/" { "/index.php" } else { path };
    format!("{script}: {message}")
}

/// A successful login's message, which the lockout handler reads to forgive an address.
fn success_line(path: &str, user: &str, remote: &str) -> String {
    auth_line(
        path,
        &format!("Successful login for user '{user}' from: {remote}"),
    )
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
pub(crate) fn local_uri(input: &str) -> Option<String> {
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
        return Outcome::Answer(login_page(state, doc, session, visit.uri, None));
    }
    if session.username().is_none() {
        let text = PageText::new(state, doc, session);
        if dns_rebind(doc, visit) {
            let message = sprintf(
                text.gettext("A potential %sDNS Rebind attack%s has been detected.%sTry to access the router by IP address instead of by hostname. You can disable this check if needed under System: Settings: Administration."),
                &[
                    "<a href=\"http://en.wikipedia.org/wiki/DNS_rebinding\">",
                    "</a>",
                    "<br />",
                ],
            );
            return Outcome::Answer(error_page(&text, &message));
        }
        if foreign_referer(doc, visit) {
            let message = sprintf(
                text.gettext("The HTTP_REFERER \"%s\" does not match the predefined settings. You can disable this check if needed under System: Settings: Administration."),
                &[&htmlspecialchars_quotes(visit.referer.unwrap_or(""))],
            );
            return Outcome::Answer(error_page(&text, &message));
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
        return Outcome::Answer(login_page(state, doc, session, visit.uri, message));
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
        .authenticate(
            std::sync::Arc::clone(doc),
            Service::WebGui,
            user,
            password,
            Some(crate::auth::authentication_factory::System {
                config_path: state.config_path.clone(),
                configd: state.configd.clone(),
                // No one is signed in yet: PHP's context is `(root)@address` at the URI.
                revision: ferrowall_model::Revision {
                    username: format!("(root)@{}", visit.remote),
                    uri: visit.uri.to_string(),
                    extra: Vec::new(),
                    description: None,
                    api_token: None,
                },
            }),
            Some(visit.remote),
        )
        .await?;
    // A directory sign-in may have saved the config (the user created, their groups synced):
    // the rest is decided on it, as PHP's Config singleton has it.
    let synced = ferrowall_model::Config::open(&state.config_path)
        .map(|config| std::sync::Arc::new(config.document))
        .unwrap_or_else(|_| std::sync::Arc::clone(doc));
    let doc = &synced;
    state.sessions.regenerate(session);
    session.set("Username", found.name.clone());
    session.set("last_access", now());
    session.set("protocol", protocol);
    if local::should_change_password(doc, &found.name, Some(password)) {
        session.set("user_shouldChangePassword", true);
    }
    let _ = state.sessions.save(session);
    if webgui(doc, "quietlogin").is_none() {
        syslog::log(
            Facility::Auth,
            Severity::Notice,
            "audit",
            &success_line(visit.path, user, &visit.remote.to_string()),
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
        None => {
            let text = PageText::new(state, doc, session);
            Some(error_page(
                &text,
                text.gettext("No page assigned to this user! Click here to logout."),
            ))
        }
    }
}

/// The language `set_language()` gives the page (the system's, or the signed-in user's own)
/// and the host the page names.
struct PageText {
    catalog: Arc<Catalog>,
    lang: String,
    host: String,
}

impl PageText {
    fn new(state: &AppState, doc: &Document, session: &Session) -> PageText {
        let language = language(doc, session.username());
        PageText {
            catalog: state.catalog(&language),
            lang: language.replace('_', "-"),
            host: htmlspecialchars_quotes(&host_name(doc)),
        }
    }

    fn gettext<'a>(&'a self, msgid: &'a str) -> &'a str {
        self.catalog.gettext(msgid)
    }
}

/// The login and error pages' look: the UI's colours, light or dark as the browser is, in
/// the page itself.
const STYLE: &str = "
      :root { color-scheme: light dark; --bg: #f5f5f5; --paper: #fff; --text: rgba(0,0,0,.87);
        --muted: rgba(0,0,0,.6); --line: rgba(0,0,0,.23); --primary: #1976d2; --on-primary: #fff;
        --error: #d32f2f; }
      @media (prefers-color-scheme: dark) { :root { --bg: #121212; --paper: #1e1e1e; --text: #fff;
        --muted: rgba(255,255,255,.7); --line: rgba(255,255,255,.23); --primary: #90caf9;
        --on-primary: rgba(0,0,0,.87); --error: #f44336; } }
      * { box-sizing: border-box; }
      body { margin: 0; min-height: 100vh; display: grid; place-items: center; background: var(--bg);
        color: var(--text); font: 16px/1.5 Roboto, \"Helvetica Neue\", Arial, sans-serif; }
      main { width: min(380px, calc(100% - 32px)); padding: 32px; background: var(--paper);
        border-radius: 8px; box-shadow: 0 2px 8px rgba(0,0,0,.2); }
      h1 { margin: 0 0 24px; font-size: 20px; font-weight: 500; }
      label { display: block; margin: 16px 0 4px; color: var(--muted); font-size: 14px; }
      input[type=text], input[type=password] { width: 100%; padding: 10px 12px; color: inherit;
        border: 1px solid var(--line); border-radius: 4px; background: transparent; font: inherit; }
      input:focus { outline: 2px solid var(--primary); outline-offset: -1px; }
      button { margin-top: 24px; width: 100%; padding: 10px; border: 0; border-radius: 4px;
        background: var(--primary); color: var(--on-primary); font: inherit; font-weight: 500;
        letter-spacing: .03em; text-transform: uppercase; cursor: pointer; }
      .login-error { color: var(--error); margin: 0 0 8px; }
      a { color: var(--primary); }
";

/// A page in the login page's frame: `title | host`, the host as its heading.
fn page(text: &PageText, title: &str, body: &str) -> String {
    let (lang, host) = (&text.lang, &text.host);
    format!(
        "<!doctype html>\n<html lang=\"{lang}\">\n  <head>\n    <meta charset=\"UTF-8\" />\n    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n    <meta name=\"robots\" content=\"noindex, nofollow\" />\n    <title>{title} | {host}</title>\n    <style>{STYLE}    </style>\n  </head>\n  <body>\n    <main>\n      <h1>{host}</h1>\n{body}    </main>\n  </body>\n</html>\n"
    )
}

/// `display_login_form()`: the fields and button the stock page names (`usernamefld`,
/// `passwordfld`, `login`) and their texts, the session's CSRF field as `csrf.inc` writes
/// it, and `message` (a msgid) when there is one.
pub(crate) fn login_page(
    state: &AppState,
    doc: &Document,
    session: &mut Session,
    uri: &str,
    message: Option<&str>,
) -> Response<Full<Bytes>> {
    let text = PageText::new(state, doc, session);
    let (key, token) = security::tokens(session);
    let message = message
        .map(|message| {
            format!(
                "      <p class=\"login-error\">{}</p>\n",
                text.gettext(message)
            )
        })
        .unwrap_or_default();
    let body = format!(
        "      <form method=\"post\" action=\"{}\">\n<input type=\"hidden\" name=\"{key}\" value=\"{token}\" autocomplete=\"new-password\" />\n{message}        <label for=\"usernamefld\">{}</label>\n        <input id=\"usernamefld\" type=\"text\" name=\"usernamefld\" autocomplete=\"username\" autofocus />\n        <label for=\"passwordfld\">{}</label>\n        <input id=\"passwordfld\" type=\"password\" name=\"passwordfld\" autocomplete=\"current-password\" />\n        <button type=\"submit\" name=\"login\" value=\"1\">{}</button>\n      </form>\n",
        htmlspecialchars_quotes(uri),
        text.gettext("Username:"),
        text.gettext("Password:"),
        text.gettext("Login"),
    );
    response(
        StatusCode::OK,
        HTML,
        page(&text, text.gettext("Login"), &body),
    )
}

/// `display_error_form()`: a message, already translated, on its own page.
fn error_page(text: &PageText, message: &str) -> Response<Full<Bytes>> {
    let body = format!(
        "      <p>{message}</p>\n      <p><a href=\"/index.php?logout\">{}</a></p>\n",
        text.gettext("Logout")
    );
    response(
        StatusCode::OK,
        HTML,
        page(text, text.gettext("Error"), &body),
    )
}

#[cfg(test)]
mod tests {
    use super::success_line;

    /// 26.7.11's `lockout_handler` (GHSA-962w-pxc8-rhr4) resets an address's failures only for
    /// a message of program `audit` that fully matches this.
    const GUI_SUCCESS: &str =
        r"^/index\.php: Successful login for user '[^\r\n]+' from: (?P<peer>\S*)$";

    #[test]
    fn login_lines_match_the_lockout_handler() {
        let pattern = regex::Regex::new(GUI_SUCCESS).unwrap();
        for remote in ["10.0.2.254", "fd00::1"] {
            let line = success_line("/", "root", remote);
            let found = pattern.captures(&line);
            assert_eq!(
                found.map(|caps| caps["peer"].to_string()).as_deref(),
                Some(remote),
                "{line}"
            );
        }
    }
}
