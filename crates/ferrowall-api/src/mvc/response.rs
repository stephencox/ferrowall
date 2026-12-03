//! `Mvc/Response.php` and `www/api.php`: how an answer is encoded.
//!
//! An array answer is `json_encode()`d. For a client signed in with a session the JSON text is
//! then passed through `htmlspecialchars(…, ENT_NOQUOTES)`; a client that sent an
//! `Authorization` header gets it raw (`Response::send()`, `$safe_output`).

use bytes::Bytes;
use ferrowall_model::json;
use http_body_util::Full;
use hyper::header::{HeaderValue, CONTENT_TYPE};
use hyper::{Response, StatusCode};
use serde_json::Value;

/// `ApiControllerBase::afterExecuteRoute()`'s content type for an array answer.
pub(crate) const JSON: &str = "application/json; charset=UTF-8";
/// `api.php`'s `error_output()` content type, written without the space.
pub(crate) const JSON_ERROR: &str = "application/json;charset=utf-8";
/// What PHP sends when nothing set a content type (`default_charset`).
pub(crate) const HTML: &str = "text/html; charset=UTF-8";

/// `json_encode($value)`, or with `JSON_UNESCAPED_SLASHES`: `/` as `\/`, non-ASCII as
/// `\uXXXX` (surrogate pairs above U+FFFF), and floats as PHP prints them with
/// `serialize_precision = -1`.
pub fn php_json_encode(value: &Value, unescaped_slashes: bool) -> String {
    ferrowall_model::json::encode(value, unescaped_slashes)
}

/// `json_encode($value, JSON_PRETTY_PRINT)`: four spaces a level, `": "` after a key, an
/// empty list or object on one line, otherwise as [`php_json_encode`].
pub fn php_json_pretty(value: &Value) -> String {
    let mut out = String::new();
    pretty(&mut out, value, 0);
    out
}

fn pretty(out: &mut String, value: &Value, depth: usize) {
    let indent = |out: &mut String, depth: usize| out.push_str(&"    ".repeat(depth));
    match value {
        Value::Array(items) if !items.is_empty() => {
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                indent(out, depth + 1);
                pretty(out, item, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
            out.push(']');
        }
        Value::Object(entries) if !entries.is_empty() => {
            out.push_str("{\n");
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                indent(out, depth + 1);
                json::encode_string(out, key, false);
                out.push_str(": ");
                pretty(out, item, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
            out.push('}');
        }
        _ => json::encode_into(out, value, false),
    }
}

/// `htmlspecialchars($text, ENT_NOQUOTES)`: `&`, `<` and `>` only.
pub fn htmlspecialchars_noquotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn response(
    status: StatusCode,
    content_type: &str,
    body: impl Into<Bytes>,
) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(body.into()));
    *response.status_mut() = status;
    response.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_str(content_type).unwrap_or(HeaderValue::from_static(HTML)),
    );
    response
}

/// An array answer: `json_encode()`, escaped unless the client is external (`$safe`).
pub(crate) fn json(status: StatusCode, value: &Value, escaped: bool) -> Response<Full<Bytes>> {
    let text = php_json_encode(value, false);
    let body = if escaped {
        htmlspecialchars_noquotes(&text)
    } else {
        text
    };
    response(status, JSON, body)
}

/// `api.php`'s `error_output()`: `{"errorMessage": …}` with `JSON_UNESCAPED_SLASHES`.
pub(crate) fn api_error(status: StatusCode, message: &str) -> Response<Full<Bytes>> {
    api_error_value(status, &serde_json::json!({ "errorMessage": message }))
}

/// `error_output()` of a whole error body: `json_encode()` with `JSON_UNESCAPED_SLASHES`,
/// then `htmlspecialchars(…, ENT_NOQUOTES)` as `Mvc\Router\Response` escapes an answer.
pub(crate) fn api_error_value(status: StatusCode, body: &Value) -> Response<Full<Bytes>> {
    response(
        status,
        JSON_ERROR,
        htmlspecialchars_noquotes(&php_json_encode(body, true)),
    )
}

/// A `UserException`'s error body: its message, title and level (always `error`).
pub(crate) fn user_exception(message: &str, title: &str) -> Value {
    serde_json::json!({ "errorMessage": message, "errorTitle": title, "errorLevel": "error" })
}

/// `htmlspecialchars($text)` with PHP 8's default `ENT_QUOTES`, for text placed in a page.
pub(crate) fn htmlspecialchars_quotes(text: &str) -> String {
    htmlspecialchars_noquotes(text)
        .replace('"', "&quot;")
        .replace('\'', "&#039;")
}

/// A redirect as PHP's `header('Location: …')` sends one: 302, no body.
pub(crate) fn redirect(location: &str) -> Response<Full<Bytes>> {
    let mut answer = response(StatusCode::FOUND, HTML, "");
    if let Ok(value) = HeaderValue::from_str(location) {
        answer.headers_mut().insert(hyper::header::LOCATION, value);
    }
    answer
}

/// A streamed answer: 200, its headers as `configdStream()` sets them, then the chunks.
pub(crate) fn streamed(streamed: super::stream::Streamed) -> Response<super::stream::AnyBody> {
    let mut response = Response::new(super::stream::AnyBody::Stream(streamed.chunks));
    for (name, value) in streamed.headers {
        if let Ok(value) = HeaderValue::from_str(&value) {
            response.headers_mut().insert(name, value);
        }
    }
    response
}
