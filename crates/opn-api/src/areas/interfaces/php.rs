//! Small pieces of PHP and of the OPNsense MVC base classes that the
//! interfaces controllers lean on: request parameters, `searchRecordsetBase`,
//! `natcasesort`, `configdRun`, and how `api.php` renders a `UserException`.


use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::super::Request;
use crate::{configd, App};

/// A controller's array return value, as `afterExecuteRoute` sends it.
pub fn ok(value: Value) -> Response {
    Json(value).into_response()
}

/// `api.php`: a `UserException` is a 500 with `errorMessage` and `errorTitle`.
pub fn user_exception(message: &str, title: &str) -> Response {
    (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errorMessage": message, "errorTitle": title}))).into_response()
}

/// A controller that returns `null` (e.g. `json_decode` of a failed call): an empty body.
pub fn php_return(value: Option<Value>) -> Response {
    match value {
        Some(value @ (Value::Array(_) | Value::Object(_))) => ok(value),
        Some(Value::String(text)) => text.into_response(),
        Some(other @ (Value::Bool(_) | Value::Number(_))) => ok(other),
        _ => StatusCode::OK.into_response(),
    }
}

/// `$this->request->get(name)` / `getPost(name)`: the JSON body first, then the query string.
pub fn param(request: &Request<'_>, name: &str) -> Option<Value> {
    if let Some(value) = request.body.and_then(|body| body.get(name)) {
        return Some(value.clone());
    }
    request.query(name).map(|raw| Value::String(url_decode(&raw)))
}

/// A scalar parameter as PHP would cast it with `(string)`.
pub fn param_str(request: &Request<'_>, name: &str) -> Option<String> {
    param(request, name).map(|value| scalar(&value))
}

/// `(string)$value` for a JSON scalar.
pub fn scalar(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) | Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// PHP `empty()` on a decoded JSON value.
pub fn php_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Bool(flag)) => !flag,
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
    }
}

pub fn url_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        index += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `intval($request->getPost(name, 'int', default))`.
fn int_param(request: &Request<'_>, name: &str, default: i64) -> i64 {
    match param(request, name) {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(default),
        Some(Value::String(text)) => {
            let digits: String = text.chars().filter(|ch| ch.is_ascii_digit() || *ch == '-' || *ch == '+').collect();
            digits.parse().unwrap_or(default)
        }
        _ => default,
    }
}

/// The `sort` post field: `{"column": "asc"|"desc"}` → first key and direction.
pub fn sort_param(request: &Request<'_>) -> Option<(String, bool)> {
    let sort = param(request, "sort")?;
    let map = sort.as_object()?;
    let (key, direction) = map.iter().next()?;
    Some((key.clone(), scalar(direction) == "desc"))
}

/// `ApiControllerBase::searchRecordsetBase`: sort (natural, case-insensitive),
/// filter by every whitespace-separated search clause, then page.
pub fn search_recordset(
    records: Vec<Map<String, Value>>,
    request: &Request<'_>,
    default_sort: Option<&str>,
    filter: &dyn Fn(&Map<String, Value>) -> bool,
) -> Value {
    let mut records = records;
    let total_records = records.len() as i64;
    let mut per_page = int_param(request, "rowCount", 9999);
    if per_page == -1 {
        per_page = total_records;
    }
    let current = int_param(request, "current", 1);
    let offset = ((current - 1) * per_page).max(0) as usize;
    let phrase = param_str(request, "searchPhrase").unwrap_or_default();
    let clauses: Vec<String> = phrase.split_whitespace().map(str::to_lowercase).collect();

    let (sort_key, descending) = match sort_param(request) {
        Some((key, desc)) => (Some(key), desc),
        None => (default_sort.map(str::to_string), false),
    };
    if let Some(key) = sort_key.filter(|key| !key.is_empty()) {
        records.sort_by(|left, right| {
            let ordering = strnatcasecmp(&sort_text(left.get(&key)), &sort_text(right.get(&key)));
            if descending {
                ordering.reverse()
            } else {
                ordering
            }
        });
    }
    let matched: Vec<Map<String, Value>> = records
        .into_iter()
        .filter(|record| filter(record))
        .filter(|record| {
            clauses.iter().all(|clause| {
                record.values().any(|value| flat_text(value).to_lowercase().contains(clause.as_str()))
            })
        })
        .collect();
    let total = matched.len();
    let rows: Vec<Value> = matched
        .into_iter()
        .skip(offset)
        .take(per_page.max(0) as usize)
        .map(Value::Object)
        .collect();
    json!({"total": total, "rowCount": rows.len(), "current": current, "rows": rows})
}

