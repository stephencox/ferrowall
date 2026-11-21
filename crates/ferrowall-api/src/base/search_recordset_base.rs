//! `ApiControllerBase::searchRecordsetBase()`: a grid search over a plain list of records,
//! for controllers whose rows don't come from a model. PHP's quirks are kept: the sort is
//! `array_multisort()`, which renumbers integer keys, while the rows are then picked by the
//! keys taken before it; ties in the sort column fall back to comparing whole records.

use std::cmp::Ordering;

use ferrowall_model::strnatcasecmp;

use super::zend_sort::zend_sort;
use serde_json::{json, Map, Value};

/// A record's key in the PHP array: an integer, or a string that isn't one.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    Int(i64),
    Str(String),
}

/// PHP's key cast: a decimal integer string without leading zeros (or `-` and one) is an
/// integer key.
fn key_of(text: &str) -> Key {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let canonical = !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'))
        && text != "-0";
    match text.parse::<i64>() {
        Ok(number) if canonical => Key::Int(number),
        _ => Key::Str(text.to_string()),
    }
}

/// `(string)$value`, for what PHP stringifies: arrays are "Array".
fn php_string(value: &Value) -> String {
    match value {
        Value::Null | Value::Bool(false) => String::new(),
        Value::Bool(true) => "1".into(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        Value::Array(_) | Value::Object(_) => "Array".into(),
    }
}

/// `getPost($name, 'int', $default)` then `intval()`: Phalcon's int filter keeps digits,
/// `+` and `-`, and the leading integer of what is left counts.
pub fn posted_int(post: &Value, name: &str, default: i64) -> i64 {
    let Some(value) = post.get(name) else {
        return default;
    };
    let kept: String = php_string(value)
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '+' | '-'))
        .collect();
    let mut digits = String::new();
    for (at, c) in kept.chars().enumerate() {
        if c.is_ascii_digit() || (at == 0 && matches!(c, '+' | '-')) {
            digits.push(c);
        } else {
            break;
        }
    }
    digits.parse().unwrap_or(0)
}

/// `preg_split('/\s+/', $phrase)`: empty pieces at either end are kept.
fn split_clauses(phrase: &str) -> Vec<String> {
    let mut clauses = vec![String::new()];
    let mut in_space = false;
    for c in phrase.chars() {
        if matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r') {
            if !in_space {
                clauses.push(String::new());
                in_space = true;
            }
        } else {
            in_space = false;
            if let Some(last) = clauses.last_mut() {
                last.push(c);
            }
        }
    }
    clauses
}

/// The clauses from `searchPhrase`, one item each.
fn posted_clauses(post: &Value) -> Vec<Vec<String>> {
    let phrase = post.get("searchPhrase").map(php_string).unwrap_or_default();
    split_clauses(&phrase)
        .into_iter()
        .map(|clause| vec![clause])
        .collect()
}

