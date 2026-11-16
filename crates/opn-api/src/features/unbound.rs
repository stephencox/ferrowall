//! Unbound host overrides (`/api/unbound/settings/*_host_override`).
//!
//! Search, add, set, and delete follow `SettingsController` and
//! `ApiMutableModelControllerBase`. Alias rows are nested on search and
//! removed with the host they point at. Forwards are `dots.dot` rows whose
//! type is `forward`. Blocklists are `dnsbl.blocklist`.

use opn_model::{ArrayItem, Catalog, Document, FieldKind, Model, NodeKind, NodeSchema, NodeValue};
use serde_json::{json, Map, Value};

const HOSTS: &str = "hosts.host";
const ALIASES: &str = "aliases.alias";

pub fn search(model: &Model, document: &Document) -> Value {
    let bound = model.bind(document);
    let (Ok(schema), Ok(items)) = (model.item_schema(HOSTS), model.array(&bound, HOSTS)) else {
        return empty_grid();
    };
    let items = items.clone();
    let aliases = model
        .array(&bound, ALIASES).cloned()
        .unwrap_or_default();
    let alias_schema = model.item_schema(ALIASES).unwrap_or(&[]);
    let mut rows = Vec::with_capacity(items.len());
    for item in &items {
        let mut row = presented_row(schema, &item.uuid, &item.children);
        let reflected = reflected_aliases(&item.uuid, leaf(&item.children, "domain"), &aliases);
        row.insert("aliases".into(), Value::String(reflected));
        // Copied before `isAlias` so a child does not inherit the parent flag.
        let child_base = row.clone();
        row.insert("isAlias".into(), Value::Bool(false));
        let children = alias_children(&child_base, &item.uuid, &aliases, alias_schema);
        if !children.is_empty() {
            row.insert("_children".into(), Value::Array(children));
        }
        rows.push(Value::Object(row));
    }
    grid(rows)
}

pub fn add(model: &Model, document: &mut Document, body: &Value) -> Value {
    store(model, document, None, body)
}

pub fn set(model: &Model, document: &mut Document, uuid: &str, body: &Value) -> Value {
    store(model, document, Some(uuid), body)
}

pub fn search_acl(model: &Model, document: &Document) -> Value {
    crate::grid::ArrayApi { items: "acls.acl", key: "acl" }.search(model, document)
}

pub fn add_acl(model: &Model, document: &mut Document, body: &Value) -> Value {
    crate::grid::ArrayApi { items: "acls.acl", key: "acl" }.add(model, document, body)
}

fn dots() -> crate::grid::ArrayApi<'static> {
    crate::grid::ArrayApi { items: "dots.dot", key: "dot" }
}

fn blocklists() -> crate::grid::ArrayApi<'static> {
    crate::grid::ArrayApi { items: "dnsbl.blocklist", key: "blocklist" }
}

pub fn search_forward(model: &Model, document: &Document) -> Value {
    search_typed(model, document, "forward")
}

pub fn search_dot(model: &Model, document: &Document) -> Value {
    search_typed(model, document, "dot")
}

pub fn add_forward(model: &Model, document: &mut Document, body: &Value) -> Value {
    dots().add(model, document, &force_type(body, "forward"))
}

pub fn add_dot(model: &Model, document: &mut Document, body: &Value) -> Value {
    dots().add(model, document, &force_type(body, "dot"))
}

pub fn set_forward(model: &Model, document: &mut Document, uuid: &str, body: &Value) -> Value {
    dots().set(model, document, uuid, &force_type(body, "forward"))
}

pub fn set_dot(model: &Model, document: &mut Document, uuid: &str, body: &Value) -> Value {
    dots().set(model, document, uuid, &force_type(body, "dot"))
}

pub fn del_dot(model: &Model, document: &mut Document, uuid: &str) -> Value {
    dots().del(model, document, uuid)
}

pub fn toggle_dot(model: &Model, document: &mut Document, uuid: &str, enabled: Option<&str>) -> Value {
    dots().toggle(model, document, uuid, enabled)
}

fn search_typed(model: &Model, document: &Document, kind: &str) -> Value {
    let all = dots().search(model, document);
    let rows: Vec<Value> = all["rows"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|row| row.get("type").and_then(Value::as_str) == Some(kind))
        .collect();
    let total = rows.len();
    json!({"rows": rows, "rowCount": total, "total": total, "current": 1})
}

