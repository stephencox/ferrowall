//! Firewall alias settings on `aliases.alias`.
//!
//! The JSON key is `alias`, matching `AliasController` (`internalModelName`).
//! These functions only rewrite the mounted `//OPNsense/Firewall/Alias` section.


use opn_model::{ArrayItem, Bound, Catalog, Document, Model, NodeValue};
#[cfg(test)]
use opn_model::NodeSchema;
#[cfg(test)]
use serde_json::Map;
use serde_json::{json, Value};

const ITEMS: &str = "aliases.alias";

#[cfg(test)]
pub fn search(model: &Model, document: &Document) -> Value {
    let bound = model.bind(document);
    let (Ok(items), Ok(schema)) = (model.array(&bound, ITEMS), model.item_schema(ITEMS)) else {
        return json!({"rows": [], "rowCount": 0, "total": 0, "current": 1});
    };
    let mut rows: Vec<Value> = items.iter().map(|item| presented_row(schema, item)).collect();
    rows.sort_by(|left, right| {
        cell(left, "name")
            .to_lowercase()
            .cmp(&cell(right, "name").to_lowercase())
            .then_with(|| cell(left, "uuid").cmp(cell(right, "uuid")))
    });
    let total = rows.len();
    json!({
        "rows": rows,
        "rowCount": total,
        "total": total,
        "current": 1,
    })
}

pub fn add(model: &Model, document: &mut Document, body: &Value) -> Value {
    let Some(map) = body.get("alias").and_then(Value::as_object) else {
        return json!({"result": "failed"});
    };
    let mut bound = model.bind(document);
    let Ok((uuid, mut children)) = model.new_item(ITEMS) else {
        return json!({"result": "failed"});
    };
    let Ok(schema) = model.item_schema(ITEMS) else {
        return json!({"result": "failed"});
    };
    if let Err(message) = Model::apply_map(schema, &mut children, map) {
        return json!({"result": "failed", "errorMessage": message});
    }
    let mut items = match items_of(model, &bound) {
        Ok(items) => items,
        Err(message) => return json!({"result": "failed", "errorMessage": message}),
    };
    items.push(ArrayItem {
        uuid: uuid.clone(),
        children,
    });
    if let Err(message) = replace(model, &mut bound, items) {
        return json!({"result": "failed", "errorMessage": message});
    }
    model.fill_auto_numbers(&mut bound);
    persist(model, document, &bound, &uuid)
}

pub fn set(model: &Model, document: &mut Document, uuid: &str, body: &Value) -> Value {
    let mut bound = model.bind(document);
    let mut items = match items_of(model, &bound) {
        Ok(items) => items,
        Err(message) => return json!({"result": "failed", "errorMessage": message}),
    };
    let Some(index) = items.iter().position(|item| item.uuid == uuid) else {
        return json!({"result": "failed", "errorMessage": "alias not found"});
    };
    let Some(map) = body.get("alias").and_then(Value::as_object) else {
        return json!({"result": "failed"});
    };
    let Ok(schema) = model.item_schema(ITEMS) else {
        return json!({"result": "failed"});
    };
    let old_name = leaf(&items[index].children, "name");
    let mut children = items[index].children.clone();
    if let Err(message) = Model::apply_map(schema, &mut children, map) {
        return json!({"result": "failed", "errorMessage": message});
    }
    let new_name = leaf(&children, "name");
    items[index].children = children;
    if !old_name.is_empty() && !new_name.is_empty() && old_name != new_name {
        refactor_name(&mut items, &old_name, &new_name);
    }
    if let Err(message) = replace(model, &mut bound, items) {
        return json!({"result": "failed", "errorMessage": message});
    }
    model.fill_auto_numbers(&mut bound);
    persist(model, document, &bound, uuid)
}

