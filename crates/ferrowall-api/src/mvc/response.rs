//! `Mvc/Response.php` and `www/api.php`: how an answer is encoded.
//!
//! An array answer is `json_encode()`d. For a client signed in with a session the JSON text is
//! then passed through `htmlspecialchars(…, ENT_NOQUOTES)`; a client that sent an
//! `Authorization` header gets it raw (`Response::send()`, `$safe_output`).

use std::fmt::Write;

use bytes::Bytes;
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
    let mut out = String::new();
    encode(&mut out, value, unescaped_slashes);
    out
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
                encode_string(out, key, false);
                out.push_str(": ");
                pretty(out, item, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
            out.push('}');
        }
        _ => encode(out, value, false),
    }
}

fn encode(out: &mut String, value: &Value, unescaped_slashes: bool) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => match number.as_f64() {
            Some(float) if number.is_f64() => out.push_str(&php_float(float)),
            _ => out.push_str(&number.to_string()),
        },
        Value::String(text) => encode_string(out, text, unescaped_slashes),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                encode(out, item, unescaped_slashes);
            }
            out.push(']');
        }
        Value::Object(entries) => {
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                encode_string(out, key, unescaped_slashes);
                out.push(':');
                encode(out, item, unescaped_slashes);
            }
            out.push('}');
        }
    }
}

fn encode_string(out: &mut String, text: &str, unescaped_slashes: bool) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' if !unescaped_slashes => out.push_str("\\/"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 || !c.is_ascii() => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A float as `json_encode()` writes it: the shortest digits that read back, in fixed
/// notation unless the exponent is below -4 or above 16, where it is `d.ddde±x` (at least
/// one digit after the point). A whole number has no `.0`.
fn php_float(value: f64) -> String {
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);
    // The decimal point's place after the first digit, as zend_gcvt() counts it.
    let point = exponent + 1;
    if !(-3..=17).contains(&point) {
        let rest = if digits.len() > 1 { &digits[1..] } else { "0" };
        let exp_sign = if exponent < 0 { '-' } else { '+' };
        return format!("{sign}{}.{rest}e{exp_sign}{}", &digits[..1], exponent.abs());
    }
    let length = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    let text = if point <= 0 {
        format!("0.{}{digits}", "0".repeat(point.unsigned_abs() as usize))
    } else if point >= length {
        format!("{digits}{}", "0".repeat((point - length) as usize))
    } else {
        let (whole, fraction) = digits.split_at(point as usize);
        format!("{whole}.{fraction}")
    };
    format!("{sign}{text}")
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

/// `error_output()` of a whole error body (a `UserException` adds `errorTitle`):
/// `json_encode()` alone, not escaped as an answer is (a message the controller escaped
/// itself stays escaped once).
pub(crate) fn api_error_value(status: StatusCode, body: &Value) -> Response<Full<Bytes>> {
    response(status, JSON_ERROR, php_json_encode(body, true))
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