/// `SettingsController` forces the row type. A posted `type` cannot move a
/// forwarder into DNS-over-TLS, or the other way around.
fn force_type(body: &Value, kind: &str) -> Value {
    let mut body = body.clone();
    if let Some(map) = body.get_mut("dot").and_then(Value::as_object_mut) {
        map.insert("type".into(), Value::String(kind.into()));
    }
    body
}

pub fn search_dnsbl(model: &Model, document: &Document) -> Value {
    blocklists().search(model, document)
}

pub fn add_dnsbl(model: &Model, document: &mut Document, body: &Value) -> Value {
    blocklists().add(model, document, body)
}

pub fn render(model: &Model, document: &Document) -> String {
    crate::grid::render_section(model, document)
}

pub const RECONFIGURE_EVENT: &str = "template reload OPNsense/Unbound/*";

pub fn del(model: &Model, document: &mut Document, uuid: &str) -> Value {
    let mut bound = model.bind(document);
    let Ok(items) = model.array(&bound, HOSTS) else {
        return failed_message("hosts.host not found");
    };
    let ids: Vec<&str> = uuid.split(',').filter(|id| !id.is_empty()).collect();
    let items = items.clone();
    let kept: Vec<_> = items
        .iter()
        .filter(|item| !ids.iter().any(|id| item.uuid == *id))
        .cloned()
        .collect();
    if ids.is_empty() || kept.len() == items.len() {
        return failed_message("not found");
    }
    // delHostOverrideAction drops aliases whose host uuid is in this list.
    if let Ok(aliases) = model.array(&bound, ALIASES) {
        let kept_aliases: Vec<_> = aliases
            .iter()
            .filter(|alias| {
                let host = leaf(&alias.children, "host");
                !ids.contains(&host)
            })
            .cloned()
            .collect();
        if let Err(err) = model.replace_items(&mut bound, ALIASES, kept_aliases) {
            return failed_message(&err.to_string());
        }
    }
    if let Err(err) = model.replace_items(&mut bound, HOSTS, kept) {
        return failed_message(&err.to_string());
    }
    model.fill_auto_numbers(&mut bound);
    model.write(document, &bound);
    json!({"result": "deleted"})
}

fn store(model: &Model, document: &mut Document, uuid: Option<&str>, body: &Value) -> Value {
    let Some(map) = body.get("host").and_then(Value::as_object) else {
        return json!({"result": "failed"});
    };
    let mut bound = model.bind(document);
    let Ok(schema) = model.item_schema(HOSTS) else {
        return failed_message("hosts.host not found");
    };
    let Ok(existing) = model.array(&bound, HOSTS) else {
        return failed_message("hosts.host not found");
    };
    let mut items = existing.clone();
    let (uuid, mut children, created) = match uuid {
        None => match model.new_item(HOSTS) {
            Ok(pair) => (pair.0, pair.1, true),
            Err(err) => return failed_message(&err.to_string()),
        },
        Some(uuid) => {
            if let Some(item) = items.iter().find(|item| item.uuid == uuid) {
                (uuid.to_string(), item.children.clone(), false)
            } else if is_uuid(uuid) {
                match model.new_item(HOSTS) {
                    Ok((_, children)) => (uuid.to_string(), children, true),
                    Err(err) => return failed_message(&err.to_string()),
                }
            } else {
                return json!({"result": "failed"});
            }
        }
    };
    if let Err(message) = Model::apply_map(schema, &mut children, map) {
        return failed_message(&message);
    }
    if created {
        items.push(ArrayItem {
            uuid: uuid.clone(),
            children,
        });
    } else if let Some(item) = items.iter_mut().find(|item| item.uuid == uuid) {
        item.children = children;
    }
    if let Err(err) = model.replace_items(&mut bound, HOSTS, items) {
        return failed_message(&err.to_string());
    }
    model.fill_auto_numbers(&mut bound);
    let validations = validations_for(model, document, &bound, &uuid);
    if !validations.is_empty() {
        return json!({"result": "failed", "validations": validations});
    }
    model.write(document, &bound);
    json!({"result": "saved", "uuid": uuid})
}