#[cfg(test)]
pub fn del(model: &Model, document: &mut Document, uuid: &str) -> Value {
    let mut bound = model.bind(document);
    let items = match items_of(model, &bound) {
        Ok(items) => items,
        Err(message) => return json!({"result": "failed", "errorMessage": message}),
    };
    let kept: Vec<ArrayItem> = items
        .iter()
        .filter(|item| item.uuid != uuid)
        .cloned()
        .collect();
    if kept.len() == items.len() {
        return json!({"result": "failed", "errorMessage": "alias not found"});
    }
    let name = items
        .iter()
        .find(|item| item.uuid == uuid)
        .map(|item| leaf(&item.children, "name"))
        .unwrap_or_default();
    let uses = used_by(&items, uuid, &name);
    if !uses.is_empty() {
        return json!({
            "result": "failed",
            "errorMessage": format!("Cannot delete alias {name}. Currently in use by {}", uses.join(", "))
        });
    }
    if let Err(message) = replace(model, &mut bound, kept) {
        return json!({"result": "failed", "errorMessage": message});
    }
    model.write(document, &bound);
    json!({"result": "deleted"})
}

pub fn import(model: &Model, document: &mut Document, body: &Value) -> Value {
    let Some(rows) = body
        .pointer("/data/aliases/alias")
        .and_then(Value::as_object)
    else {
        return json!({"existing": 0, "new": 0, "status": "failed"});
    };
    let before = document.clone();
    let mut existing = 0;
    let mut new_count = 0;
    let mut validations = serde_json::Map::new();
    for (posted_id, content) in rows {
        let Some(map) = content.as_object() else {
            continue;
        };
        if map.get("type").and_then(Value::as_str) == Some("internal") {
            continue;
        }
        let name = map.get("name").and_then(Value::as_str).unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let bound = model.bind(document);
        let known = model
            .array(&bound, ITEMS)
            .ok()
            .and_then(|items| {
                items.iter().find(|item| leaf(&item.children, "name") == name).map(|item| item.uuid.clone())
            });
        let result = if let Some(uuid) = known {
            existing += 1;
            set(model, document, &uuid, &json!({"alias": map}))
        } else {
            new_count += 1;
            add(model, document, &json!({"alias": map}))
        };
        if result.get("result").and_then(Value::as_str) != Some("saved") {
            if let Some(found) = result.get("validations") {
                validations.insert(posted_id.clone(), found.clone());
            }
        }
    }
    if !validations.is_empty() {
        *document = before;
        return json!({"existing": existing, "new": new_count, "status": "failed", "validations": validations});
    }
    json!({"existing": existing, "new": new_count, "status": "ok"})
}

pub fn geoip(model: &Model, document: &Document) -> Value {
    let bound = model.bind(document);
    let usages = model
        .array(&bound, ITEMS)
        .map(|items| {
            items
                .iter()
                .filter(|item| leaf(&item.children, "type") == "geoip")
                .count()
        })
        .unwrap_or(0);
    json!({"alias": {"geoip": {"usages": usages}}})
}

/// `updateAction`: only `geoip` and `bogons` ask configd to refresh that table.
/// This does not download a database.
pub fn update_action(action: &str) -> Value {
    if action == "geoip" || action == "bogons" {
        return json!({
            "status": "ok",
            "message": "Update completed",
            "events": [format!("filter update {action}")]
        });
    }
    json!({"status": "failed", "message": "Error updating action"})
}

/// `AliasUtilController::addAction`. A bad address is refused and the document
/// stays as it was. A known host or network alias gains the address, then the
/// caller sends `filter add table`.
pub fn table_add(model: &Model, document: &mut Document, name: &str, address: &str) -> Value {
    if name.is_empty() || address.is_empty() {
        return json!({"status": "failed"});
    }
    if address
        .chars()
        .any(|ch| !matches!(ch, '0'..='9' | 'a'..='f' | ':' | '.' | '/' | '_'))
    {
        return json!({"status": "not_an_address"});
    }
    let mut bound = model.bind(document);
    let Ok(mut items) = items_of(model, &bound) else {
        return json!({"status": "failed"});
    };
    let Some(index) = items.iter().position(|item| leaf(&item.children, "name") == name) else {
        return json!({
            "status": "failed",
            "status_msg": format!("nonexistent alias {name}")
        });
    };
    let kind = leaf(&items[index].children, "type");
    let mut stored = address.to_string();
    let mut events = Vec::new();
    if kind == "host" || kind == "network" {
        if kind == "network" && !stored.contains('/') {
            stored.push_str(if stored.contains(':') { "/128" } else { "/32" });
        }
        let mut tokens: Vec<String> = content_tokens(&leaf(&items[index].children, "content"))
            .into_iter()
            .map(str::to_string)
            .collect();
        if !tokens.iter().any(|token| token == &stored) {
            tokens.push(stored.clone());
            let uuid = items[index].uuid.clone();
            if let Some((_, NodeValue::Leaf(text))) = items[index]
                .children
                .iter_mut()
                .find(|(field, _)| field == "content")
            {
                *text = tokens.join("\n");
            }
            if let Err(message) = replace(model, &mut bound, items) {
                return json!({"status": "failed", "status_msg": message});
            }
            let validations = validations_for(model, document, &bound, &uuid);
            if validations.keys().any(|key| key.contains("content")) {
                return json!({"status": "failed", "validations": validations});
            }
            model.write(document, &bound);
            events.push("template reload OPNsense/Filter".to_string());
        }
    }
    events.push(format!("filter add table {name} {stored}"));
    json!({"status": "done", "events": events})
}

