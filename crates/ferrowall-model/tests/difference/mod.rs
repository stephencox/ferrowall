//! Where two JSON values first differ, for the tests that compare a model with PHP's.

use serde_json::Value;

/// Where `actual` first differs from `expected`, as a JSON pointer with both values.
pub fn first_difference(actual: &Value, expected: &Value, path: &str) -> Option<String> {
    match (actual, expected) {
        (Value::Object(a), Value::Object(e)) => {
            let (keys_a, keys_e): (Vec<_>, Vec<_>) = (a.keys().collect(), e.keys().collect());
            if keys_a != keys_e {
                return Some(format!("{path}: keys {keys_a:?} != {keys_e:?}"));
            }
            a.iter()
                .find_map(|(key, value)| first_difference(value, &e[key], &format!("{path}/{key}")))
        }
        (Value::Array(a), Value::Array(e)) if a.len() == e.len() => a
            .iter()
            .zip(e)
            .enumerate()
            .find_map(|(index, (a, e))| first_difference(a, e, &format!("{path}/{index}"))),
        _ if actual == expected => None,
        _ => Some(format!("{path}: {actual} != {expected}")),
    }
}