fn validations_for(
    model: &Model,
    document: &Document,
    bound: &opn_model::Bound,
    uuid: &str,
) -> Map<String, Value> {
    let catalog = Catalog::from_document(document);
    let prefix = format!("{HOSTS}.{uuid}");
    let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
    for issue in model.validate_with(bound, &catalog) {
        if issue.reference != prefix && !issue.reference.starts_with(&(prefix.clone() + ".")) {
            continue;
        }
        let rest = issue.reference.strip_prefix(&prefix).unwrap_or("");
        push_message(&mut grouped, format!("host{rest}"), issue.message);
    }
    // Unbound::performValidation. HostnameField accepts a trailing dot.
    if let Ok(items) = model.array(bound, HOSTS) {
        if let Some(item) = items.iter().find(|item| item.uuid == uuid) {
            if leaf(&item.children, "hostname").ends_with('.') {
                push_message(
                    &mut grouped,
                    "host.hostname".into(),
                    "A valid hostname must be specified.".into(),
                );
            }
        }
    }
    let mut validations = Map::new();
    for (key, messages) in grouped {
        let value = if messages.len() == 1 {
            Value::String(messages.into_iter().next().expect("message"))
        } else {
            Value::Array(messages.into_iter().map(Value::String).collect())
        };
        validations.insert(key, value);
    }
    validations
}

fn push_message(grouped: &mut Vec<(String, Vec<String>)>, key: String, message: String) {
    if let Some((_, messages)) = grouped.iter_mut().find(|(existing, _)| existing == &key) {
        if !messages.iter().any(|existing| existing == &message) {
            messages.push(message);
        }
    } else {
        grouped.push((key, vec![message]));
    }
}

fn presented_row(
    schema: &[NodeSchema],
    uuid: &str,
    nodes: &[(String, NodeValue)],
) -> Map<String, Value> {
    let mut row = Map::new();
    row.insert("uuid".into(), Value::String(uuid.to_string()));
    let Value::Object(fields) = Model::present_item(schema, nodes) else {
        return row;
    };
    for (key, value) in fields {
        if let Some(label) = option_label(schema, &key, &value) {
            row.insert(format!("%{key}"), Value::String(label));
        }
        row.insert(key, value);
    }
    row
}

/// `UIModelGrid` adds `%field` when an option label differs from the stored value.
fn option_label(schema: &[NodeSchema], key: &str, value: &Value) -> Option<String> {
    let text = value.as_str()?;
    let node = schema.iter().find(|node| node.name == key)?;
    let NodeKind::Leaf(spec) = &node.kind else {
        return None;
    };
    if spec.kind != FieldKind::Option {
        return None;
    }
    let label = spec
        .options
        .iter()
        .find(|(option, _)| option == text)
        .map(|(_, label)| label.clone())?;
    if label != text && !label.is_empty() {
        Some(label)
    } else {
        None
    }
}

fn alias_children(
    base: &Map<String, Value>,
    host_uuid: &str,
    aliases: &[ArrayItem],
    schema: &[NodeSchema],
) -> Vec<Value> {
    let mut children = Vec::new();
    for alias in aliases {
        if leaf(&alias.children, "host") != host_uuid {
            continue;
        }
        let mut child = base.clone();
        child.insert("uuid".into(), Value::String(alias.uuid.clone()));
        child.insert("isAlias".into(), Value::Bool(true));
        child.shift_remove("aliases");
        let Value::Object(fields) = Model::present_item(schema, &alias.children) else {
            children.push(Value::Object(child));
            continue;
        };
        for key in ["enabled", "hostname", "domain", "description"] {
            if let Some(value) = fields.get(key) {
                child.insert(key.into(), value.clone());
            }
        }
        children.push(Value::Object(child));
    }
    children
}

