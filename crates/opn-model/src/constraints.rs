//! Cross-field constraints from model XML.
//!
//! PHP runs these before the field's own validators. `isEmpty` follows PHP
//! `empty()` (`""` and `"0"`), while `isSet` is only `value != ""`. A reference
//! such as `interface.check001` runs that sibling constraint once, with the
//! sibling as the node, and attaches the message to the field being validated.
//! A reference to a reference is skipped. Unknown types are skipped.
//!
//! `UniqueConstraint` only applies to a leaf whose parent is an array item
//! (two steps up to the `ArrayField`). The duplicate map is rebuilt per call.

use crate::model::{ArrayItem, Issue, NodeKind, NodeSchema, NodeValue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Constraint {
    Body(Body),
    Reference { field: String, name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    pub name: String,
    pub message: Option<String>,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Depend {
        add_fields: Vec<String>,
    },
    Set {
        add_fields: Vec<String>,
    },
    AllOrNone {
        add_fields: Vec<String>,
    },
    SingleSelect {
        add_fields: Vec<String>,
        is_required: bool,
    },
    SetIf {
        field: String,
        check: String,
    },
    ComparedTo {
        field: String,
        operator: String,
    },
    Unique {
        add_fields: Vec<String>,
        case_insensitive: bool,
    },
}

pub fn parse(element: &crate::xml::Element) -> Vec<Constraint> {
    let children: Vec<_> = element.element_children().collect();
    let flat = children.iter().any(|child| {
        matches!(child.name.as_str(), "type" | "reference") && !child.has_element_child()
    });
    if flat {
        return body_from(element, "constraint").into_iter().collect();
    }
    children
        .into_iter()
        .filter(|child| child.has_element_child())
        .filter_map(|child| body_from(child, &child.name))
        .collect()
}

fn body_from(element: &crate::xml::Element, name: &str) -> Option<Constraint> {
    let mut reference = None;
    let mut type_name = None;
    let mut message = None;
    let mut add_fields = Vec::new();
    let mut field = String::new();
    let mut check = String::new();
    let mut operator = String::new();
    let mut case_insensitive = false;
    let mut is_required = false;
    for child in element.element_children() {
        match child.name.as_str() {
            "reference" if !child.text().is_empty() => reference = Some(child.text()),
            "type" => type_name = Some(child.text()),
            "ValidationMessage" => message = Some(child.text()),
            "addFields" => add_fields = option_values(child),
            "field" => field = child.text(),
            "check" => check = child.text(),
            "operator" => operator = child.text(),
            "caseInsensitive" => case_insensitive = crate::model::truthy(&child.text()),
            "isRequired" => {
                let text = child.text();
                is_required = !text.is_empty() && text != "0";
            }
            _ => {}
        }
    }
    if let Some(reference) = reference {
        let mut parts = reference.split('.');
        let field = parts.next()?.to_string();
        let constraint_name = parts.next()?.to_string();
        if parts.next().is_some() || field.is_empty() || constraint_name.is_empty() {
            return None;
        }
        return Some(Constraint::Reference {
            field,
            name: constraint_name,
        });
    }
    let type_name = type_name?;
    let kind = match type_name.as_str() {
        "DependConstraint" => Kind::Depend { add_fields },
        "SetConstraint" => Kind::Set { add_fields },
        "AllOrNoneConstraint" => Kind::AllOrNone { add_fields },
        "SingleSelectConstraint" => Kind::SingleSelect {
            add_fields,
            is_required,
        },
        "SetIfConstraint" => Kind::SetIf { field, check },
        "ComparedToFieldConstraint" => Kind::ComparedTo { field, operator },
        "UniqueConstraint" => Kind::Unique {
            add_fields,
            case_insensitive,
        },
        _ => return None,
    };
    Some(Constraint::Body(Body {
        name: name.to_string(),
        message,
        kind,
    }))
}

fn option_values(element: &crate::xml::Element) -> Vec<String> {
    let mut values = Vec::new();
    for child in element.element_children() {
        let value = child.text();
        if !values.iter().any(|existing| existing == &value) {
            values.push(value);
        }
    }
    values
}

struct NodeView<'a> {
    name: &'a str,
    value: &'a str,
    required: bool,
    body: &'a Body,
}

/// The field a constraint set is checked against.
pub struct Subject<'a> {
    pub field_name: &'a str,
    pub value: &'a str,
    pub required: bool,
    pub reference: &'a str,
}

