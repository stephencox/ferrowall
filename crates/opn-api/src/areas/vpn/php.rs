//! PHP behaviours the VPN controllers lean on: ordered `json_encode` output
//! (option lists keep their model order), `natcasesort`, `escapeshellarg`
//! and `searchRecordsetBase`.

use std::cmp::Ordering;

use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value};

/// A JSON value whose objects keep insertion order, like a PHP array.
#[derive(Debug, Clone, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn str(text: impl Into<String>) -> J {
        J::Str(text.into())
    }

    /// `json_encode` of a PHP array: keys `0..n-1` in order become a list.
    pub fn php_array(pairs: Vec<(String, J)>) -> J {
        if pairs.is_empty() {
            return J::Arr(Vec::new());
        }
        let sequential = pairs.iter().enumerate().all(|(index, (key, _))| key == &index.to_string());
        if sequential {
            J::Arr(pairs.into_iter().map(|(_, value)| value).collect())
        } else {
            J::Obj(pairs)
        }
    }

    pub fn encode(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) {
        match self {
            J::Null => out.push_str("null"),
            J::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            J::Int(value) => out.push_str(&value.to_string()),
            J::Str(text) => out.push_str(&Value::String(text.clone()).to_string()),
            J::Arr(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            J::Obj(pairs) => {
                out.push('{');
                for (index, (key, value)) in pairs.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&Value::String(key.clone()).to_string());
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }

    pub fn from_value(value: &Value) -> J {
        match value {
            Value::Null => J::Null,
            Value::Bool(flag) => J::Bool(*flag),
            Value::Number(number) => number.as_i64().map(J::Int).unwrap_or_else(|| J::Str(number.to_string())),
            Value::String(text) => J::Str(text.clone()),
            Value::Array(items) => J::Arr(items.iter().map(J::from_value).collect()),
            Value::Object(map) => J::Obj(map.iter().map(|(key, value)| (key.clone(), J::from_value(value))).collect()),
        }
    }
}

pub fn respond(value: &J) -> Response {
    ([(CONTENT_TYPE, "application/json; charset=UTF-8")], value.encode()).into_response()
}

pub fn reply(value: Value) -> Response {
    axum::Json(value).into_response()
}

pub fn escapeshellarg(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// `Backend::configdpRun`: every parameter is appended through `escapeshellarg`.
pub fn configdp(event: &str, params: &[&str]) -> String {
    let mut out = event.to_string();
    for param in params {
        out.push(' ');
        out.push_str(&escapeshellarg(param));
    }
    out
}

/// PHP `strnatcasecmp`, close enough for option labels: digit runs compare as numbers.
pub fn natcasecmp(left: &str, right: &str) -> Ordering {
    let a: Vec<char> = left.to_lowercase().chars().collect();
    let b: Vec<char> = right.to_lowercase().chars().collect();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let si = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let na: String = a[si..i].iter().collect::<String>().trim_start_matches('0').to_string();
            let nb: String = b[sj..j].iter().collect::<String>().trim_start_matches('0').to_string();
            let order = na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb));
            if order != Ordering::Equal {
                return order;
            }
            continue;
        }
        let order = a[i].cmp(&b[j]);
        if order != Ordering::Equal {
            return order;
        }
        i += 1;
        j += 1;
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// `natcasesort` on `(key, label)` pairs, stable for equal labels.
pub fn natcasesort(items: &mut [(String, String)]) {
    items.sort_by(|left, right| natcasecmp(&left.1, &right.1));
}

/// Request parameter as PHP's `$this->request->get()`: POST body first, then the query string.
pub fn param(body: Option<&Value>, query: Option<&str>, name: &str) -> Option<Value> {
    if let Some(value) = body.and_then(|body| body.get(name)) {
        return Some(value.clone());
    }
    let query = query?;
    let mut list = Vec::new();
    let mut single = None;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = percent_decode(key);
        let value = percent_decode(value);
        if key == format!("{name}[]") {
            list.push(Value::String(value));
        } else if key == name {
            single = Some(Value::String(value));
        }
    }
    if !list.is_empty() {
        return Some(Value::Array(list));
    }
    single
}

pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok().and_then(|hex| u8::from_str_radix(hex, 16).ok());
                match hex {
                    Some(byte) => {
                        out.push(byte);
                        index += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// String form of a request value, as PHP casts it.
pub fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        _ => String::new(),
    }
}

