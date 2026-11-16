//! JSON that keeps object keys in order, the way a PHP array does.
//!
//! `serde_json::Value` here sorts object keys. The NetFlow controllers return
//! arrays built in config, file, or configd order (the interface map, the
//! protocol list, a configd reply), so those bodies are built with `J` and
//! written as text. Decoding follows `json_decode($text, true)` and encoding
//! `json_encode`: an integral float is written as an integer, a repeated key
//! keeps its first position and takes the last value, and an empty or
//! 0..n-keyed object is written as a list.

use std::fmt;

use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};
use serde_json::Number;

#[derive(Debug, Clone, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(Number),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn obj() -> J {
        J::Obj(Vec::new())
    }

    pub fn str(text: impl Into<String>) -> J {
        J::Str(text.into())
    }

    pub fn int(value: i64) -> J {
        J::Num(Number::from(value))
    }

    /// A PHP float: written as an integer when it has no fraction.
    pub fn float(value: f64) -> J {
        if value.fract() == 0.0 && value.abs() < 1e17 {
            J::int(value as i64)
        } else {
            Number::from_f64(value).map(J::Num).unwrap_or(J::Null)
        }
    }

    /// `$array[$key] = $value`: replaces in place, or appends.
    pub fn set(&mut self, key: &str, value: J) {
        if let J::Obj(entries) = self {
            match entries.iter_mut().find(|(name, _)| name == key) {
                Some(entry) => entry.1 = value,
                None => entries.push((key.to_string(), value)),
            }
        }
    }

    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            J::Arr(items) => key.parse::<usize>().ok().and_then(|index| items.get(index)),
            _ => None,
        }
    }

    /// `isset($array[$key])`: present and not null.
    pub fn isset(&self, key: &str) -> bool {
        !matches!(self.get(key), None | Some(J::Null))
    }

    /// PHP `empty()`.
    pub fn is_empty(&self) -> bool {
        match self {
            J::Null => true,
            J::Bool(flag) => !flag,
            J::Num(number) => number.as_f64() == Some(0.0),
            J::Str(text) => text.is_empty() || text == "0",
            J::Arr(items) => items.is_empty(),
            J::Obj(entries) => entries.is_empty(),
        }
    }

    /// A PHP array (list or associative); scalars are not.
    pub fn is_array(&self) -> bool {
        matches!(self, J::Arr(_) | J::Obj(_))
    }

    /// `(string)$value` for a scalar; arrays and null are empty.
    pub fn php_string(&self) -> String {
        match self {
            J::Str(text) => text.clone(),
            J::Num(number) => number.to_string(),
            J::Bool(true) => "1".into(),
            _ => String::new(),
        }
    }

    /// PHP numeric use of a scalar; non-numeric text is 0.
    pub fn php_number(&self) -> f64 {
        match self {
            J::Num(number) => number.as_f64().unwrap_or(0.0),
            J::Str(text) => text.trim().parse::<f64>().unwrap_or(0.0),
            J::Bool(true) => 1.0,
            _ => 0.0,
        }
    }

    /// Entries of an array, keyed as PHP would iterate them.
    pub fn entries(&self) -> Vec<(String, &J)> {
        match self {
            J::Obj(entries) => entries.iter().map(|(key, value)| (key.clone(), value)).collect(),
            J::Arr(items) => items.iter().enumerate().map(|(index, value)| (index.to_string(), value)).collect(),
            _ => Vec::new(),
        }
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "null".into())
    }

    /// The controller's array return value as a JSON response.
    pub fn into_response(self) -> Response {
        ([(header::CONTENT_TYPE, "application/json")], self.to_text()).into_response()
    }
}

/// `json_decode($text, true)`: `None` where PHP gets null.
pub fn decode(text: &str) -> Option<J> {
    serde_json::from_str::<J>(text.trim()).ok().filter(|value| *value != J::Null)
}

/// Whether `key` is a key PHP stores as an integer.
pub fn is_int_key(key: &str) -> bool {
    let digits = key.strip_prefix('-').unwrap_or(key);
    !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'))
        && key != "-0"
        && key.parse::<i64>().is_ok()
}

impl Serialize for J {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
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
            J::Obj(entries) => {
                let listed = entries.iter().enumerate().all(|(index, (key, _))| *key == index.to_string());
                if listed {
                    let mut seq = serializer.serialize_seq(Some(entries.len()))?;
                    for (_, item) in entries {
                        seq.serialize_element(item)?;
                    }
                    return seq.end();
                }
                let mut map = serializer.serialize_map(Some(entries.len()))?;
                for (key, value) in entries {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
        }
    }
}

struct JVisitor;

impl<'de> Visitor<'de> for JVisitor {
    type Value = J;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("any JSON value")
    }

    fn visit_unit<E>(self) -> Result<J, E> {
        Ok(J::Null)
    }

    fn visit_none<E>(self) -> Result<J, E> {
        Ok(J::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<J, E> {
        Ok(J::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<J, E> {
        Ok(J::int(value))
    }

    fn visit_u64<E>(self, value: u64) -> Result<J, E> {
        Ok(J::Num(Number::from(value)))
    }

    fn visit_f64<E>(self, value: f64) -> Result<J, E> {
        Ok(J::float(value))
    }

    fn visit_str<E>(self, value: &str) -> Result<J, E> {
        Ok(J::str(value))
    }

    fn visit_string<E>(self, value: String) -> Result<J, E> {
        Ok(J::Str(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<J, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element::<J>()? {
            items.push(item);
        }
        Ok(J::Arr(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<J, A::Error> {
        let mut object = J::obj();
        while let Some((key, value)) = map.next_entry::<String, J>()? {
            object.set(&key, value);
        }
        Ok(object)
    }
}

impl<'de> Deserialize<'de> for J {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<J, D::Error> {
        deserializer.deserialize_any(JVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_floats_and_lists_follow_php() {
        let value = decode(r#"{"b":1,"a":2.0,"c":{"0":"x","1":"y"},"d":{},"b":3,"e":0.5}"#).unwrap();
        assert_eq!(value.to_text(), r#"{"b":3,"a":2,"c":["x","y"],"d":[],"e":0.5}"#);
        assert_eq!(decode("null"), None);
        assert_eq!(decode("not json"), None);
        assert!(is_int_key("42") && is_int_key("0") && !is_int_key("042") && !is_int_key("-0") && !is_int_key("a"));
        assert!(J::str("0").is_empty() && J::int(0).is_empty() && !J::str("x").is_empty());
    }
}