pub fn apply<'a>(
    constraints: &'a [Constraint],
    subject: &Subject<'a>,
    schema: &'a [NodeSchema],
    siblings: &'a [(String, NodeValue)],
    array_items: Option<&[ArrayItem]>,
    out: &mut Vec<Issue>,
) {
    let Subject { field_name, value, required, reference } = *subject;
    for constraint in constraints {
        let Some(view) = resolve(constraint, field_name, value, required, schema, siblings) else {
            continue;
        };
        if let Some(message) = evaluate(&view, siblings, array_items) {
            out.push(Issue {
                reference: reference.to_string(),
                message,
            });
        }
    }
}

fn resolve<'a>(
    constraint: &'a Constraint,
    field_name: &'a str,
    value: &'a str,
    required: bool,
    schema: &'a [NodeSchema],
    siblings: &'a [(String, NodeValue)],
) -> Option<NodeView<'a>> {
    match constraint {
        Constraint::Body(body) => Some(NodeView {
            name: field_name,
            value,
            required,
            body,
        }),
        Constraint::Reference { field, name } => {
            let NodeKind::Leaf(spec) = &schema.iter().find(|node| &node.name == field)?.kind else {
                return None;
            };
            let body = spec
                .constraints
                .iter()
                .find_map(|candidate| match candidate {
                    Constraint::Body(body) if &body.name == name => Some(body),
                    _ => None,
                })?;
            let value = leaf_text(siblings, field)?;
            Some(NodeView {
                name: field.as_str(),
                value,
                required: spec.required,
                body,
            })
        }
    }
}

fn evaluate(
    node: &NodeView<'_>,
    siblings: &[(String, NodeValue)],
    array_items: Option<&[ArrayItem]>,
) -> Option<String> {
    let failed = match &node.body.kind {
        Kind::Depend { add_fields } => {
            php_empty(node.value)
                && add_fields.iter().any(|field| {
                    field_text(field, node, siblings).is_some_and(|value| !php_empty(value))
                })
        }
        Kind::Set { add_fields } => {
            !php_set(node.value)
                && add_fields
                    .iter()
                    .any(|field| field_text(field, node, siblings).is_some_and(php_set))
        }
        Kind::AllOrNone { add_fields } => {
            let fields = with_self(node.name, add_fields);
            let mut empty = 0;
            let mut filled = 0;
            for field in &fields {
                match field_text(field, node, siblings) {
                    Some(value) if !php_empty(value) => filled += 1,
                    _ => empty += 1,
                }
            }
            empty != 0 && filled != 0
        }
        Kind::SingleSelect {
            add_fields,
            is_required,
        } => {
            let fields = with_self(node.name, add_fields);
            let filled = fields
                .iter()
                .filter(|field| {
                    field_text(field, node, siblings).is_some_and(|value| !php_empty(value))
                })
                .count();
            filled > 1 || (filled == 0 && *is_required)
        }
        Kind::SetIf { field, check } => {
            php_empty(node.value)
                && field_text(field, node, siblings).is_some_and(|value| value == check)
        }
        Kind::ComparedTo { field, operator } => compared(node, field, operator, siblings),
        Kind::Unique {
            add_fields,
            case_insensitive,
        } => unique_miss(node, add_fields, *case_insensitive, siblings, array_items),
    };
    if failed {
        Some(message(node.body))
    } else {
        None
    }
}

fn compared(
    node: &NodeView<'_>,
    field: &str,
    operator: &str,
    siblings: &[(String, NodeValue)],
) -> bool {
    if node.value.is_empty() || operator.is_empty() || field.is_empty() {
        return false;
    }
    let Some(other) = field_text(field, node, siblings) else {
        return false;
    };
    if other.is_empty() || (!php_is_numeric(node.value) && !php_is_numeric(other)) {
        return false;
    }
    let ours = php_as_float(node.value);
    let theirs = php_as_float(other);
    let ok = match operator {
        "gt" => ours > theirs,
        "gte" => ours >= theirs,
        "lt" => ours < theirs,
        "lte" => ours <= theirs,
        "eq" => ours == theirs,
        "neq" => ours != theirs,
        _ => false,
    };
    !ok
}

