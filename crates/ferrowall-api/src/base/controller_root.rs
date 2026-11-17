//! `ControllerRoot::doAuth()`: a signed-in, unexpired session whose user may open the URI.

use std::net::IpAddr;

use bytes::Bytes;
use ferrowall_model::syslog::{self, Facility, Severity};
use ferrowall_model::Document;
use http_body_util::Full;
use hyper::Response;

use crate::mvc::response::redirect;
use crate::mvc::session::Session;
use crate::AppState;

/// A refusal: the answer to send instead of running the action.
pub type Refusal = Box<Response<Full<Bytes>>>;

/// `system/webgui/session_timeout` in seconds, 14400 when not set.
pub fn session_timeout(doc: &Document) -> i64 {
    let minutes = doc
        .root
        .child("system")
        .and_then(|system| system.child("webgui"))
        .and_then(|webgui| webgui.child("session_timeout"))
        .map(ferrowall_model::Element::text)
        .unwrap_or_default();
    match minutes.trim().parse::<i64>() {
        Ok(minutes) if minutes != 0 => minutes * 60,
        _ => 14400,
    }
}

/// `setLang()`: `en_US`, or `system/language` when set, or else the first of the signed-in
/// user's entries with a `language` set. "Set" is PHP's `!empty()`, so `0` is not.
pub fn language(doc: &Document, username: Option<&str>) -> String {
    let set = |element: Option<&ferrowall_model::Element>| {
        element
            .map(ferrowall_model::Element::text)
            .filter(|text| !text.is_empty() && text != "0")
    };
    let Some(system) = doc.root.child("system") else {
        return "en_US".to_string();
    };
    let own = username.and_then(|username| {
        system
            .children_named("user")
            .filter(|user| set(user.child("name")).as_deref() == Some(username))
            .find_map(|user| set(user.child("language")))
    });
    own.or_else(|| set(system.child("language")))
        .unwrap_or_else(|| "en_US".to_string())
}

pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

/// `getLogger('audit')`: ident `audit` on `LOG_LOCAL4`.
fn audit(severity: Severity, message: &str) {
    syslog::log(Facility::Local4, severity, "audit", message);
}

/// The session half of `doAuth()`: the session, when it is signed in and hasn't been idle
/// longer than the timeout. An expired one is signed out; a live one has `last_access`
/// renewed. The session is saved when changed.
pub(crate) fn signed_in<'s>(
    state: &AppState,
    doc: &Document,
    session: Option<&'s mut Session>,
    uri: &str,
    remote: IpAddr,
) -> Option<&'s mut Session> {
    let Some(session) = session.filter(|session| session.username().is_some()) else {
        audit(
            Severity::Error,
            &format!("no active session, user not found (called \"{uri}\" @ {remote})"),
        );
        return None;
    };
    let user = session.username().unwrap_or_default().to_string();
    let timeout = session_timeout(doc);
    if session
        .number("last_access")
        .is_some_and(|last| last < now() - timeout)
    {
        audit(
            Severity::Notice,
            &format!("session expired ({user} @ {remote})"),
        );
        session.remove("Username");
        session.remove("last_access");
        let _ = state.sessions.save(session);
        return None;
    }
    session.set("last_access", now());
    let _ = state.sessions.save(session);
    Some(session)
}

/// `doAuth()`. Without a signed-in session, or with an expired one, the caller is sent to
/// the login page with `?url=` (raw, as PHP writes it); a user who may not open the URI is
/// sent to `/`.
pub(crate) fn do_auth(
    state: &AppState,
    doc: &Document,
    session: Option<&mut Session>,
    uri: &str,
    remote: IpAddr,
) -> Result<(), Refusal> {
    let Some(session) = signed_in(state, doc, session, uri, remote) else {
        return Err(Box::new(redirect(&format!("/?url={uri}"))));
    };
    let user = session.username().unwrap_or_default().to_string();
    let should_change = session.flag("user_shouldChangePassword");
    if !state
        .acl()
        .is_page_accessible(doc, &user, remote, uri, should_change)
    {
        audit(
            Severity::Error,
            &format!("uri {uri} not accessible for user {user}"),
        );
        return Err(Box::new(redirect("/")));
    }
    Ok(())
}
