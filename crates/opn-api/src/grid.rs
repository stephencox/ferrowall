//! Array search, get, add, set, delete, and toggle shared by feature routes.
//! Each route still names one model path. This is not a second config format.


use opn_model::{ArrayItem, Bound, Catalog, Document, Model, NodeSchema, NodeValue};
#[cfg(test)]
use opn_model::{FieldKind, NodeKind};
use serde_json::{json, Map, Value};

#[derive(Clone, Copy)]
pub struct ArrayApi<'a> {
    pub items: &'a str,
    pub key: &'a str,
}

impl ArrayApi<'_> {
    pub fn search(self, model: &Model, document: &Document) -> Value {
        let bound = model.bind(document);
        let (Ok(items), Ok(schema)) = (model.array(&bound, self.items), model.item_schema(self.items))
        else {
            return json!({"rows": [], "rowCount": 0, "total": 0, "current": 1});
        };
        let rows: Vec<Value> = items.iter().map(|item| presented_row(schema, item)).collect();
        let total = rows.len();
        json!({"rows": rows, "rowCount": total, "total": total, "current": 1})
    }

    pub fn get(self, model: &Model, document: &Document, uuid: Option<&str>) -> Value {
        let bound = model.bind(document);
        let Ok(schema) = model.item_schema(self.items) else {
            return json!({});
        };
        if let Some(uuid) = uuid {
            let Ok(items) = model.array(&bound, self.items) else {
                return json!({});
            };
            let Some(item) = items.iter().find(|item| item.uuid == uuid) else {
                return json!({});
            };
            return json!({self.key: Model::present_item(schema, &item.children)});
        }
        let Ok((_, children)) = model.new_item(self.items) else {
            return json!({});
        };
        json!({self.key: Model::present_item(schema, &children)})
    }

    pub fn add(self, model: &Model, document: &mut Document, body: &Value) -> Value {
        let Some(map) = body.get(self.key).and_then(Value::as_object) else {
            return json!({"result": "failed"});
        };
        let mut bound = model.bind(document);
        let Ok((uuid, mut children)) = model.new_item(self.items) else {
            return json!({"result": "failed"});
        };
        let Ok(schema) = model.item_schema(self.items) else {
            return json!({"result": "failed"});
        };
        if let Err(message) = Model::apply_map(schema, &mut children, map) {
            return json!({"result": "failed", "errorMessage": message});
        }
        let Ok(mut items) = cloned_items(model, &bound, self.items) else {
            return json!({"result": "failed"});
        };
        items.push(ArrayItem { uuid: uuid.clone(), children });
        if model.replace_items(&mut bound, self.items, items).is_err() {
            return json!({"result": "failed"});
        }
        model.fill_auto_numbers(&mut bound);
        self.persist(model, document, &bound, &uuid)
    }

    pub fn set(self, model: &Model, document: &mut Document, uuid: &str, body: &Value) -> Value {
        let Some(map) = body.get(self.key).and_then(Value::as_object) else {
            return json!({"result": "failed"});
        };
        if !is_uuid(uuid) {
            return json!({"result": "failed"});
        }
        let mut bound = model.bind(document);
        let Ok(mut items) = cloned_items(model, &bound, self.items) else {
            return json!({"result": "failed"});
        };
        let Ok(schema) = model.item_schema(self.items) else {
            return json!({"result": "failed"});
        };
        if let Some(index) = items.iter().position(|item| item.uuid == uuid) {
            let mut children = items[index].children.clone();
            if let Err(message) = Model::apply_map(schema, &mut children, map) {
                return json!({"result": "failed", "errorMessage": message});
            }
            items[index].children = children;
        } else {
            let Ok((_, mut children)) = model.new_item(self.items) else {
                return json!({"result": "failed"});
            };
            if let Err(message) = Model::apply_map(schema, &mut children, map) {
                return json!({"result": "failed", "errorMessage": message});
            }
            items.push(ArrayItem { uuid: uuid.to_string(), children });
        }
        if model.replace_items(&mut bound, self.items, items).is_err() {
            return json!({"result": "failed"});
        }
        model.fill_auto_numbers(&mut bound);
        self.persist(model, document, &bound, uuid)
    }

    pub fn del(self, model: &Model, document: &mut Document, uuids: &str) -> Value {
        let mut bound = model.bind(document);
        let Ok(items) = cloned_items(model, &bound, self.items) else {
            return json!({"result": "failed"});
        };
        let wanted: Vec<&str> = uuids.split(',').filter(|id| !id.is_empty()).collect();
        let kept: Vec<ArrayItem> = items
            .iter()
            .filter(|item| !wanted.iter().any(|id| item.uuid == *id))
            .cloned()
            .collect();
        if kept.len() == items.len() {
            return json!({"result": "failed", "errorMessage": "not found"});
        }
        if model.replace_items(&mut bound, self.items, kept).is_err() {
            return json!({"result": "failed"});
        }
        model.write(document, &bound);
        json!({"result": "deleted"})
    }

    pub fn toggle(self, model: &Model, document: &mut Document, uuids: &str, enabled: Option<&str>) -> Value {
        let mut bound = model.bind(document);
        let Ok(mut items) = cloned_items(model, &bound, self.items) else {
            return json!({"result": "failed"});
        };
        let mut changed = false;
        for uuid in uuids.split(',').filter(|id| !id.is_empty()) {
            let Some(item) = items.iter_mut().find(|item| item.uuid == uuid) else {
                continue;
            };
            let Some(slot) = item.children.iter_mut().find(|(name, _)| name == "enabled") else {
                continue;
            };
            let NodeValue::Leaf(text) = &mut slot.1 else {
                continue;
            };
            let next = match enabled {
                Some("0") => "0",
                Some("1") => "1",
                _ => if text == "1" { "0" } else { "1" },
            };
            *text = next.to_string();
            changed = true;
        }
        if !changed {
            return json!({"result": "failed", "errorMessage": "not found"});
        }
        if model.replace_items(&mut bound, self.items, items).is_err() {
            return json!({"result": "failed"});
        }
        model.write(document, &bound);
        json!({"result": "saved"})
    }

    fn persist(self, model: &Model, document: &mut Document, bound: &Bound, uuid: &str) -> Value {
        let validations = validations_for(model, document, bound, self.items, self.key, uuid);
        if !validations.is_empty() {
            return json!({"result": "failed", "validations": validations});
        }
        model.write(document, bound);
        json!({"result": "saved", "uuid": uuid})
    }
}