/// `AliasUtilController::flushAction`. The config content stays. The caller
/// sends `filter delete table <name> ALL`.
pub fn table_flush(name: &str) -> Value {
    if name.is_empty() || !name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return json!({"status": "failed"});
    }
    json!({"status": "done", "events": [format!("filter delete table {name} ALL")]})
}

/// `AliasUtilController::deleteAction`. A host or network alias loses the
/// address when it is stored. The caller sends `filter delete table`.
pub fn table_delete(model: &Model, document: &mut Document, name: &str, address: &str) -> Value {
    if name.is_empty() || address.is_empty() {
        return json!({"status": "failed"});
    }
    if address
        .chars()
        .any(|ch| !matches!(ch, '0'..='9' | 'a'..='f' | ':' | '.' | '/' | '_'))
    {
        return json!({"status": "not_an_address"});
    }
    let mut bound = model.bind(document);
    let Ok(mut items) = items_of(model, &bound) else {
        return json!({"status": "failed"});
    };
    let mut events = Vec::new();
    if let Some(index) = items.iter().position(|item| leaf(&item.children, "name") == name) {
        let kind = leaf(&items[index].children, "type");
        if kind == "host" || kind == "network" {
            let mut tokens: Vec<String> = content_tokens(&leaf(&items[index].children, "content"))
                .into_iter()
                .map(str::to_string)
                .collect();
            let masked = if address.contains('/') {
                address.to_string()
            } else if address.contains(':') {
                format!("{address}/128")
            } else {
                format!("{address}/32")
            };
            let before = tokens.len();
            tokens.retain(|token| token != address && token != &masked);
            if tokens.len() != before {
                let uuid = items[index].uuid.clone();
                if let Some((_, NodeValue::Leaf(text))) = items[index]
                    .children
                    .iter_mut()
                    .find(|(field, _)| field == "content")
                {
                    *text = tokens.join("\n");
                }
                if let Err(message) = replace(model, &mut bound, items) {
                    return json!({"status": "failed", "status_msg": message});
                }
                let validations = validations_for(model, document, &bound, &uuid);
                if validations.keys().any(|key| key.contains("content")) {
                    return json!({"status": "failed", "validations": validations});
                }
                model.write(document, &bound);
                events.push("template reload OPNsense/Filter".to_string());
            }
        }
    }
    events.push(format!("filter delete table {name} {address}"));
    json!({"status": "done", "events": events})
}