/// A numeric string as PHP 8 reads one for comparison: optional whitespace around a number.
fn numeric(text: &str) -> Option<f64> {
    let trimmed = text.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c'));
    if trimmed.is_empty() || trimmed.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::Bool(true) => true,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !(text.is_empty() || text == "0"),
        Value::Array(list) => !list.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn float(number: &serde_json::Number) -> f64 {
    number.as_f64().unwrap_or(0.0)
}

fn compare_floats(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

/// The entries of a PHP array as JSON holds it.
fn entries(value: &Value) -> Vec<(Key, &Value)> {
    match value {
        Value::Array(list) => list
            .iter()
            .enumerate()
            .map(|(at, item)| (Key::Int(i64::try_from(at).unwrap_or(i64::MAX)), item))
            .collect(),
        Value::Object(map) => map.iter().map(|(key, item)| (key_of(key), item)).collect(),
        _ => Vec::new(),
    }
}

/// PHP 8's `<=>` (SORT_REGULAR) over decoded JSON.
fn spaceship(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Array(_) | Value::Object(_), Value::Array(_) | Value::Object(_)) => {
            let (left, right) = (entries(a), entries(b));
            if left.len() != right.len() {
                return left.len().cmp(&right.len());
            }
            for (key, value) in &left {
                // A key the other array lacks makes them uncomparable, which reads as 1.
                let Some((_, other)) = right.iter().find(|(other, _)| other == key) else {
                    return Ordering::Greater;
                };
                let order = spaceship(value, other);
                if order != Ordering::Equal {
                    return order;
                }
            }
            Ordering::Equal
        }
        (Value::Array(_) | Value::Object(_), _) => Ordering::Greater,
        (_, Value::Array(_) | Value::Object(_)) => Ordering::Less,
        (Value::Bool(_), _) | (_, Value::Bool(_)) => truthy(a).cmp(&truthy(b)),
        (Value::Null, Value::Null) => Ordering::Equal,
        (Value::Null, Value::String(text)) => String::new().cmp(text),
        (Value::String(text), Value::Null) => text.as_str().cmp(""),
        (Value::Null, _) | (_, Value::Null) => truthy(a).cmp(&truthy(b)),
        (Value::Number(x), Value::Number(y)) => compare_floats(float(x), float(y)),
        (Value::Number(x), Value::String(text)) => match numeric(text) {
            Some(y) => compare_floats(float(x), y),
            None => x.to_string().as_str().cmp(text.as_str()),
        },
        (Value::String(text), Value::Number(y)) => match numeric(text) {
            Some(x) => compare_floats(x, float(y)),
            None => text.as_str().cmp(y.to_string().as_str()),
        },
        (Value::String(x), Value::String(y)) => match (numeric(x), numeric(y)) {
            (Some(x), Some(y)) => compare_floats(x, y),
            _ => x.as_bytes().cmp(y.as_bytes()),
        },
    }
}

/// `array_slice($list, $offset, $length)`.
fn slice<T: Clone>(list: &[T], offset: i64, length: i64) -> Vec<T> {
    let len = i64::try_from(list.len()).unwrap_or(i64::MAX);
    let start = if offset < 0 {
        (len + offset).max(0)
    } else {
        offset.min(len)
    };
    let end = if length < 0 {
        (len + length).max(start)
    } else {
        start.saturating_add(length).min(len)
    };
    let (start, end) = (
        usize::try_from(start).unwrap_or(0),
        usize::try_from(end).unwrap_or(0),
    );
    list[start..end].to_vec()
}

/// Whether the record holds every clause (one of a clause's items), in any of `fields` (all
/// of them when none).
fn matches(record: &Map<String, Value>, clauses: &[Vec<String>], fields: Option<&[&str]>) -> bool {
    clauses.iter().all(|alternatives| {
        let alternatives: Vec<String> = alternatives
            .iter()
            .map(|clause| clause.to_lowercase())
            .collect();
        record.iter().any(|(name, value)| {
            if fields.is_some_and(|fields| !fields.is_empty() && !fields.contains(&name.as_str())) {
                return false;
            }
            let text = match value {
                Value::Array(_) | Value::Object(_) => {
                    let mut leaves = Vec::new();
                    walk(value, &mut leaves);
                    leaves.join(" ")
                }
                other => php_string(other),
            };
            let text = text.to_lowercase();
            alternatives
                .iter()
                .any(|clause| text.contains(clause.as_str()))
        })
    })
}

/// `array_walk_recursive()`: the leaves, stringified.
fn walk(value: &Value, leaves: &mut Vec<String>) {
    match value {
        Value::Array(list) => list.iter().for_each(|item| walk(item, leaves)),
        Value::Object(map) => map.values().for_each(|item| walk(item, leaves)),
        other => leaves.push(php_string(other)),
    }
}

/// `$filter_funct`: given each record to change, whether it is kept.
pub type Filter<'a> = dyn FnMut(&mut Map<String, Value>) -> bool + 'a;

/// The search, as `searchRecordsetBase($records, $fields, $defaultSort, $filter_funct)` with
/// the default sort flags and the clauses from `searchPhrase`.
pub fn search_recordset_base(
    post: &Value,
    records: &Value,
    fields: Option<&[&str]>,
    default_sort: Option<&str>,
    filter: Option<&mut Filter<'_>>,
) -> Value {
    search_recordset_clauses(post, records, fields, default_sort, filter, None)
}

