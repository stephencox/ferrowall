//! `parse_str()`, as PHP fills `$_POST` from an urlencoded form.

use std::collections::HashMap;

use serde_json::{Map, Value};

/// `max_input_nesting_level`: a name with more index levels is dropped.
const MAX_NESTING: usize = 64;
/// OPNsense's `max_input_vars` for request bodies (its php.ini sets 5000).
const MAX_INPUT_VARS: usize = 5000;

/// A PHP array key: a canonical decimal integer string becomes an integer key, as
/// `zend_symtable_update()` turns it into one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Int(i64),
    Str(String),
}

impl Key {
    fn of(text: &str) -> Key {
        let digits = text.strip_prefix('-').unwrap_or(text);
        let canonical = !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
            && (digits == "0" || !digits.starts_with('0'))
            && text != "-0";
        match text.parse::<i64>() {
            Ok(int) if canonical => Key::Int(int),
            _ => Key::Str(text.to_string()),
        }
    }

    fn text(&self) -> String {
        match self {
            Key::Int(int) => int.to_string(),
            Key::Str(text) => text.clone(),
        }
    }
}

#[derive(Debug, Clone)]
enum Node {
    Str(String),
    Array(Array),
}

/// A PHP array: entries in insertion order, indexed by key, and the next index `[]` appends at.
#[derive(Debug, Clone, Default)]
struct Array {
    entries: Vec<(Key, Node)>,
    index: HashMap<Key, usize>,
    next: i64,
}

impl Array {
    fn set(&mut self, key: Key, node: Node) {
        if let Key::Int(int) = key {
            self.next = self.next.max(int.saturating_add(1));
        }
        match self.index.get(&key) {
            Some(&at) => self.entries[at].1 = node,
            None => {
                self.index.insert(key.clone(), self.entries.len());
                self.entries.push((key, node));
            }
        }
    }

    fn append(&mut self, node: Node) {
        self.set(Key::Int(self.next), node);
    }

    fn remove(&mut self, key: &Key) {
        if self.index.remove(key).is_some() {
            self.entries.retain(|(existing, _)| existing != key);
            self.index = self
                .entries
                .iter()
                .enumerate()
                .map(|(at, (key, _))| (key.clone(), at))
                .collect();
        }
    }

    /// The array at `key`, made (or made to replace a string) when it isn't one.
    fn array_at(&mut self, key: Option<Key>) -> &mut Array {
        let key = key.unwrap_or(Key::Int(self.next));
        let at = match self.index.get(&key) {
            Some(&at) => {
                if !matches!(self.entries[at].1, Node::Array(_)) {
                    self.entries[at].1 = Node::Array(Array::default());
                }
                at
            }
            None => {
                self.set(key, Node::Array(Array::default()));
                self.entries.len() - 1
            }
        };
        match &mut self.entries[at].1 {
            Node::Array(array) => array,
            Node::Str(_) => unreachable!("replaced by an array above"),
        }
    }

    /// As `json_encode()` writes a PHP array: a list when its keys are 0, 1, 2… in order.
    fn to_value(&self) -> Value {
        let is_list = self
            .entries
            .iter()
            .enumerate()
            .all(|(index, (key, _))| *key == Key::Int(index as i64));
        let value = |node: &Node| match node {
            Node::Str(text) => Value::String(text.clone()),
            Node::Array(array) => array.to_value(),
        };
        if is_list {
            Value::Array(self.entries.iter().map(|(_, node)| value(node)).collect())
        } else {
            Value::Object(
                self.entries
                    .iter()
                    .map(|(key, node)| (key.text(), value(node)))
                    .collect::<Map<String, Value>>(),
            )
        }
    }
}

/// `urldecode()`: `+` is a space and `%XX` a byte; a `%` not followed by two hex digits stays.
pub fn urldecode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' => out.push(b' '),
            b'%' => match (
                bytes.get(at + 1).and_then(|&b| hex(b)),
                bytes.get(at + 2).and_then(|&b| hex(b)),
            ) {
                (Some(high), Some(low)) => {
                    out.push(high * 16 + low);
                    at += 2;
                }
                _ => out.push(b'%'),
            },
            byte => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(byte: u8) -> Option<u8> {
    (byte as char).to_digit(16).map(|digit| digit as u8)
}

/// `parse_str()`: each `name=value` pair registered as `php_register_variable_ex()` does.
pub fn parse_str(body: &str) -> Value {
    parse(body, usize::MAX)
}

/// A request body as PHP fills `$_POST` from it: `parse_str()`'s rules, and at most
/// `max_input_vars` variables (OPNsense's 5000).
pub fn parse_input(body: &str) -> Value {
    parse(body, MAX_INPUT_VARS)
}

