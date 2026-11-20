//! `models/OPNsense/Trust/FieldTypes`: the authorities and certificates as their arrays load
//! them, each completed from its certificate (through the Trust helper's `parse`, as
//! `Store::parseX509()` reads it) and from where the config refers to it.

mod cas_field;
mod certificates_field;

use serde_json::{json, Map, Value};

use super::{Context, Field, FieldType};
use crate::{Document, Element};

/// The field type for one of Trust's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    match class.strip_prefix(r"OPNsense\Trust\FieldTypes\")? {
        "CAsField" => Some(Box::new(cas_field::CAsField)),
        "CertificatesField" => Some(Box::new(certificates_field::CertificatesField)),
        _ => None,
    }
}

fn text(item: &Field, name: &str) -> String {
    item.child(name).map(Field::display).unwrap_or_default()
}

fn set(item: &mut Field, name: &str, value: &str) {
    if let Some(field) = item.child_mut(name) {
        field.set_value(value);
    }
}

/// `(string)base64_decode($node->$name)` when it is set, else empty.
fn decoded(item: &Field, name: &str) -> String {
    let stored = text(item, name);
    if stored.is_empty() {
        return String::new();
    }
    String::from_utf8_lossy(&crate::php::base64_decode(&stored)).into_owned()
}

/// What the helper's `parse` made of each certificate and each signing request, in order;
/// `None` for one PHP couldn't read (or when the helper didn't answer).
pub(crate) struct Parsed {
    pub x509: Vec<Option<Value>>,
    pub csr: Vec<Option<Value>>,
}

pub(crate) fn parse(ctx: &Context, x509: &[String], csr: &[String]) -> Parsed {
    let nothing = || Parsed {
        x509: vec![None; x509.len()],
        csr: vec![None; csr.len()],
    };
    if x509.is_empty() && csr.is_empty() {
        return nothing();
    }
    let input = json!({"x509": x509, "csr": csr});
    let Ok(answer) = crate::trust::call(ctx.backend, ctx.system.trust_dir(), "parse", &input)
    else {
        return nothing();
    };
    let list = |key: &str, count: usize| -> Vec<Option<Value>> {
        let found = answer.get(key).and_then(Value::as_array);
        (0..count)
            .map(|index| {
                found
                    .and_then(|list| list.get(index))
                    .filter(|value| !matches!(value, Value::Bool(false) | Value::Null))
                    .cloned()
            })
            .collect()
    };
    Parsed {
        x509: list("x509", x509.len()),
        csr: list("csr", csr.len()),
    }
}

/// `$node->$key = $value` for each of the payload's keys the item has; a country only when
/// it is one of the list's ("prevent injection of invalid countries which trip migrations").
fn apply(item: &mut Field, payload: &Map<String, Value>, ctx: &Context) {
    let countries: Vec<String> = item
        .child("country")
        .and_then(|country| {
            country
                .get_nodes(ctx)
                .as_object()
                .map(|options| options.keys().cloned().collect())
        })
        .unwrap_or_default();
    for (key, value) in payload {
        if item.child(key).is_none() {
            continue;
        }
        let value = match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(true) => "1".into(),
            Value::Bool(false) | Value::Null => String::new(),
            Value::Array(_) | Value::Object(_) => continue,
        };
        if key == "country" && !countries.contains(&value) {
            continue;
        }
        set(item, key, &value);
    }
}

/// The refid's shape the in-use lookups require: `uniqid()`'s 13 hex digits.
fn is_refid(refid: &str) -> bool {
    refid.len() == 13
        && refid
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Every element (as its ancestors' names, nearest first) whose text is `text`:
/// `xpath("//*[text() = '<text>']")`.
fn holders(doc: &Document, text: &str) -> Vec<Vec<String>> {
    fn walk(
        element: &Element,
        text: &str,
        ancestors: &mut Vec<String>,
        found: &mut Vec<Vec<String>>,
    ) {
        let direct: String = element
            .children
            .iter()
            .filter_map(|node| match node {
                crate::Node::Text(text) | crate::Node::CData(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        if direct == text {
            found.push(ancestors.iter().rev().cloned().collect());
        }
        ancestors.push(element.name.clone());
        for child in element.elements() {
            walk(child, text, ancestors, found);
        }
        ancestors.pop();
    }
    let mut found = Vec::new();
    walk(&doc.root, text, &mut Vec::new(), &mut found);
    found
}