fn sort_text(value: Option<&Value>) -> String {
    value.map(flat_text).unwrap_or_default()
}

/// `array_walk_recursive` + `implode(' ')` for arrays, `(string)` otherwise.
pub fn flat_text(value: &Value) -> String {
    match value {
        Value::Array(items) => items.iter().map(flat_text).collect::<Vec<_>>().join(" "),
        Value::Object(map) => map.values().map(flat_text).collect::<Vec<_>>().join(" "),
        other => scalar(other),
    }
}

/// `strnatcasecmp`, as PHP's `strnatcmp_ex` with case folding (shared with the model engine).
pub use opn_model::strnatcasecmp;

/// `natcasesort` on the values of an ordered map (stable, keys kept).
pub fn natcasesort(pairs: &mut [(String, String)]) {
    pairs.sort_by(|left, right| strnatcasecmp(&left.1, &right.1));
}

/// `escapeshellarg`.
pub fn escapeshellarg(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// `Backend::configdpRun` event text: each parameter appended as `escapeshellarg`.
pub fn configdp(event: &str, params: &[&str]) -> String {
    let mut out = event.to_string();
    for param in params {
        out.push(' ');
        out.push_str(&escapeshellarg(param));
    }
    out
}

/// `Backend::configdRun`: the reply text, or the error text PHP would have read.
pub async fn configd_run(app: &App, event: &str) -> String {
    match configd::run(&app.inner.configd_socket, event).await {
        Ok(text) => text,
        Err(text) => text,
    }
}

/// `json_decode(configdRun(event), true)`; anything that is not JSON is `null`.
pub async fn configd_json(app: &App, event: &str) -> Option<Value> {
    let body = configd::run(&app.inner.configd_socket, event).await.ok()?;
    decode(&body)
}

pub fn decode(body: &str) -> Option<Value> {
    serde_json::from_str::<Value>(body.trim()).ok().map(php_floats)
}

/// PHP prints integral floats without a fraction.
pub fn php_floats(value: Value) -> Value {
    match value {
        Value::Number(number) if !number.is_i64() && !number.is_u64() => match number.as_f64() {
            Some(float) if float.fract() == 0.0 && float.abs() < 1e15 => json!(float as i64),
            _ => Value::Number(number),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(php_floats).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(key, value)| (key, php_floats(value))).collect()),
        other => other,
    }
}

/// A PHP array as `json_encode` writes it: a list when the keys are 0..n in
/// order, an object (in insertion order) otherwise, and `[]` when empty.
pub fn php_array(pairs: Vec<(String, J)>) -> J {
    let sequential = pairs.iter().enumerate().all(|(index, (key, _))| key == &index.to_string());
    if sequential {
        J::Arr(pairs.into_iter().map(|(_, value)| value).collect())
    } else {
        J::Obj(pairs)
    }
}