/// A `multipart/form-data` body as PHP fills `$_POST` from it: each part without a
/// `filename` (a file goes to `$_FILES`) by its `name`, read with the same rules as a
/// urlencoded body. `content_type` is the request's header, holding the boundary.
pub fn parse_multipart(body: &[u8], content_type: &str) -> Value {
    let boundary = content_type.split(';').find_map(|param| {
        let (key, value) = param.trim().split_once('=')?;
        key.eq_ignore_ascii_case("boundary")
            .then(|| value.trim_matches('"').to_string())
    });
    let Some(boundary) = boundary.filter(|boundary| !boundary.is_empty()) else {
        return Value::Array(Vec::new());
    };
    let body = String::from_utf8_lossy(body);
    let delimiter = format!("--{boundary}");
    let mut fields = Vec::new();
    for part in body.split(delimiter.as_str()).skip(1) {
        if part.starts_with("--") {
            break;
        }
        let part = part.strip_prefix("\r\n").unwrap_or(part);
        let Some((headers, value)) = part.split_once("\r\n\r\n") else {
            continue;
        };
        let disposition = headers
            .split("\r\n")
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.trim()
                    .eq_ignore_ascii_case("content-disposition")
                    .then_some(value)
            })
            .unwrap_or_default();
        let param = |wanted: &str| {
            disposition.split(';').find_map(|param| {
                let (key, value) = param.trim().split_once('=')?;
                key.eq_ignore_ascii_case(wanted)
                    .then(|| value.trim_matches('"').to_string())
            })
        };
        let (Some(name), None) = (param("name"), param("filename")) else {
            continue;
        };
        let value = value.strip_suffix("\r\n").unwrap_or(value);
        fields.push(format!(
            "{}={}",
            crate::php::urlencode(&name),
            crate::php::urlencode(value)
        ));
    }
    parse_input(&fields.join("&"))
}

fn parse(body: &str, max_vars: usize) -> Value {
    let mut result = Array::default();
    for pair in body
        .split('&')
        .filter(|pair| !pair.is_empty())
        .take(max_vars)
    {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        register(&mut result, &urldecode(name), urldecode(value));
    }
    result.to_value()
}

/// A variable's name split as `php_register_variable_ex()` reads it: the top-level name (with
/// ` ` and `.` made `_`), and its `[index]` levels, `None` for `[]`. Text after a level's `]`
/// that isn't another `[` is ignored, and a first `[` with no `]` is part of the name.
fn split_name(name: &str) -> Option<(String, Vec<Option<Key>>)> {
    let name = name.trim_start_matches(' ');
    let (base, mut rest) = match name.find('[') {
        Some(at) => (&name[..at], Some(&name[at..])),
        None => (name, None),
    };
    let base: String = base
        .chars()
        .map(|c| if c == ' ' || c == '.' { '_' } else { c })
        .collect();
    if base.is_empty() {
        return None;
    }
    let mut levels = Vec::new();
    while let Some(level) = rest {
        let inner = &level[1..];
        let (key, after) = if let Some(after) = inner.strip_prefix(']') {
            (None, after)
        } else if let Some(close) = inner.find(']') {
            (Some(Key::of(&inner[..close])), &inner[close + 1..])
        } else {
            if levels.is_empty() {
                // Not an index: the `[` and what follows join the name.
                let joined: String = inner
                    .chars()
                    .map(|c| if matches!(c, ' ' | '.' | '[') { '_' } else { c })
                    .collect();
                return Some((format!("{base}_{joined}"), Vec::new()));
            }
            break;
        };
        levels.push(key);
        rest = after.starts_with('[').then_some(after);
    }
    Some((base, levels))
}

/// `php_register_variable_ex()`. A name nested deeper than `max_input_nesting_level` is
/// dropped, and with it anything the top-level name held, as PHP drops it.
fn register(result: &mut Array, name: &str, value: String) {
    let Some((base, levels)) = split_name(name) else {
        return;
    };
    let top = Key::of(&base);
    if levels.len() > MAX_NESTING {
        result.remove(&top);
        return;
    }
    let Some((last, above)) = levels.split_last() else {
        result.set(top, Node::Str(value));
        return;
    };
    let mut table = result.array_at(Some(top));
    for key in above {
        table = table.array_at(key.clone());
    }
    match last {
        Some(key) => table.set(key.clone(), Node::Str(value)),
        None => table.append(Node::Str(value)),
    }
}

#[cfg(test)]
mod multipart_tests {
    use super::parse_multipart;
    use serde_json::json;

    #[test]
    fn a_multipart_form_fills_post_with_its_fields_but_not_its_files() {
        let body = "--b1\r\nContent-Disposition: form-data; name=\"a[]\"\r\n\r\none\r\n\
                    --b1\r\nContent-Disposition: form-data; name=\"up\"; filename=\"x.xml\"\r\n\
                    Content-Type: text/xml\r\n\r\n<x/>\r\n\
                    --b1\r\nContent-Disposition: form-data; name=\"a[]\"\r\n\r\ntwo\r\nlines\r\n--b1--\r\n";
        assert_eq!(
            parse_multipart(body.as_bytes(), "multipart/form-data; boundary=\"b1\""),
            json!({"a": ["one", "two\r\nlines"]})
        );
        assert_eq!(
            parse_multipart(body.as_bytes(), "multipart/form-data"),
            json!([])
        );
    }
}
