//! `www/csrf.inc`: any legacy request but a GET carries the session's CSRF token, in the
//! form field named by the session's key or in `X-CSRFToken`.

use bytes::Bytes;
use http_body_util::Full;
use hyper::{Response, StatusCode};
use serde_json::Value;

use crate::mvc::response::{response, HTML};
use crate::mvc::security;
use crate::mvc::session::Session;

pub(crate) fn check(session: &Session, post: &Value, header: Option<&str>) -> bool {
    let field = security::key(session)
        .and_then(|key| post.get(key))
        .and_then(Value::as_str);
    security::check_form_token(session, field, header)
}

/// The page a failed check gets: 403.
pub(crate) fn refused() -> Response<Full<Bytes>> {
    response(
        StatusCode::FORBIDDEN,
        HTML,
        "<html><head><title>CSRF check failed</title></head>\n<body>\n<p>CSRF check failed. Your form session may have expired, or you may not have cookies enabled.</p>\n</body></html>",
    )
}