/// JSON with PHP's array semantics: object keys keep insertion order
/// (`serde_json::Map` here sorts them, PHP does not).
#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(serde_json::Number),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn str(text: impl Into<String>) -> J {
        J::Str(text.into())
    }

    pub fn obj(pairs: Vec<(&str, J)>) -> J {
        J::Obj(pairs.into_iter().map(|(key, value)| (key.to_string(), value)).collect())
    }

    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(pairs) => pairs.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    /// Insert or replace, keeping the position of an existing key.
    pub fn set(&mut self, key: &str, value: J) {
        if let J::Obj(pairs) = self {
            match pairs.iter_mut().find(|(name, _)| name == key) {
                Some(slot) => slot.1 = value,
                None => pairs.push((key.to_string(), value)),
            }
        }
    }

    pub fn remove(&mut self, key: &str) {
        if let J::Obj(pairs) = self {
            pairs.retain(|(name, _)| name != key);
        }
    }

    pub fn entries(&self) -> &[(String, J)] {
        match self {
            J::Obj(pairs) => pairs,
            _ => &[],
        }
    }

    pub fn items(&self) -> &[J] {
        match self {
            J::Arr(items) => items,
            _ => &[],
        }
    }

    /// `(string)` of a scalar.
    pub fn text(&self) -> String {
        scalar(&self.value())
    }

    pub fn value(&self) -> Value {
        match self {
            J::Null => Value::Null,
            J::Bool(flag) => Value::Bool(*flag),
            J::Num(number) => Value::Number(number.clone()),
            J::Str(text) => Value::String(text.clone()),
            J::Arr(items) => Value::Array(items.iter().map(J::value).collect()),
            J::Obj(pairs) => Value::Object(pairs.iter().map(|(key, value)| (key.clone(), value.value())).collect()),
        }
    }

    pub fn is_empty_php(&self) -> bool {
        php_empty(Some(&self.value()))
    }
}

impl From<Value> for J {
    fn from(value: Value) -> Self {
        match value {
            Value::Null => J::Null,
            Value::Bool(flag) => J::Bool(flag),
            Value::Number(number) => J::Num(number),
            Value::String(text) => J::Str(text),
            Value::Array(items) => J::Arr(items.into_iter().map(J::from).collect()),
            Value::Object(map) => J::Obj(map.into_iter().map(|(key, value)| (key, J::from(value))).collect()),
        }
    }
}

impl From<&str> for J {
    fn from(text: &str) -> Self {
        J::Str(text.to_string())
    }
}

impl From<String> for J {
    fn from(text: String) -> Self {
        J::Str(text)
    }
}

impl From<i64> for J {
    fn from(number: i64) -> Self {
        J::Num(number.into())
    }
}

impl serde::Serialize for J {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::{SerializeMap, SerializeSeq};
        match self {
            J::Null => serializer.serialize_unit(),
            J::Bool(flag) => serializer.serialize_bool(*flag),
            J::Num(number) => number.serialize(serializer),
            J::Str(text) => serializer.serialize_str(text),
            J::Arr(items) => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    seq.serialize_element(item)?;
                }
                seq.end()
            }
            J::Obj(pairs) => {
                let mut map = serializer.serialize_map(Some(pairs.len()))?;
                for (key, value) in pairs {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
        }
    }
}

impl<'de> serde::Deserialize<'de> for J {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visit;
        impl<'de> serde::de::Visitor<'de> for Visit {
            type Value = J;
            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("JSON")
            }
            fn visit_unit<E>(self) -> Result<J, E> {
                Ok(J::Null)
            }
            fn visit_none<E>(self) -> Result<J, E> {
                Ok(J::Null)
            }
            fn visit_bool<E>(self, flag: bool) -> Result<J, E> {
                Ok(J::Bool(flag))
            }
            fn visit_i64<E>(self, number: i64) -> Result<J, E> {
                Ok(J::Num(number.into()))
            }
            fn visit_u64<E>(self, number: u64) -> Result<J, E> {
                Ok(J::Num(number.into()))
            }
            fn visit_f64<E>(self, number: f64) -> Result<J, E> {
                if number.fract() == 0.0 && number.abs() < 1e15 {
                    return Ok(J::Num((number as i64).into()));
                }
                Ok(serde_json::Number::from_f64(number).map(J::Num).unwrap_or(J::Null))
            }
            fn visit_str<E>(self, text: &str) -> Result<J, E> {
                Ok(J::Str(text.to_string()))
            }
            fn visit_string<E>(self, text: String) -> Result<J, E> {
                Ok(J::Str(text))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<J, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element()? {
                    items.push(item);
                }
                Ok(J::Arr(items))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<J, A::Error> {
                let mut pairs: Vec<(String, J)> = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, J>()? {
                    match pairs.iter_mut().find(|(name, _)| name == &key) {
                        Some(slot) => slot.1 = value,
                        None => pairs.push((key, value)),
                    }
                }
                Ok(J::Obj(pairs))
            }
        }
        deserializer.deserialize_any(Visit)
    }
}