fn leaf(nodes: &[(String, NodeValue)], name: &str) -> String {
    nodes
        .iter()
        .find(|(field, _)| field == name)
        .and_then(|(_, value)| match value {
            NodeValue::Leaf(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

fn content_tokens(text: &str) -> Vec<&str> {
    text.split(['\n', ','])
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .collect()
}

#[cfg(test)]
fn used_by(items: &[ArrayItem], skip: &str, name: &str) -> Vec<String> {
    if name.is_empty() {
        return Vec::new();
    }
    items
        .iter()
        .filter(|item| item.uuid != skip)
        .filter(|item| {
            let kind = leaf(&item.children, "type");
            kind != "geoip"
                && kind != "urltable"
                && content_tokens(&leaf(&item.children, "content")).contains(&name)
        })
        .map(|item| {
            let description = leaf(&item.children, "description");
            if description.is_empty() { leaf(&item.children, "name") } else { description }
        })
        .collect()
}

fn refactor_name(items: &mut [ArrayItem], old_name: &str, new_name: &str) {
    for item in items.iter_mut() {
        if leaf(&item.children, "type") == "geoip" {
            continue;
        }
        let Some((_, NodeValue::Leaf(text))) = item.children.iter_mut().find(|(name, _)| name == "content") else {
            continue;
        };
        let mut tokens = content_tokens(text);
        if !tokens.contains(&old_name) {
            continue;
        }
        for token in &mut tokens {
            if *token == old_name {
                *token = new_name;
            }
        }
        tokens.sort();
        tokens.dedup();
        *text = tokens.join("\n");
    }
}

fn persist(model: &Model, document: &mut Document, bound: &Bound, uuid: &str) -> Value {
    let validations = validations_for(model, document, bound, uuid);
    if !validations.is_empty() {
        return json!({"result": "failed", "validations": validations});
    }
    model.write(document, bound);
    json!({"result": "saved", "uuid": uuid})
}

fn validations_for(
    model: &Model,
    document: &Document,
    bound: &Bound,
    uuid: &str,
) -> serde_json::Map<String, Value> {
    let catalog = Catalog::from_document(document);
    let mut grouped: indexmap::IndexMap<String, Vec<String>> = indexmap::IndexMap::new();
    let prefix = format!("{ITEMS}.{uuid}");
    for issue in model.validate_with(bound, &catalog) {
        if issue.reference != prefix && !issue.reference.starts_with(&(prefix.clone() + ".")) {
            continue;
        }
        let key = issue
            .reference
            .strip_prefix(&prefix)
            .map(|rest| format!("alias{rest}"))
            .unwrap_or_else(|| "alias".into());
        let messages = grouped.entry(key).or_default();
        if !messages.iter().any(|existing| existing == &issue.message) {
            messages.push(issue.message);
        }
    }
    grouped
        .into_iter()
        .map(|(key, messages)| {
            let value = if messages.len() == 1 {
                Value::String(messages.into_iter().next().expect("one"))
            } else {
                Value::Array(messages.into_iter().map(Value::String).collect())
            };
            (key, value)
        })
        .collect()
}

#[cfg(test)]
fn presented_row(schema: &[NodeSchema], item: &ArrayItem) -> Value {
    let mut row = Map::new();
    flatten_presented(
        &Model::present_item(schema, &item.children),
        "",
        &mut row,
    );
    row.insert("uuid".into(), Value::String(item.uuid.clone()));
    Value::Object(row)
}

/// `present_item` nests containers and blanks `UpdateOnlyTextField`. Search rows stay flat.
#[cfg(test)]
fn flatten_presented(value: &Value, prefix: &str, out: &mut Map<String, Value>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                if child.is_object() {
                    flatten_presented(child, &path, out);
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

#[cfg(test)]
fn cell<'a>(row: &'a Value, field: &str) -> &'a str {
    row.get(field).and_then(Value::as_str).unwrap_or("")
}

fn items_of(model: &Model, bound: &Bound) -> Result<Vec<ArrayItem>, String> {
    model
        .array(bound, ITEMS)
        .cloned()
        .map_err(|err| err.to_string())
}

fn replace(model: &Model, bound: &mut Bound, items: Vec<ArrayItem>) -> Result<(), String> {
    model
        .replace_items(bound, ITEMS, items)
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        Model::load_file(
            "/tmp/opnsense-core/src/opnsense/mvc/app/models/OPNsense/Firewall/Alias.xml",
        )
        .expect("alias model")
    }

    fn document() -> Document {
        Document::parse(
            r#"<?xml version="1.0"?>
<opnsense>
  <system>
    <hostname>edge</hostname>
  </system>
  <OPNsense>
    <Firewall>
      <Filter version="1.0.0"><rules></rules></Filter>
    </Firewall>
  </OPNsense>
</opnsense>"#,
        )
        .expect("config")
    }

    #[test]
    fn invalid_alias_does_not_persist_and_host_round_trips() {
        let model = model();
        let mut document = document();
        let before = document.to_xml().unwrap();

        let rejected = add(
            &model,
            &mut document,
            &json!({
                "alias": {"name": "bad name", "type": "host", "content": "192.0.2.10"}
            }),
        );
        assert_eq!(rejected["result"], "failed", "{rejected}");
        assert!(
            rejected["validations"]["alias.name"]
                .as_str()
                .unwrap_or("")
                .contains("alphanumeric"),
            "{rejected}"
        );
        assert_eq!(document.to_xml().unwrap(), before);

        let saved = add(
            &model,
            &mut document,
            &json!({
                "alias": {
                    "enabled": "1",
                    "name": "web_hosts",
                    "type": "host",
                    "content": "192.0.2.10",
                    "description": "Web hosts"
                }
            }),
        );
        assert_eq!(saved["result"], "saved", "{saved}");
        let uuid = saved["uuid"].as_str().expect("uuid").to_string();
        let text = document.to_xml().unwrap();
        assert!(text.contains("<hostname>edge</hostname>"), "{text}");
        assert!(text.contains("<rules></rules>") || text.contains("<rules/>"), "{text}");
        assert!(text.contains("<name>web_hosts</name>"), "{text}");
        assert!(!text.contains("bad name"), "{text}");

        let duplicate = add(
            &model,
            &mut document,
            &json!({
                "alias": {"name": "web_hosts", "type": "host", "content": "192.0.2.11"}
            }),
        );
        assert_eq!(duplicate["result"], "failed", "{duplicate}");
        assert!(
            duplicate["validations"]["alias.name"]
                .as_str()
                .unwrap_or("")
                .contains("already exists"),
            "{duplicate}"
        );

        let listed = search(&model, &document);
        assert_eq!(listed["current"], 1);
        assert_eq!(listed["total"], 1);
        assert_eq!(listed["rowCount"], 1);
        assert_eq!(listed["rows"][0]["uuid"], uuid);
        assert_eq!(listed["rows"][0]["name"], "web_hosts");
        assert_eq!(listed["rows"][0]["type"], "host");
        assert_eq!(listed["rows"][0]["content"], "192.0.2.10");
        assert_eq!(listed["rows"][0]["description"], "Web hosts");
        assert_eq!(listed["rows"][0]["enabled"], "1");

        let bad_set = set(
            &model,
            &mut document,
            &uuid,
            &json!({"alias": {"content": "not a host"}}),
        );
        assert_eq!(bad_set["result"], "failed", "{bad_set}");
        assert!(
            bad_set["validations"]["alias.content"]
                .as_str()
                .unwrap_or("")
                .contains("not a valid"),
            "{bad_set}"
        );
        assert_eq!(search(&model, &document)["rows"][0]["content"], "192.0.2.10");

        let updated = set(
            &model,
            &mut document,
            &uuid,
            &json!({"alias": {"description": "LAN web"}}),
        );
        assert_eq!(updated["result"], "saved", "{updated}");
        assert_eq!(updated["uuid"], uuid);
        let listed = search(&model, &document);
        assert_eq!(listed["rows"][0]["description"], "LAN web");
        assert_eq!(listed["rows"][0]["name"], "web_hosts");
        assert_eq!(listed["rows"][0]["content"], "192.0.2.10");
        let text = document.to_xml().unwrap();
        assert!(text.contains("<hostname>edge</hostname>"), "{text}");
        assert!(text.contains("LAN web"), "{text}");

        let missing = set(
            &model,
            &mut document,
            "00000000-0000-4000-8000-000000000000",
            &json!({"alias": {"description": "nope"}}),
        );
        assert_eq!(missing["result"], "failed", "{missing}");
        assert!(missing["errorMessage"].as_str().is_some(), "{missing}");
        assert!(!document.to_xml().unwrap().contains(">nope<"));

        let removed = del(&model, &mut document, &uuid);
        assert_eq!(removed, json!({"result": "deleted"}));
        let listed = search(&model, &document);
        assert_eq!(listed["total"], 0);
        assert_eq!(listed["rowCount"], 0);
        assert_eq!(listed["current"], 1);
        assert!(listed["rows"].as_array().unwrap().is_empty());
        let text = document.to_xml().unwrap();
        assert!(!text.contains("web_hosts"), "{text}");
        assert!(text.contains("<hostname>edge</hostname>"), "{text}");
        assert!(text.contains("Filter"), "{text}");

        let gone = del(&model, &mut document, &uuid);
        assert_eq!(gone["result"], "failed", "{gone}");
        assert!(gone["errorMessage"].as_str().is_some(), "{gone}");
        assert!(document.to_xml().unwrap().contains("<hostname>edge</hostname>"));
    }

    #[test]
    fn alias_in_use_is_kept_and_rename_rewrites_content() {
        let model = model();
        let mut document = document();
        let saved = add(
            &model,
            &mut document,
            &json!({"alias": {"enabled":"1","name":"web_hosts","type":"host","content":"192.0.2.10","description":"Web hosts"}}),
        );
        assert_eq!(saved["result"], "saved", "{saved}");
        let uuid = saved["uuid"].as_str().unwrap().to_string();
        let nested = add(
            &model,
            &mut document,
            &json!({"alias": {"enabled":"1","name":"nested","type":"networkgroup","content":"web_hosts","description":"Uses web"}}),
        );
        assert_eq!(nested["result"], "saved", "{nested}");
        let before = document.to_xml().unwrap();
        let blocked = del(&model, &mut document, &uuid);
        assert_eq!(blocked["result"], "failed", "{blocked}");
        assert!(blocked["errorMessage"].as_str().unwrap_or("").contains("in use"), "{blocked}");
        assert_eq!(document.to_xml().unwrap(), before);

        let renamed = set(
            &model,
            &mut document,
            &uuid,
            &json!({"alias": {"name": "web_renamed"}}),
        );
        assert_eq!(renamed["result"], "saved", "{renamed}");
        let text = document.to_xml().unwrap();
        assert!(text.contains("web_renamed"), "{text}");
        assert!(text.contains("<content>web_renamed</content>"), "{text}");
        assert!(!text.contains(">web_hosts<"), "{text}");
    }

    #[test]
    fn import_rejects_the_batch_without_writing() {
        let model = model();
        let mut document = document();
        let before = document.to_xml().unwrap();
        let result = import(
            &model,
            &mut document,
            &json!({"data": {"aliases": {"alias": {
                "one": {"name":"imported","type":"host","content":"192.0.2.11","enabled":"1","description":"ok"},
                "two": {"name":"bad name","type":"host","content":"192.0.2.12","enabled":"1","description":"bad"}
            }}}}),
        );
        assert_eq!(result["status"], "failed", "{result}");
        assert_eq!(document.to_xml().unwrap(), before);
        assert_eq!(geoip(&model, &document)["alias"]["geoip"]["usages"], 0);

        assert_eq!(update_action("nope")["status"], "failed");
        assert_eq!(update_action("geoip")["events"][0], "filter update geoip");
        assert_eq!(update_action("bogons")["events"][0], "filter update bogons");

        let saved = add(
            &model,
            &mut document,
            &json!({"alias": {"enabled":"1","name":"web","type":"host","content":"192.0.2.10","description":"Web"}}),
        );
        assert_eq!(saved["result"], "saved", "{saved}");
        let before = document.to_xml().unwrap();
        let refused = table_add(&model, &mut document, "web", "not an address");
        assert_eq!(refused["status"], "not_an_address", "{refused}");
        assert_eq!(document.to_xml().unwrap(), before);
        let missing = table_add(&model, &mut document, "missing", "192.0.2.55");
        assert_eq!(missing["status"], "failed", "{missing}");
        assert_eq!(document.to_xml().unwrap(), before);
        let added = table_add(&model, &mut document, "web", "192.0.2.55");
        assert_eq!(added["status"], "done", "{added}");
        assert_eq!(added["events"][0], "template reload OPNsense/Filter");
        assert_eq!(added["events"][1], "filter add table web 192.0.2.55");
        assert!(document.to_xml().unwrap().contains("192.0.2.55"), "{}", document.to_xml().unwrap());
        assert!(document.to_xml().unwrap().contains("<hostname>edge</hostname>"));
        let flushed = table_flush("web");
        assert_eq!(flushed["events"][0], "filter delete table web ALL");
        assert!(document.to_xml().unwrap().contains("192.0.2.55"));
        assert_eq!(table_flush("bad name")["status"], "failed");
    }
}
