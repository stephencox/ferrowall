use std::net::IpAddr;

use opn_model::{ArrayItem, Bound, Catalog, Document, Model, NodeSchema, NodeValue};
use serde_json::{json, Map, Value};

const PATH: &str = "destinations.destination";

pub fn search(model: &Model, document: &Document) -> Value {
    let bound = model.bind(document);
    let Ok(items) = model.array(&bound, PATH) else {
        return empty_page();
    };
    let Ok(schema) = model.item_schema(PATH) else {
        return empty_page();
    };
    let mut rows: Vec<Value> = items.iter().map(|item| row(schema, item)).collect();
    rows.sort_by(|left, right| {
        let ordering = cell(left, "description")
            .to_lowercase()
            .cmp(&cell(right, "description").to_lowercase());
        ordering.then_with(|| cell(left, "uuid").cmp(&cell(right, "uuid")))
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
    let Some(map) = body.get("destination").and_then(Value::as_object) else {
        return json!({"result": "failed"});
    };
    let (uuid, children) = match model.new_item(PATH) {
        Ok(item) => item,
        Err(err) => return failed(&err.to_string()),
    };
    store(model, document, &uuid, children, map, true)
}

pub fn set(model: &Model, document: &mut Document, uuid: &str, body: &Value) -> Value {
    let Some(map) = body.get("destination").and_then(Value::as_object) else {
        return json!({"result": "failed"});
    };
    let bound = model.bind(document);
    let items = match model.array(&bound, PATH) {
        Ok(items) => items,
        Err(err) => return failed(&err.to_string()),
    };
    if let Some(item) = items.iter().find(|item| item.uuid == uuid) {
        return store(model, document, uuid, item.children.clone(), map, false);
    }
    if !is_uuid(uuid) {
        return json!({"result": "failed"});
    }
    let children = match model.new_item(PATH) {
        Ok((_, children)) => children,
        Err(err) => return failed(&err.to_string()),
    };
    store(model, document, uuid, children, map, true)
}

pub fn get(model: &Model, document: &Document, uuid: Option<&str>) -> Value {
    grid_api().get(model, document, uuid)
}

pub fn toggle(model: &Model, document: &mut Document, uuid: &str, enabled: Option<&str>) -> Value {
    grid_api().toggle(model, document, uuid, enabled)
}

/// Destination stanzas the syslog reconfigure action writes before
/// `template reload OPNsense/Syslog`. This is not a syslog-ng process.
pub fn render(model: &Model, document: &Document) -> String {
    let bound = model.bind(document);
    let Ok(items) = model.array(&bound, PATH) else {
        return String::from("# syslog\n");
    };
    let mut out = String::from("# syslog\n");
    for item in items {
        if leaf(&item.children, "enabled") == "0" {
            continue;
        }
        let id = item.uuid.replace('-', "");
        out.push_str(&format!(
            "destination d_{id} {{\n    {}(\"{}\" port({}));\n}}\n",
            leaf(&item.children, "transport"),
            leaf(&item.children, "hostname"),
            leaf(&item.children, "port")
        ));
    }
    out
}

fn grid_api() -> crate::grid::ArrayApi<'static> {
    crate::grid::ArrayApi { items: PATH, key: "destination" }
}

const PROGRAMS: &[&str] = &[
    "audit", "cron", "filterlog", "unbound", "openvpn", "wireguard", "suricata", "dhcpd", "ntpd",
];

pub fn del(model: &Model, document: &mut Document, uuid: &str) -> Value {
    let mut bound = model.bind(document);
    let items = match model.array(&bound, PATH) {
        Ok(items) => items.clone(),
        Err(err) => return failed(&err.to_string()),
    };
    let ids: Vec<&str> = uuid.split(',').filter(|id| !id.is_empty()).collect();
    let before = items.len();
    let kept: Vec<_> = items
        .into_iter()
        .filter(|item| !ids.iter().any(|id| item.uuid == *id))
        .collect();
    if kept.len() == before {
        return failed("not found");
    }
    if let Err(err) = model.replace_items(&mut bound, PATH, kept) {
        return failed(&err.to_string());
    }
    model.write(document, &bound);
    json!({"result": "deleted"})
}

fn store(
    model: &Model,
    document: &mut Document,
    uuid: &str,
    mut children: Vec<(String, NodeValue)>,
    map: &Map<String, Value>,
    created: bool,
) -> Value {
    let schema = match model.item_schema(PATH) {
        Ok(schema) => schema,
        Err(err) => return failed(&err.to_string()),
    };
    let posted = field_map(map);
    if let Err(message) = Model::apply_map(schema, &mut children, &posted) {
        return failed(&message);
    }
    let mut bound = model.bind(document);
    let mut items = match model.array(&bound, PATH) {
        Ok(items) => items.clone(),
        Err(err) => return failed(&err.to_string()),
    };
    if created {
        items.push(ArrayItem {
            uuid: uuid.to_string(),
            children,
        });
    } else if let Some(item) = items.iter_mut().find(|item| item.uuid == uuid) {
        item.children = children;
    } else {
        return failed("not found");
    }
    if let Err(err) = model.replace_items(&mut bound, PATH, items) {
        return failed(&err.to_string());
    }
    model.fill_auto_numbers(&mut bound);
    let mut validations = collect_validations(model, document, &bound, uuid);
    if let Some(message) = program_error(map) {
        validations.insert("destination.program".into(), Value::String(message));
    }
    if !validations.is_empty() {
        return json!({
            "result": "failed",
            "validations": Value::Object(validations),
        });
    }
    model.write(document, &bound);
    json!({"result": "saved", "uuid": uuid})
}

fn program_error(map: &Map<String, Value>) -> Option<String> {
    let program = map.get("program").and_then(Value::as_str).unwrap_or("");
    if program.is_empty() {
        return None;
    }
    let unknown = program.split(',').map(str::trim).find(|token| {
        !token.is_empty() && !PROGRAMS.contains(token)
    });
    unknown.map(|_| "Specify valid source applications.".into())
}

fn collect_validations(
    model: &Model,
    document: &Document,
    bound: &Bound,
    uuid: &str,
) -> Map<String, Value> {
    let catalog = Catalog::from_document(document);
    let mut grouped: indexmap::IndexMap<String, Vec<String>> = indexmap::IndexMap::new();
    let prefix = format!("{PATH}.{uuid}");
    for issue in model.validate_with(bound, &catalog) {
        if issue.reference != prefix && !issue.reference.starts_with(&(prefix.clone() + ".")) {
            continue;
        }
        let key = issue
            .reference
            .strip_prefix(&prefix)
            .map(|rest| format!("destination{rest}"))
            .unwrap_or_else(|| "destination".into());
        push_message(&mut grouped, key, issue.message);
    }
    if let Ok(items) = model.array(bound, PATH) {
        if let Some(item) = items.iter().find(|item| item.uuid == uuid) {
            for (field, message) in destination_checks(&item.children) {
                push_message(&mut grouped, format!("destination.{field}"), message);
            }
        }
    }
    grouped
        .into_iter()
        .map(|(key, messages)| {
            let value = match messages.as_slice() {
                [only] => Value::String(only.clone()),
                _ => Value::Array(messages.into_iter().map(Value::String).collect()),
            };
            (key, value)
        })
        .collect()
}

/// `Syslog::performValidation` checks. They are not expressed in Syslog.xml.
fn destination_checks(nodes: &[(String, NodeValue)]) -> Vec<(&'static str, String)> {
    let transport = leaf(nodes, "transport");
    let hostname = leaf(nodes, "hostname");
    let certificate = leaf(nodes, "certificate");
    let mut messages = Vec::new();
    if matches!(
        transport,
        "udp4" | "udp6" | "tcp4" | "tcp6" | "tls4" | "tls6"
    ) && hostname.parse::<IpAddr>().is_ok()
    {
        let family = transport.as_bytes().get(3).copied().unwrap_or(b'4');
        let host_family = if hostname.contains(':') { b'6' } else { b'4' };
        if family != host_family {
            let message = "Transport protocol does not match address in hostname".to_string();
            messages.push(("hostname", message.clone()));
            messages.push(("transport", message));
        }
    }
    if matches!(transport, "tls4" | "tls6") && certificate.is_empty() {
        let message = "A certificate is required for tls types".to_string();
        messages.push(("certificate", message.clone()));
        messages.push(("transport", message));
    }
    messages
}

fn push_message(grouped: &mut indexmap::IndexMap<String, Vec<String>>, key: String, message: String) {
    let messages = grouped.entry(key).or_default();
    if !messages.iter().any(|existing| existing == &message) {
        messages.push(message);
    }
}

fn row(schema: &[NodeSchema], item: &ArrayItem) -> Value {
    let mut fields = Map::new();
    fields.insert("uuid".into(), Value::String(item.uuid.clone()));
    if let Value::Object(presented) = Model::present_item(schema, &item.children) {
        for (key, value) in presented {
            fields.insert(key, value);
        }
    }
    Value::Object(fields)
}

fn field_map(map: &Map<String, Value>) -> Map<String, Value> {
    map.iter()
        .map(|(key, value)| (key.clone(), coerce(value)))
        .collect()
}

fn coerce(value: &Value) -> Value {
    match value {
        Value::Array(items) => {
            Value::String(items.iter().map(scalar).collect::<Vec<_>>().join(","))
        }
        Value::Number(number) => Value::String(number.to_string()),
        Value::Bool(flag) => Value::String(if *flag { "1" } else { "0" }.into()),
        other => other.clone(),
    }
}

fn scalar(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => {
            if *flag {
                "1".into()
            } else {
                "0".into()
            }
        }
        Value::Null => String::new(),
        other => other.to_string(),
    }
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

fn cell(row: &Value, field: &str) -> String {
    row.get(field)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn empty_page() -> Value {
    json!({"rows": [], "rowCount": 0, "total": 0, "current": 1})
}

fn failed(message: &str) -> Value {
    json!({"result": "failed", "errorMessage": message})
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

    const SYSLOG_XML: &str =
        "/tmp/opnsense-core/src/opnsense/mvc/app/models/OPNsense/Syslog/Syslog.xml";
    const KEPT: &str = "11111111-1111-4111-8111-111111111111";

    fn model() -> Model {
        Model::load_file(SYSLOG_XML).expect("Syslog.xml")
    }

    fn document() -> Document {
        Document::parse(
            r#"<?xml version="1.0"?>
<opnsense>
  <system><hostname>OPNsense</hostname></system>
  <cert><refid>logcert</refid><descr>Log</descr></cert>
  <OPNsense>
    <Syslog version="1.0.3">
      <destinations>
        <destination uuid="11111111-1111-4111-8111-111111111111">
          <enabled>1</enabled>
          <transport>udp4</transport>
          <hostname>192.0.2.1</hostname>
          <port>514</port>
          <description>kept</description>
        </destination>
      </destinations>
    </Syslog>
  </OPNsense>
</opnsense>"#,
        )
        .expect("config")
    }

    fn validation_text(value: &Value) -> String {
        match value {
            Value::String(text) => text.clone(),
            Value::Array(items) => items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
            other => other.to_string(),
        }
    }

    #[test]
    fn invalid_destination_does_not_persist() {
        let model = model();
        let mut document = document();
        let before = document.to_xml().unwrap();

        let rejected = add(
            &model,
            &mut document,
            &json!({
                "destination": {
                    "transport": "udp4",
                    "hostname": "not a host",
                    "port": "70000",
                    "description": "rejected"
                }
            }),
        );
        assert_eq!(rejected["result"], "failed");
        let validations = &rejected["validations"];
        assert!(
            validation_text(&validations["destination.hostname"]).contains("not a valid"),
            "{rejected}"
        );
        assert!(
            validation_text(&validations["destination.port"]).contains("1-65535"),
            "{rejected}"
        );
        assert_eq!(document.to_xml().unwrap(), before);

        let mismatch = add(
            &model,
            &mut document,
            &json!({
                "destination": {
                    "transport": "udp6",
                    "hostname": "192.0.2.10",
                    "port": "514",
                    "description": "family"
                }
            }),
        );
        assert_eq!(mismatch["result"], "failed");
        assert!(
            validation_text(&mismatch["validations"]["destination.hostname"])
                .contains("does not match"),
            "{mismatch}"
        );
        assert_eq!(document.to_xml().unwrap(), before);

        let tls = add(
            &model,
            &mut document,
            &json!({
                "destination": {
                    "transport": "tls4",
                    "hostname": "logs.example.com",
                    "port": "6514",
                    "description": "tls"
                }
            }),
        );
        assert_eq!(tls["result"], "failed");
        assert!(
            validation_text(&tls["validations"]["destination.certificate"])
                .contains("certificate is required"),
            "{tls}"
        );
        assert_eq!(document.to_xml().unwrap(), before);

        let unknown_cert = add(
            &model,
            &mut document,
            &json!({
                "destination": {
                    "transport": "udp4",
                    "hostname": "192.0.2.20",
                    "port": "514",
                    "certificate": "not-a-cert",
                    "description": "bad cert"
                }
            }),
        );
        assert_eq!(unknown_cert["result"], "failed");
        assert!(
            validation_text(&unknown_cert["validations"]["destination.certificate"])
                .contains("valid certificate"),
            "{unknown_cert}"
        );
        assert_eq!(document.to_xml().unwrap(), before);

        let bad_set = set(
            &model,
            &mut document,
            KEPT,
            &json!({"destination": {"port": "70000"}}),
        );
        assert_eq!(bad_set["result"], "failed");
        assert!(bad_set["validations"].get("destination.port").is_some());
        assert_eq!(document.to_xml().unwrap(), before);

        let listed = search(&model, &document);
        assert_eq!(listed["current"], 1);
        assert_eq!(listed["total"], 1);
        assert_eq!(listed["rowCount"], 1);
        assert_eq!(listed["rows"][0]["uuid"], KEPT);
        assert_eq!(listed["rows"][0]["hostname"], "192.0.2.1");
        assert!(!document.to_xml().unwrap().contains("rejected"));
        assert!(!document.to_xml().unwrap().contains("not a host"));
    }

    #[test]
    fn valid_destination_round_trips_and_deletes() {
        let model = model();
        let mut document = document();
        let added = add(
            &model,
            &mut document,
            &json!({
                "destination": {
                    "enabled": "1",
                    "transport": "udp4",
                    "hostname": "192.0.2.10",
                    "port": 514,
                    "level": ["err", "notice"],
                    "facility": "local0",
                    "rfc5424": "1",
                    "description": "lab collector"
                }
            }),
        );
        assert_eq!(added["result"], "saved", "{added}");
        let uuid = added["uuid"].as_str().unwrap().to_string();
        assert!(is_uuid(&uuid));

        let listed = search(&model, &document);
        assert_eq!(listed["current"], 1);
        assert_eq!(listed["total"], 2);
        assert_eq!(listed["rowCount"], 2);
        let row = listed["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["uuid"] == uuid)
            .unwrap();
        assert_eq!(row["hostname"], "192.0.2.10");
        assert_eq!(row["transport"], "udp4");
        assert_eq!(row["port"], "514");
        assert_eq!(row["level"], "err,notice");
        assert_eq!(row["facility"], "local0");
        assert_eq!(row["rfc5424"], "1");
        assert_eq!(row["description"], "lab collector");
        assert_eq!(row["enabled"], "1");

        let updated = set(
            &model,
            &mut document,
            &uuid,
            &json!({"destination": {"description": "lab two"}}),
        );
        assert_eq!(updated["result"], "saved", "{updated}");
        assert_eq!(updated["uuid"], uuid);
        let listed = search(&model, &document);
        let row = listed["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["uuid"] == uuid)
            .unwrap();
        assert_eq!(row["description"], "lab two");
        assert_eq!(row["hostname"], "192.0.2.10");
        assert_eq!(row["port"], "514");

        let saved = document.to_xml().unwrap();
        let rejected = set(
            &model,
            &mut document,
            &uuid,
            &json!({"destination": {"port": "70000"}}),
        );
        assert_eq!(rejected["result"], "failed");
        assert!(rejected["validations"].get("destination.port").is_some());
        assert_eq!(document.to_xml().unwrap(), saved);

        let tls = add(
            &model,
            &mut document,
            &json!({
                "destination": {
                    "transport": "tls4",
                    "hostname": "logs.example.com",
                    "port": "6514",
                    "certificate": "logcert",
                    "description": "tls sink"
                }
            }),
        );
        assert_eq!(tls["result"], "saved", "{tls}");
        let tls_uuid = tls["uuid"].as_str().unwrap();
        let listed = search(&model, &document);
        let tls_row = listed["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["uuid"] == tls_uuid)
            .unwrap();
        assert_eq!(tls_row["certificate"], "logcert");
        assert_eq!(tls_row["transport"], "tls4");

        let removed = del(&model, &mut document, &format!("{uuid},{tls_uuid}"));
        assert_eq!(removed["result"], "deleted");
        let listed = search(&model, &document);
        assert_eq!(listed["total"], 1);
        assert_eq!(listed["rows"][0]["uuid"], KEPT);
        assert_eq!(listed["rows"][0]["description"], "kept");
        let xml = document.to_xml().unwrap();
        assert!(!xml.contains("192.0.2.10"));
        assert!(!xml.contains("logs.example.com"));
        assert!(xml.contains("192.0.2.1"));
        assert!(xml.contains("<hostname>OPNsense</hostname>"));

        let missing = del(&model, &mut document, &uuid);
        assert_eq!(missing["result"], "failed");
        assert!(missing["errorMessage"]
            .as_str()
            .unwrap()
            .contains("not found"));
        assert_eq!(search(&model, &document)["total"], 1);

        let removed_kept = del(&model, &mut document, KEPT);
        assert_eq!(removed_kept["result"], "deleted");
        let listed = search(&model, &document);
        assert_eq!(listed["total"], 0);
        assert_eq!(listed["rowCount"], 0);
        assert_eq!(listed["current"], 1);
        assert!(listed["rows"].as_array().unwrap().is_empty());
        assert!(document
            .to_xml()
            .unwrap()
            .contains("<hostname>OPNsense</hostname>"));
    }

    #[test]
    fn render_lists_enabled_destinations() {
        let model = model();
        let mut document = document();
        let added = add(
            &model,
            &mut document,
            &json!({
                "destination": {
                    "enabled": "1",
                    "transport": "udp4",
                    "hostname": "192.0.2.10",
                    "port": "514",
                    "description": "lab collector"
                }
            }),
        );
        assert_eq!(added["result"], "saved", "{added}");
        let text = render(&model, &document);
        assert!(text.contains("192.0.2.10"), "{text}");
        assert!(text.contains("port(514)"), "{text}");
        assert!(text.starts_with("# syslog\n"), "{text}");
        assert!(document.to_xml().unwrap().contains("<hostname>OPNsense</hostname>"));
    }

    #[test]
    fn program_name_is_refused_and_get_toggle_round_trip() {
        let model = model();
        let mut document = document();
        let before = document.to_xml().unwrap();
        let rejected = add(
            &model,
            &mut document,
            &json!({
                "destination": {
                    "enabled": "1",
                    "transport": "udp4",
                    "hostname": "192.0.2.10",
                    "port": "514",
                    "program": "not-an-app",
                    "description": "bad program"
                }
            }),
        );
        assert_eq!(rejected["result"], "failed", "{rejected}");
        assert!(
            rejected["validations"]["destination.program"]
                .as_str()
                .unwrap_or("")
                .contains("applications"),
            "{rejected}"
        );
        assert_eq!(document.to_xml().unwrap(), before);

        let saved = add(
            &model,
            &mut document,
            &json!({
                "destination": {
                    "enabled": "1",
                    "transport": "udp4",
                    "hostname": "192.0.2.20",
                    "port": "514",
                    "program": "filterlog",
                    "description": "filter"
                }
            }),
        );
        assert_eq!(saved["result"], "saved", "{saved}");
        let uuid = saved["uuid"].as_str().unwrap();
        let got = get(&model, &document, Some(uuid));
        assert_eq!(got["destination"]["hostname"], "192.0.2.20");
        assert_eq!(got["destination"]["program"], "filterlog");
        let toggled = toggle(&model, &mut document, uuid, Some("0"));
        assert_eq!(toggled["result"], "saved", "{toggled}");
        assert_eq!(get(&model, &document, Some(uuid))["destination"]["enabled"], "0");
    }
}
