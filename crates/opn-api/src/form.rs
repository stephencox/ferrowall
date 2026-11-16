//! Form-encoded request bodies. PHP's controllers read `$_POST` whatever the
//! client sends, and jQuery's `$.ajax`/`$.post` send
//! `application/x-www-form-urlencoded` by default (the stock status dialog's
//! dismiss, for one). Such a body becomes the JSON object `parse_str()` would
//! build, so every handler keeps reading JSON.

use axum::body::Body;
use axum::http::{header, HeaderValue, Request};
use serde_json::{Map, Value};

/// `Response::send()` for a browser session: without an `Authorization` header
/// (`isExternalClient()` false) PHP prints JSON through
/// `htmlspecialchars($json, ENT_NOQUOTES)`; API clients get it raw.
pub(crate) async fn escape_for_sessions(request: Request<Body>, next: axum::middleware::Next) -> axum::response::Response {
    let external = request.headers().contains_key(header::AUTHORIZATION);
    let api = request.uri().path().starts_with("/api/");
    let response = next.run(request).await;
    let json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/json"));
    if external || !api || !json {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
        return axum::response::Response::from_parts(parts, Body::empty());
    };
    let text = String::from_utf8_lossy(&bytes).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    parts.headers.remove(header::CONTENT_LENGTH);
    axum::response::Response::from_parts(parts, Body::from(text))
}

/// The reply every router level uses internally when nothing answers an API
/// path; it leaves as PHP's 404 `{"errorMessage":"Endpoint not found"}`.
pub(crate) const UNANSWERED: &[u8] = br#"{"errorMessage":"unknown api"}"#;

pub(crate) async fn endpoint_not_found(request: Request<Body>, next: axum::middleware::Next) -> axum::response::Response {
    let response = next.run(request).await;
    let size = usize::try_from(axum::body::HttpBody::size_hint(response.body()).exact().unwrap_or(0)).unwrap_or(0);
    if size != UNANSWERED.len() {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, UNANSWERED.len()).await else {
        return axum::response::Response::from_parts(parts, Body::empty());
    };
    if bytes.as_ref() != UNANSWERED {
        return axum::response::Response::from_parts(parts, Body::from(bytes));
    }
    parts.status = axum::http::StatusCode::NOT_FOUND;
    parts.headers.remove(header::CONTENT_LENGTH);
    axum::response::Response::from_parts(parts, Body::from(r#"{"errorMessage":"Endpoint not found"}"#))
}

/// Largest form body read (PHP's default `post_max_size` is 8M).
const LIMIT: usize = 16 * 1024 * 1024;

pub(crate) async fn form_to_json(request: Request<Body>) -> Request<Body> {
    let is_form = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim().to_ascii_lowercase().starts_with("application/x-www-form-urlencoded"));
    if !is_form || !request.uri().path().starts_with("/api/") {
        return request;
    }
    let (mut parts, body) = request.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, LIMIT).await else {
        return Request::from_parts(parts, Body::empty());
    };
    let json = parse_str(&String::from_utf8_lossy(&bytes));
    parts.headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    parts.headers.remove(header::CONTENT_LENGTH);
    Request::from_parts(parts, Body::from(json.to_string()))
}

/// PHP's `parse_str()`: `a=1`, `a[b][c]=1` nests, `a[]=1` appends, a later
/// key wins, `.` and space in a top-level name become `_`, and an array keyed
/// 0, 1, ... is a JSON list as `json_encode` would print it.
pub(crate) fn parse_str(text: &str) -> Value {
    let mut root = Map::new();
    for pair in text.split('&').filter(|pair| !pair.is_empty()) {
        let (raw_key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = crate::percent_decode(raw_key);
        let value = crate::percent_decode(raw_value);
        let (base, rest) = match key.find('[') {
            Some(index) if index > 0 => (&key[..index], &key[index..]),
            _ => (key.as_str(), ""),
        };
        if base.is_empty() {
            continue;
        }
        let base: String = base.chars().map(|c| if c == '.' || c == ' ' { '_' } else { c }).collect();
        let mut segments: Vec<String> = Vec::new();
        let mut cursor = rest;
        while let Some(stripped) = cursor.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            segments.push(stripped[..end].to_string());
            cursor = &stripped[end + 1..];
        }
        insert(&mut root, base, &segments, value);
    }
    listify(Value::Object(root))
}

fn next_index(map: &Map<String, Value>) -> String {
    let next = map.keys().filter_map(|key| key.parse::<u64>().ok()).max().map_or(0, |max| max + 1);
    next.to_string()
}

fn insert(map: &mut Map<String, Value>, key: String, segments: &[String], value: String) {
    let key = if key.is_empty() { next_index(map) } else { key };
    match segments.split_first() {
        None => {
            map.insert(key, Value::String(value));
        }
        Some((first, rest)) => {
            let slot = map.entry(key).or_insert_with(|| Value::Object(Map::new()));
            if !slot.is_object() {
                *slot = Value::Object(Map::new());
            }
            if let Value::Object(inner) = slot {
                insert(inner, first.clone(), rest, value);
            }
        }
    }
}

fn listify(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let sequential = !map.is_empty() && map.keys().enumerate().all(|(index, key)| *key == index.to_string());
            let mapped: Map<String, Value> = map.into_iter().map(|(key, value)| (key, listify(value))).collect();
            if sequential {
                Value::Array(mapped.into_iter().map(|(_, value)| value).collect())
            } else {
                Value::Object(mapped)
            }
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn session_clients_get_php_escaped_json_and_api_clients_raw() {
        use tower::ServiceExt;
        let app = axum::Router::new()
            .route("/api/x/y/z", axum::routing::get(|| async { axum::Json(json!({"media": "10Gbase-T <full-duplex>", "a": "x & y"})) }))
            .layer(axum::middleware::from_fn(escape_for_sessions));
        let text = |request: Request<Body>| {
            let app = app.clone();
            async move { String::from_utf8(axum::body::to_bytes(app.oneshot(request).await.unwrap().into_body(), 4096).await.unwrap().to_vec()).unwrap() }
        };
        let session = text(Request::builder().uri("/api/x/y/z").body(Body::empty()).unwrap()).await;
        assert_eq!(session, r#"{"media":"10Gbase-T &lt;full-duplex&gt;","a":"x &amp; y"}"#);
        let client = text(Request::builder().uri("/api/x/y/z").header("authorization", "Bearer t").body(Body::empty()).unwrap()).await;
        assert_eq!(client, r#"{"media":"10Gbase-T <full-duplex>","a":"x & y"}"#);
    }

    #[test]
    fn parse_str_builds_what_php_builds() {
        assert_eq!(parse_str("subject=crashreporter"), json!({"subject": "crashreporter"}));
        assert_eq!(
            parse_str("rule%5Benabled%5D=1&rule[description]=a+b%26c&rule[net][]=10.0.0.0%2F8&rule[net][]=::/0"),
            json!({"rule": {"enabled": "1", "description": "a b&c", "net": ["10.0.0.0/8", "::/0"]}})
        );
        assert_eq!(parse_str("a=1&a=2&b.c=3&flag"), json!({"a": "2", "b_c": "3", "flag": ""}));
        assert_eq!(parse_str("x[2]=a&x[0]=b"), json!({"x": {"2": "a", "0": "b"}}));
        assert_eq!(parse_str("=skip"), json!({}));
    }
}