/// `json_decode($text, true)` keeping key order; `None` is PHP's `null`.
pub fn decode_ordered(text: &str) -> Option<J> {
    serde_json::from_str::<J>(text.trim()).ok()
}

/// `json_decode(configdRun(event), true)` keeping key order.
pub async fn configd_ordered(app: &App, event: &str) -> Option<J> {
    let body = configd::run(&app.inner.configd_socket, event).await.ok()?;
    decode_ordered(&body)
}

/// Send an ordered value.
pub fn ok_j(value: J) -> Response {
    Json(value).into_response()
}

/// `$config->interfaces->children()`: (key, element) in config order.
pub fn interfaces(document: &Document) -> Vec<(String, Element)> {
    document
        .root
        .child("interfaces")
        .map(|node| node.element_children().map(|child| (child.name.clone(), child.clone())).collect())
        .unwrap_or_default()
}

pub fn text(element: &Element, name: &str) -> String {
    element.child(name).map(|node| node.text()).unwrap_or_default()
}

/// `!empty($descr) ? $descr : strtoupper($key)`.
pub fn describe(key: &str, element: &Element) -> String {
    let descr = text(element, "descr");
    if descr.is_empty() {
        key.to_uppercase()
    } else {
        descr
    }
}

/// Device → description for every assigned interface (later keys win, as PHP's array).
pub fn device_names(document: &Document) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (key, element) in interfaces(document) {
        let device = text(&element, "if");
        let name = describe(&key, &element);
        if let Some(slot) = out.iter_mut().find(|(dev, _)| dev == &device) {
            slot.1 = name;
        } else {
            out.push((device, name));
        }
    }
    out
}

pub fn lookup<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str())
}

/// Is this an IPv4 or IPv6 address (no prefix)?
pub fn is_ip(value: &str) -> bool {
    value.parse::<std::net::IpAddr>().is_ok()
}

/// `Util::isSubnet`: address/bits with bits in range for the family.
pub fn is_subnet(value: &str) -> bool {
    let Some((addr, bits)) = value.split_once('/') else {
        return false;
    };
    let Ok(bits) = bits.parse::<u8>() else {
        return false;
    };
    match addr.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(_)) => bits <= 32,
        Ok(std::net::IpAddr::V6(_)) => bits <= 128,
        Err(_) => false,
    }
}

/// `Util::isLinkLocal`.
pub fn is_link_local(value: &str) -> bool {
    match value.split('%').next().unwrap_or("").parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V6(addr)) => (addr.segments()[0] & 0xffc0) == 0xfe80,
        Ok(std::net::IpAddr::V4(addr)) => addr.octets()[0] == 169 && addr.octets()[1] == 254,
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_array_and_natsort() {
        assert_eq!(php_array(vec![("0".into(), J::str("a")), ("1".into(), J::str("b"))]).value(), json!(["a", "b"]));
        assert_eq!(php_array(vec![("x".into(), J::from(1))]).value(), json!({"x": 1}));
        assert_eq!(php_array(vec![]).value(), json!([]));
        let ordered = decode_ordered(r#"{"z": 1, "a": {"y": 2.0, "b": [1]}}"#).unwrap();
        assert_eq!(serde_json::to_string(&ordered).unwrap(), r#"{"z":1,"a":{"y":2,"b":[1]}}"#);
        let mut pairs = vec![("b".to_string(), "opt10".to_string()), ("a".to_string(), "OPT9".to_string())];
        natcasesort(&mut pairs);
        assert_eq!(pairs[0].0, "a");
        assert_eq!(url_decode("a%20b+c"), "a b c");
        assert!(is_subnet("10.0.0.0/8") && !is_subnet("10.0.0.0/33") && !is_subnet("10.0.0.0"));
        assert!(is_link_local("fe80::1") && !is_link_local("2001:db8::1"));
        assert_eq!(configdp("interface route del", &["a b", "c'd"]), "interface route del 'a b' 'c'\\''d'");
    }
}