fn int_param(body: Option<&Value>, name: &str, default: i64) -> i64 {
    match body.and_then(|body| body.get(name)) {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(default),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => default,
    }
}

/// The `sort` request parameter: first key and whether it is `asc`.
pub fn sort_param(body: Option<&Value>) -> Option<(String, bool)> {
    let sort = body?.get("sort")?.as_object()?;
    let (key, direction) = sort.iter().next()?;
    Some((key.clone(), direction.as_str() != Some("desc")))
}

/// `ApiControllerBase::searchRecordsetBase` with its defaults.
/// A `filter_funct` for `search_recordset`.
pub type RecordFilter<'a> = &'a dyn Fn(&Map<String, Value>) -> bool;

pub fn search_recordset(mut records: Vec<Map<String, Value>>, body: Option<&Value>, filter: Option<RecordFilter>) -> Value {
    let mut per_page = int_param(body, "rowCount", 9999);
    if per_page == -1 {
        per_page = records.len() as i64;
    }
    let current = int_param(body, "current", 1);
    let offset = ((current - 1) * per_page).max(0) as usize;
    let phrase = text(body.and_then(|body| body.get("searchPhrase")));
    let clauses: Vec<String> = phrase.split_whitespace().map(str::to_lowercase).collect();
    if let Some((key, ascending)) = sort_param(body) {
        for record in records.iter_mut() {
            record.entry(key.clone()).or_insert(Value::Null);
        }
        records.sort_by(|left, right| {
            let order = natcasecmp(&flat_text(&left[&key]), &flat_text(&right[&key]));
            if ascending {
                order
            } else {
                order.reverse()
            }
        });
    }
    let kept: Vec<Map<String, Value>> = records
        .into_iter()
        .filter(|record| filter.is_none_or(|filter| filter(record)))
        .filter(|record| {
            clauses.iter().all(|clause| record.values().any(|value| flat_text(value).to_lowercase().contains(clause.as_str())))
        })
        .collect();
    let total = kept.len();
    let rows: Vec<Value> = kept.into_iter().skip(offset).take(per_page.max(0) as usize).map(Value::Object).collect();
    serde_json::json!({"total": total, "rowCount": rows.len(), "current": current, "rows": rows})
}

fn flat_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) => String::new(),
        Value::Number(number) => number.to_string(),
        Value::Array(items) => items.iter().map(flat_text).collect::<Vec<_>>().join(" "),
        Value::Object(map) => map.values().map(flat_text).collect::<Vec<_>>().join(" "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn php_arrays_encode_like_json_encode() {
        let list = J::php_array(vec![("0".into(), J::str("No")), ("1".into(), J::str("Yes"))]);
        assert_eq!(list.encode(), r#"["No","Yes"]"#);
        let object = J::php_array(vec![("".into(), J::str("None")), ("1".into(), J::str("One"))]);
        assert_eq!(object.encode(), r#"{"":"None","1":"One"}"#);
        let ordered = J::Obj(vec![("tun".into(), J::Int(1)), ("tap".into(), J::Int(0))]);
        assert_eq!(ordered.encode(), r#"{"tun":1,"tap":0}"#);
    }

    #[test]
    fn natcasesort_orders_numbers_naturally() {
        let mut items = vec![("b".into(), "item10".into()), ("a".into(), "Item2".into()), ("c".into(), "alpha".into())];
        natcasesort(&mut items);
        let keys: Vec<&str> = items.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["c", "a", "b"]);
    }

    #[test]
    fn recordset_pages_filters_and_sorts() {
        let records: Vec<Map<String, Value>> = (1..=5)
            .map(|index| json!({"name": format!("row{index}"), "kind": if index % 2 == 0 { "even" } else { "odd" }}).as_object().unwrap().clone())
            .collect();
        let body = json!({"rowCount": 2, "current": 1, "searchPhrase": "odd", "sort": {"name": "desc"}});
        let result = search_recordset(records, Some(&body), None);
        assert_eq!(result["total"], 3);
        assert_eq!(result["rowCount"], 2);
        assert_eq!(result["rows"][0]["name"], "row5");
        assert_eq!(result["rows"][1]["name"], "row3");
    }

    #[test]
    fn query_lists_and_escaping() {
        assert_eq!(param(None, Some("type%5B%5D=client&type[]=server"), "type"), Some(json!(["client", "server"])));
        assert_eq!(configdp("ipsec connect", &["a'b"]), "ipsec connect 'a'\\''b'");
    }
}
