//! `Mvc/Security.php`: the session's CSRF token and the name of the form field that carries
//! it, each 16 random bytes in unpadded base64url.

use base64::Engine;

use super::session::Session;

const TOKEN: &str = "$PHALCON/CSRF$";
const KEY: &str = "$PHALCON/CSRF/KEY$";

/// `base64Safe(16)`.
pub fn base64_safe() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the system's random source");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// The session's token and field name, made when either is missing (`LegacyCSRF::getToken()`
/// makes both together; `Security::getToken()` and `getTokenKey()` make each when missing).
pub fn tokens(session: &mut Session) -> (String, String) {
    if session.text(TOKEN).is_none_or(str::is_empty) || session.text(KEY).is_none_or(str::is_empty)
    {
        session.set(TOKEN, base64_safe());
        session.set(KEY, base64_safe());
    }
    (
        session.text(KEY).unwrap_or_default().to_string(),
        session.text(TOKEN).unwrap_or_default().to_string(),
    )
}

/// `Security::checkToken(null, $header)`: the session has a field name, and the header is the
/// token exactly.
pub fn check_api_token(session: &Session, header: Option<&str>) -> bool {
    let has_key = session.text(KEY).is_some_and(|key| !key.is_empty());
    let token = session.text(TOKEN).unwrap_or_default();
    has_key && header.is_some_and(|header| !header.is_empty() && header == token)
}

/// `LegacyCSRF::checkToken()`: the form field named by the session's key, else the
/// `X-CSRFToken` header, equal to the token.
pub fn check_form_token(session: &Session, field: Option<&str>, header: Option<&str>) -> bool {
    let token = session.text(TOKEN).unwrap_or_default();
    match field.filter(|field| !field.is_empty() && *field != "0") {
        Some(field) => field == token,
        None => header.is_some_and(|header| !header.is_empty() && header == token),
    }
}

/// The name of the form field that carries the token.
pub fn key(session: &Session) -> Option<&str> {
    session.text(KEY)
}