/// `AliasReflector` fills `aliases` from `aliases.alias` after the model loads.
fn reflected_aliases(host_uuid: &str, host_domain: &str, aliases: &[ArrayItem]) -> String {
    aliases
        .iter()
        .filter(|alias| leaf(&alias.children, "host") == host_uuid)
        .filter_map(|alias| {
            let hostname = leaf(&alias.children, "hostname");
            let domain = leaf(&alias.children, "domain");
            let mut name = String::new();
            if !hostname.is_empty() {
                name.push_str(hostname);
                name.push('.');
            }
            if !domain.is_empty() {
                name.push_str(domain);
            } else {
                name.push_str(host_domain);
            }
            if name.is_empty() {
                None
            } else {
                Some(name)
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn grid(rows: Vec<Value>) -> Value {
    let count = rows.len();
    json!({
        "rows": rows,
        "rowCount": count,
        "total": count,
        "current": 1,
    })
}

fn empty_grid() -> Value {
    json!({"rows": [], "rowCount": 0, "total": 0, "current": 1})
}

fn failed_message(message: &str) -> Value {
    json!({"result": "failed", "errorMessage": message})
}

fn leaf<'a>(nodes: &'a [(String, NodeValue)], name: &str) -> &'a str {
    nodes
        .iter()
        .find(|(node, _)| node == name)
        .and_then(|(_, value)| match value {
            NodeValue::Leaf(text) => Some(text.as_str()),
            _ => None,
        })
        .unwrap_or("")
}

fn is_uuid(value: &str) -> bool {
    let parts: Vec<_> = value.split('-').collect();
    parts.len() == 5
        && parts[0].len() == 8
        && parts[1].len() == 4
        && parts[2].len() == 4
        && parts[3].len() == 4
        && parts[4].len() == 12
        && value.chars().all(|ch| ch == '-' || ch.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str =
        "/tmp/opnsense-core/src/opnsense/mvc/app/models/OPNsense/Unbound/Unbound.xml";
    const ROUTER: &str = "11111111-1111-4111-8111-111111111111";
    const ALIAS: &str = "22222222-2222-4222-8222-222222222222";

    fn model() -> Model {
        Model::load_file(MODEL).expect("Unbound.xml")
    }

    fn document() -> Document {
        Document::parse(
            r#"<opnsense>
  <system><hostname>keep-me</hostname></system>
  <OPNsense>
    <unboundplus version="1.0.15">
      <general><enabled>1</enabled></general>
      <hosts>
        <host uuid="11111111-1111-4111-8111-111111111111">
          <enabled>1</enabled>
          <hostname>router</hostname>
          <domain>example.com</domain>
          <rr>A</rr>
          <server>192.0.2.1</server>
          <description>gateway</description>
        </host>
      </hosts>
      <aliases>
        <alias uuid="22222222-2222-4222-8222-222222222222">
          <enabled>1</enabled>
          <host>11111111-1111-4111-8111-111111111111</host>
          <hostname>gw</hostname>
          <domain>example.com</domain>
          <description>short</description>
        </alias>
      </aliases>
    </unboundplus>
  </OPNsense>
</opnsense>"#,
        )
        .expect("config")
    }

    fn row<'a>(body: &'a Value, uuid: &str) -> &'a Value {
        body["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .find(|row| row["uuid"] == uuid)
            .unwrap_or_else(|| panic!("missing {uuid} in {body}"))
    }

    #[test]
    fn invalid_host_does_not_persist() {
        let model = model();
        let mut document = document();
        let before = document.to_xml().unwrap();
        let failed = add(
            &model,
            &mut document,
            &json!({
                "host": {
                    "hostname": "bad host",
                    "domain": "example.com",
                    "rr": "A",
                    "server": "192.0.2.10"
                }
            }),
        );
        assert_eq!(failed["result"], "failed", "{failed}");
        assert!(
            failed["validations"]["host.hostname"]
                .as_str()
                .unwrap_or("")
                .contains("hostname"),
            "{failed}"
        );
        assert!(failed.get("uuid").is_none(), "{failed}");
        assert_eq!(document.to_xml().unwrap(), before);
        let listed = search(&model, &document);
        assert_eq!(listed["total"], 1);
        assert_eq!(row(&listed, ROUTER)["hostname"], "router");
    }

    #[test]
    fn valid_host_round_trips_and_deletes() {
        let model = model();
        let mut document = document();
        let listed = search(&model, &document);
        assert_eq!(listed["current"], 1);
        assert_eq!(listed["rowCount"], 1);
        assert_eq!(listed["total"], 1);
        let router = row(&listed, ROUTER);
        assert_eq!(router["isAlias"], false);
        assert_eq!(router["hostname"], "router");
        assert_eq!(router["domain"], "example.com");
        assert_eq!(router["server"], "192.0.2.1");
        assert_eq!(router["rr"], "A");
        assert_eq!(router["%rr"], "A (IPv4 address)");
        assert_eq!(router["aliases"], "gw.example.com");
        let child = &router["_children"][0];
        assert_eq!(child["uuid"], ALIAS);
        assert_eq!(child["isAlias"], true);
        assert_eq!(child["hostname"], "gw");
        assert_eq!(child["domain"], "example.com");
        assert_eq!(child["description"], "short");
        assert_eq!(child["enabled"], "1");
        assert!(child.get("aliases").is_none());

        let saved = add(
            &model,
            &mut document,
            &json!({
                "host": {
                    "hostname": "printer",
                    "domain": "example.com",
                    "rr": "A",
                    "server": "192.0.2.10",
                    "description": "lab printer"
                }
            }),
        );
        assert_eq!(saved["result"], "saved", "{saved}");
        let uuid = saved["uuid"].as_str().unwrap().to_string();
        let xml = document.to_xml().unwrap();
        assert!(xml.contains("<hostname>printer</hostname>"), "{xml}");
        assert!(xml.contains("<hostname>keep-me</hostname>"), "{xml}");
        assert!(xml.contains("gw"), "{xml}");

        let listed = search(&model, &document);
        assert_eq!(listed["rowCount"], 2);
        assert_eq!(listed["total"], 2);
        assert_eq!(listed["current"], 1);
        let printer = row(&listed, &uuid);
        assert_eq!(printer["hostname"], "printer");
        assert_eq!(printer["domain"], "example.com");
        assert_eq!(printer["server"], "192.0.2.10");
        assert_eq!(printer["description"], "lab printer");
        assert_eq!(printer["rr"], "A");
        assert_eq!(printer["enabled"], "1");
        assert_eq!(printer["addptr"], "1");
        assert_eq!(printer["isAlias"], false);
        assert_eq!(printer["aliases"], "");
        assert!(printer.get("_children").is_none(), "{printer}");

        let updated = set(
            &model,
            &mut document,
            &uuid,
            &json!({"host": {"description": "lab printer renamed"}}),
        );
        assert_eq!(updated["result"], "saved", "{updated}");
        assert_eq!(updated["uuid"], uuid);
        let listed = search(&model, &document);
        let printer = row(&listed, &uuid);
        assert_eq!(printer["description"], "lab printer renamed");
        assert_eq!(printer["hostname"], "printer");
        assert_eq!(printer["server"], "192.0.2.10");

        let removed = del(&model, &mut document, &uuid);
        assert_eq!(removed, json!({"result": "deleted"}));
        let listed = search(&model, &document);
        assert_eq!(listed["total"], 1);
        assert!(listed["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["uuid"] != uuid));
        assert_eq!(row(&listed, ROUTER)["_children"][0]["uuid"], ALIAS);
        let xml = document.to_xml().unwrap();
        assert!(!xml.contains("lab printer"), "{xml}");
        assert!(xml.contains("<hostname>keep-me</hostname>"));
        assert!(xml.contains(&format!("uuid=\"{ALIAS}\"")));

        let removed = del(&model, &mut document, ROUTER);
        assert_eq!(removed["result"], "deleted");
        let listed = search(&model, &document);
        assert_eq!(listed["rows"].as_array().unwrap().len(), 0);
        assert_eq!(listed["rowCount"], 0);
        assert_eq!(listed["total"], 0);
        assert_eq!(listed["current"], 1);
        let xml = document.to_xml().unwrap();
        assert!(!xml.contains("router"), "{xml}");
        assert!(!xml.contains(ALIAS), "{xml}");
        assert!(xml.contains("<hostname>keep-me</hostname>"), "{xml}");

        let before = document.to_xml().unwrap();
        let missing = del(
            &model,
            &mut document,
            "33333333-3333-4333-8333-333333333333",
        );
        assert_eq!(missing["result"], "failed", "{missing}");
        assert!(missing["errorMessage"]
            .as_str()
            .unwrap()
            .contains("not found"));
        assert_eq!(document.to_xml().unwrap(), before);

        let rejected = set(
            &model,
            &mut document,
            "nope",
            &json!({"host": {"description": "nope"}}),
        );
        assert_eq!(rejected, json!({"result": "failed"}));
        assert_eq!(document.to_xml().unwrap(), before);
    }

    #[test]
    fn access_list_round_trips_and_reconfigure_renders_the_section() {
        let model = model();
        let mut document = document();
        let before = document.to_xml().unwrap();
        let rejected = add_acl(
            &model,
            &mut document,
            &json!({"acl": {"name": "bad name", "action": "allow", "networks": "192.0.2.0/24"}}),
        );
        assert_eq!(rejected["result"], "failed", "{rejected}");
        assert_eq!(document.to_xml().unwrap(), before);
        let saved = add_acl(
            &model,
            &mut document,
            &json!({"acl": {"enabled":"1","name":"lan","action":"allow","networks":"192.0.2.0/24","description":"lab"}}),
        );
        assert_eq!(saved["result"], "saved", "{saved}");
        assert_eq!(search_acl(&model, &document)["rows"][0]["name"], "lan");
        let rendered = render(&model, &document);
        assert!(rendered.contains("lan"), "{rendered}");
        assert_eq!(RECONFIGURE_EVENT, "template reload OPNsense/Unbound/*");
        assert!(document.to_xml().unwrap().contains("<hostname>keep-me</hostname>"));

        let before = document.to_xml().unwrap();
        let bad_forward = add_forward(
            &model,
            &mut document,
            &json!({"dot": {"enabled":"1","server":"not a server","port":"53","forward_tcp_upstream":"0","forward_first":"0"}}),
        );
        assert_eq!(bad_forward["result"], "failed", "{bad_forward}");
        assert_eq!(document.to_xml().unwrap(), before);
        let forward = add_forward(
            &model,
            &mut document,
            &json!({"dot": {"enabled":"1","server":"192.0.2.53","port":"53","forward_tcp_upstream":"0","forward_first":"0","description":"lab"}}),
        );
        assert_eq!(forward["result"], "saved", "{forward}");
        assert_eq!(search_forward(&model, &document)["rows"][0]["server"], "192.0.2.53");
        assert_eq!(search_forward(&model, &document)["rows"][0]["type"], "forward");
        assert_eq!(search_dot(&model, &document)["rowCount"], 0);
        let before = document.to_xml().unwrap();
        let bad_dot = add_dot(
            &model,
            &mut document,
            &json!({"dot": {"enabled":"1","type":"forward","server":"not a server","port":"853","forward_tcp_upstream":"0","forward_first":"0"}}),
        );
        assert_eq!(bad_dot["result"], "failed", "{bad_dot}");
        assert_eq!(document.to_xml().unwrap(), before);
        let dot = add_dot(
            &model,
            &mut document,
            &json!({"dot": {"enabled":"1","type":"forward","server":"192.0.2.54","port":"853","forward_tcp_upstream":"0","forward_first":"0","description":"tls"}}),
        );
        assert_eq!(dot["result"], "saved", "{dot}");
        assert_eq!(search_dot(&model, &document)["rows"][0]["type"], "dot");
        assert_eq!(search_dot(&model, &document)["rows"][0]["server"], "192.0.2.54");
        assert_eq!(search_forward(&model, &document)["rowCount"], 1);

        let bad_list = add_dnsbl(
            &model,
            &mut document,
            &json!({"blocklist": {"enabled":"1","description":"ads","cache_ttl":"72000","wildcards":"!!!"}}),
        );
        assert_eq!(bad_list["result"], "failed", "{bad_list}");
        let listed = add_dnsbl(
            &model,
            &mut document,
            &json!({"blocklist": {"enabled":"1","description":"ads","cache_ttl":"72000","type":"ag"}}),
        );
        assert_eq!(listed["result"], "saved", "{listed}");
        assert_eq!(search_dnsbl(&model, &document)["rows"][0]["description"], "ads");
        let rendered = render(&model, &document);
        assert!(rendered.contains("192.0.2.53"), "{rendered}");
        assert!(rendered.contains("ads"), "{rendered}");
        assert!(document.to_xml().unwrap().contains("<hostname>keep-me</hostname>"));
    }
}