fn unique_miss(
    node: &NodeView<'_>,
    add_fields: &[String],
    case_insensitive: bool,
    siblings: &[(String, NodeValue)],
    array_items: Option<&[ArrayItem]>,
) -> bool {
    if !node.required && php_empty(node.value) {
        return false;
    }
    let Some(items) = array_items else {
        return false;
    };
    let fields = sorted_fields(&with_self(node.name, add_fields));
    let current = composite(&fields, case_insensitive, |field| {
        field_text(field, node, siblings).unwrap_or("").to_string()
    });
    let count = items
        .iter()
        .filter(|item| {
            composite(&fields, case_insensitive, |field| {
                leaf_text(&item.children, field).unwrap_or("").to_string()
            }) == current
        })
        .count();
    count > 1
}

fn message(body: &Body) -> String {
    body.message.clone().unwrap_or_else(|| {
        format!(
            "validation failure OPNsense\\Base\\Constraints\\{}",
            class_name(&body.kind)
        )
    })
}

fn class_name(kind: &Kind) -> &'static str {
    match kind {
        Kind::Depend { .. } => "DependConstraint",
        Kind::Set { .. } => "SetConstraint",
        Kind::AllOrNone { .. } => "AllOrNoneConstraint",
        Kind::SingleSelect { .. } => "SingleSelectConstraint",
        Kind::SetIf { .. } => "SetIfConstraint",
        Kind::ComparedTo { .. } => "ComparedToFieldConstraint",
        Kind::Unique { .. } => "UniqueConstraint",
    }
}

fn with_self(name: &str, add_fields: &[String]) -> Vec<String> {
    let mut fields = vec![name.to_string()];
    for field in add_fields {
        if !fields.iter().any(|existing| existing == field) {
            fields.push(field.clone());
        }
    }
    fields
}

fn sorted_fields(fields: &[String]) -> Vec<String> {
    let mut fields = fields.to_vec();
    fields.sort();
    fields
}

fn composite(
    fields: &[String],
    case_insensitive: bool,
    value_of: impl Fn(&str) -> String,
) -> String {
    let mut out = String::new();
    for field in fields {
        out.push('\n');
        out.push('\0');
        out.push_str(&value_of(field));
    }
    if case_insensitive {
        out.to_lowercase()
    } else {
        out
    }
}

fn field_text<'a>(
    name: &str,
    node: &NodeView<'a>,
    siblings: &'a [(String, NodeValue)],
) -> Option<&'a str> {
    if name == node.name {
        Some(node.value)
    } else {
        leaf_text(siblings, name)
    }
}

fn leaf_text<'a>(siblings: &'a [(String, NodeValue)], name: &str) -> Option<&'a str> {
    match siblings.iter().find(|(field, _)| field == name) {
        Some((_, NodeValue::Leaf(text))) => Some(text.as_str()),
        Some(_) => Some(""),
        None => None,
    }
}

fn php_empty(value: &str) -> bool {
    value.is_empty() || value == "0"
}

fn php_set(value: &str) -> bool {
    !value.is_empty()
}

fn php_is_numeric(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty() && matches!(value.parse::<f64>(), Ok(number) if number.is_finite())
}

fn php_as_float(value: &str) -> f64 {
    let trimmed = value.trim_start();
    let bytes = trimmed.as_bytes();
    if bytes.is_empty() {
        return 0.0;
    }
    let mut end = 0;
    if bytes[0] == b'+' || bytes[0] == b'-' {
        end = 1;
    }
    let mut saw_digit = false;
    let mut saw_dot = false;
    while end < bytes.len() {
        match bytes[end] {
            b'0'..=b'9' => {
                saw_digit = true;
                end += 1;
            }
            b'.' if !saw_dot => {
                saw_dot = true;
                end += 1;
            }
            b'e' | b'E' if saw_digit => {
                let mut exp = end + 1;
                if exp < bytes.len() && (bytes[exp] == b'+' || bytes[exp] == b'-') {
                    exp += 1;
                }
                let start = exp;
                while exp < bytes.len() && bytes[exp].is_ascii_digit() {
                    exp += 1;
                }
                if exp > start {
                    end = exp;
                }
                break;
            }
            _ => break,
        }
    }
    if !saw_digit {
        return 0.0;
    }
    trimmed[..end].parse().unwrap_or(0.0)
}