pub fn render_section(model: &Model, document: &Document) -> String {
    let bound = model.bind(document);
    Model::present_item(&model.items, &bound.nodes).to_string()
}

#[cfg(test)]
pub fn suggest_record(model: &Model, items: &str) -> Result<Map<String, Value>, String> {
    let Ok(schema) = model.item_schema(items) else {
        return Err(format!("no schema {items}"));
    };
    let Ok((_, children)) = model.new_item(items) else {
        return Err(format!("no item {items}"));
    };
    let mut map = leaves_to_map(&children);
    let mut last = String::new();
    for _ in 0..12 {
        let probe = json!({ "row": map });
        let mut document = Document::parse(
            "<opnsense><interfaces><lan><enable>1</enable></lan></interfaces></opnsense>",
        )
        .map_err(|err| err.to_string())?;
        let saved = ArrayApi { items, key: "row" }.add(model, &mut document, &probe);
        if saved.get("result").and_then(Value::as_str) == Some("saved") {
            return Ok(map);
        }
        last = saved.to_string();
        let Some(validations) = saved.get("validations").and_then(Value::as_object) else {
            return Err(saved.to_string());
        };
        let mut progressed = false;
        for (key, message) in validations {
            let field = key.trim_start_matches("row.").trim_start_matches("row");
            if field.is_empty() {
                continue;
            }
            if let Some(guess) = guess_leaf(schema, field, message.as_str().unwrap_or("")) {
                let current = map.get(field).and_then(Value::as_str).unwrap_or("");
                let message = message.as_str().unwrap_or("");
                let next = if message_needs_network(message) {
                    if current.is_empty() || current == "lab" {
                        guess
                    } else if current.contains('/') && !current.contains(':') {
                        "192.0.2.10".to_string()
                    } else if !current.contains(':') {
                        "2001:db8::/64".to_string()
                    } else if current != "any" {
                        "any".to_string()
                    } else {
                        guess
                    }
                } else {
                    guess
                };
                if current != next {
                    map.insert(field.to_string(), Value::String(next));
                    progressed = true;
                }
            }
        }
        if !progressed {
            return Err(saved.to_string());
        }
    }
    Err(last)
}

#[cfg(test)]
fn message_needs_network(message: &str) -> bool {
    message.contains("network") || message.contains("IP")
}

