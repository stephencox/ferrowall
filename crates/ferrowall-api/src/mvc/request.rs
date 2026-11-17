//! Request bodies, as PHP fills `$_POST`: `parse_str()` for urlencoded forms, `json_decode()`
//! for JSON (`ApiControllerBase::parseJsonBodyData()`).

use serde_json::{Map, Value};

/// A PHP array key: a canonical decimal integer string becomes an integer key, as
/// `zend_symtable_update()` turns it into one.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// A PHP array: entries in insertion order, and the next index `[]` appends at.
#[derive(Debug, Clone, Default)]
struct Array {
    entries: Vec<(Key, Node)>,
    next: i64,
}

impl Array {
    fn set(&mut self, key: Key, node: Node) {
        if let Key::Int(int) = key {
            self.next = self.next.max(int.saturating_add(1));
        }
        match self
            .entries
            .iter_mut()
            .find(|(existing, _)| *existing == key)
        {
            Some(entry) => entry.1 = node,
            None => self.entries.push((key, node)),
        }
    }

    fn append(&mut self, node: Node) {
        self.set(Key::Int(self.next), node);
    }

    /// The array at `key`, made (or made to replace a string) when it isn't one.
    fn array_at(&mut self, key: Option<Key>) -> &mut Array {
        let key = key.unwrap_or(Key::Int(self.next));
        let at = match self
            .entries
            .iter()
            .position(|(existing, _)| *existing == key)
        {
            Some(at) => {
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
fn urldecode(text: &str) -> String {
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
    let mut result = Array::default();
    for pair in body.split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        register(&mut result, &urldecode(name), urldecode(value));
    }
    result.to_value()
}

/// `php_register_variable_ex()`: leading spaces dropped, ` ` and `.` in the top-level name
/// made `_`, then `[index]` levels, where `[]` appends. Text after a level's `]` that isn't
/// another `[` is ignored, and a `[` with no `]` is part of the name.
fn register(result: &mut Array, name: &str, value: String) {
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
        return;
    }
    let mut table = result;
    let mut index = Some(Key::of(&base));
    let mut first = true;
    while let Some(level) = rest {
        let inner = &level[1..];
        let next = if let Some(after) = inner.strip_prefix(']') {
            (None, after)
        } else if let Some(close) = inner.find(']') {
            (Some(Key::of(&inner[..close])), &inner[close + 1..])
        } else {
            if first {
                // Not an index: the `[` and what follows join the name.
                let joined: String = inner
                    .chars()
                    .map(|c| if matches!(c, ' ' | '.' | '[') { '_' } else { c })
                    .collect();
                index = Some(Key::of(&format!("{base}_{joined}")));
            }
            break;
        };
        table = table.array_at(index);
        index = next.0;
        first = false;
        rest = next.1.starts_with('[').then_some(next.1);
    }
    match index {
        Some(key) => table.set(key, Node::Str(value)),
        None => table.append(Node::Str(value)),
    }
}

/// `$_POST` for a body: JSON for a JSON content type (anything that doesn't decode is
/// empty), `parse_str()` for a urlencoded form, empty otherwise.
pub(crate) fn post_data(content_type: Option<&str>, body: &[u8]) -> Value {
    let content_type = content_type.unwrap_or("").to_ascii_lowercase();
    if content_type.contains("application/json") {
        serde_json::from_slice(body).unwrap_or_else(|_| Value::Array(Vec::new()))
    } else if content_type.starts_with("application/x-www-form-urlencoded") {
        parse_str(&String::from_utf8_lossy(body))
    } else {
        Value::Array(Vec::new())
    }
}