/// `searchRecordsetBase()` with `$search_clauses` given (each must be in a record; a clause
/// of several items is found when any of them is), or without, the clauses from
/// `searchPhrase`.
pub fn search_recordset_clauses(
    post: &Value,
    records: &Value,
    fields: Option<&[&str]>,
    default_sort: Option<&str>,
    mut filter: Option<&mut Filter<'_>>,
    given: Option<Vec<Vec<String>>>,
) -> Value {
    let mut records: Vec<(Key, Value)> = entries(records)
        .into_iter()
        .map(|(key, value)| (key, value.clone()))
        .collect();
    let count = i64::try_from(records.len()).unwrap_or(i64::MAX);
    let mut per_page = posted_int(post, "rowCount", 9999);
    if per_page == -1 {
        per_page = count;
    }
    let current = posted_int(post, "current", 1);
    let offset = (current - 1).saturating_mul(per_page);
    let entry_keys: Vec<Key> = records.iter().map(|(key, _)| key.clone()).collect();
    let clauses = given.unwrap_or_else(|| posted_clauses(post));

    let (mut sort_key, mut descending) = (default_sort.map(String::from), false);
    if let Some(Value::Object(sort)) = post.get("sort") {
        if let Some((key, order)) = sort.iter().next() {
            descending = order != "asc";
            sort_key = Some(key.clone());
        }
    }
    if let Some(sort_key) = sort_key.filter(|key| !key.is_empty() && key != "0") {
        if !records.is_empty() {
            // Every record gets the column, so the sizes agree.
            for (_, record) in &mut records {
                if let Value::Object(map) = record {
                    map.entry(sort_key.clone()).or_insert(Value::Null);
                }
            }
            let column = |record: &Value| record.get(&sort_key).map(php_string).unwrap_or_default();
            // php_multisort_compare(): the column, then the records, then the original
            // order (stable_sort_fallback()).
            let mut indexed: Vec<(usize, (Key, Value))> = std::mem::take(&mut records)
                .into_iter()
                .enumerate()
                .collect();
            zend_sort(&mut indexed, |(at_a, (_, a)), (at_b, (_, b))| {
                let order = strnatcasecmp(&column(a), &column(b));
                let order = if descending { order.reverse() } else { order };
                order
                    .then_with(|| spaceship(a, b))
                    .then_with(|| at_a.cmp(at_b))
            });
            records = indexed.into_iter().map(|(_, record)| record).collect();
            // array_multisort() renumbers integer keys; string keys stay.
            let mut next = 0;
            for (key, _) in &mut records {
                if let Key::Int(_) = key {
                    *key = Key::Int(next);
                    next += 1;
                }
            }
        }
    }

    let mut kept: Vec<Key> = Vec::new();
    for key in entry_keys {
        let position = records.iter().position(|(other, _)| *other == key);
        if let Some(filter) = filter.as_mut() {
            // `$filter_funct($records[$key])` by reference makes a missing entry exist.
            let at = position.unwrap_or_else(|| {
                records.push((key.clone(), Value::Null));
                records.len() - 1
            });
            let record = &mut records[at].1;
            if !record.is_object() {
                *record = Value::Object(Map::new());
            }
            let Value::Object(map) = record else {
                continue;
            };
            if !filter(map) {
                continue;
            }
        }
        let record = records
            .iter()
            .find(|(other, _)| *other == key)
            .and_then(|(_, record)| record.as_object());
        if record.is_some_and(|record| matches(record, &clauses, fields)) {
            kept.push(key);
        }
    }

    let rows: Vec<Value> = slice(&kept, offset, per_page)
        .iter()
        .map(|key| {
            match records
                .iter()
                .find(|(other, _)| other == key)
                .and_then(|(_, record)| record.as_object())
            {
                Some(record) if !record.is_empty() => Value::Object(record.clone()),
                _ => Value::Null,
            }
        })
        .collect();
    json!({
        "total": kept.len(),
        "rowCount": rows.len(),
        "current": current,
        "rows": rows,
    })
}