#[cfg(test)]
fn guess_leaf(schema: &[NodeSchema], field: &str, message: &str) -> Option<String> {
    let name = field.split('.').next().unwrap_or(field);
    let spec = find_leaf(schema, name)?;
    Some(match spec.kind {
        FieldKind::Boolean => "1".into(),
        FieldKind::Integer | FieldKind::AutoNumber => spec.minimum.unwrap_or(1).to_string(),
        FieldKind::Option | FieldKind::Protocol | FieldKind::Country => spec
            .options
            .first()
            .map(|(key, _)| key.clone())
            .unwrap_or_else(|| "1".into()),
        FieldKind::Port => "80".into(),
        FieldKind::Network | FieldKind::IpPort | FieldKind::NetworkAlias => "192.0.2.0/24".into(),
        FieldKind::Email => "ada@example.com".into(),
        FieldKind::Hostname => "lab".into(),
        FieldKind::MacAddress => "aa:bb:cc:dd:ee:ff".into(),
        FieldKind::Url => "https://example.com".into(),
        FieldKind::Numeric => "1".into(),
        FieldKind::Description => "lab".into(),
        FieldKind::Interface => "lan".into(),
        FieldKind::Base64 => "YQ==".into(),
        FieldKind::Ported if spec.type_name.contains("Username") => "ada".into(),
        FieldKind::Ported if spec.type_name.contains("Interface") => "lan".into(),
        FieldKind::Ported if message.contains("network") || message.contains("IP") => "192.0.2.10".into(),
        _ if message.contains("network") || message.contains("IP") => "192.0.2.10".into(),
        _ if message.contains("port") => "80".into(),
        _ if message.contains("between") || message.contains("integer") => "1".into(),
        _ => "lab".into(),
    })
}

#[cfg(test)]
fn find_leaf<'a>(schema: &'a [NodeSchema], name: &str) -> Option<&'a opn_model::FieldSpec> {
    for node in schema {
        if node.name == name {
            return match &node.kind {
                NodeKind::Leaf(spec) => Some(spec),
                _ => None,
            };
        }
    }
    None
}

#[cfg(test)]
fn leaves_to_map(nodes: &[(String, NodeValue)]) -> Map<String, Value> {
    let mut map = Map::new();
    for (name, value) in nodes {
        if let NodeValue::Leaf(text) = value {
            if !text.is_empty() {
                map.insert(name.clone(), Value::String(text.clone()));
            }
        }
    }
    map
}

fn cloned_items(model: &Model, bound: &Bound, items: &str) -> Result<Vec<ArrayItem>, ()> {
    model.array(bound, items).cloned().map_err(|_| ())
}

fn validations_for(
    model: &Model,
    document: &Document,
    bound: &Bound,
    items: &str,
    key: &str,
    uuid: &str,
) -> serde_json::Map<String, Value> {
    let catalog = Catalog::from_document(document);
    let mut grouped: indexmap::IndexMap<String, Vec<String>> = indexmap::IndexMap::new();
    let prefix = format!("{items}.{uuid}");
    for issue in model.validate_with(bound, &catalog) {
        if issue.reference != prefix && !issue.reference.starts_with(&(prefix.clone() + ".")) {
            continue;
        }
        let field = issue.reference.strip_prefix(&prefix).unwrap_or("");
        let name = format!("{key}{field}");
        let messages = grouped.entry(name).or_default();
        if !messages.iter().any(|existing| existing == &issue.message) {
            messages.push(issue.message);
        }
    }
    grouped
        .into_iter()
        .map(|(name, messages)| {
            let value = if messages.len() == 1 {
                Value::String(messages.into_iter().next().expect("one"))
            } else {
                Value::Array(messages.into_iter().map(Value::String).collect())
            };
            (name, value)
        })
        .collect()
}

fn presented_row(schema: &[NodeSchema], item: &ArrayItem) -> Value {
    let mut row = Map::new();
    flatten(&Model::present_item(schema, &item.children), "", &mut row);
    row.insert("uuid".into(), Value::String(item.uuid.clone()));
    Value::Object(row)
}

fn flatten(value: &Value, prefix: &str, out: &mut Map<String, Value>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
                if child.is_object() {
                    flatten(child, &path, out);
                } else {
                    out.insert(path, child.clone());
                }
            }
        }
        _ => {
            if !prefix.is_empty() {
                out.insert(prefix.to_string(), value.clone());
            }
        }
    }
}

fn is_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && parts[0].len() == 8
        && parts[1].len() == 4
        && parts[2].len() == 4
        && parts[3].len() == 4
        && parts[4].len() == 12
        && value.chars().all(|ch| ch == '-' || ch.is_ascii_hexdigit())
}
