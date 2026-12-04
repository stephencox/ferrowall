//! The Unbound model over the Unbound lab, against what OPNsense's own model did over the
//! same config (`tools/goldens/unbound_rules.php`): its nodes and content, each host's
//! aliases as AliasReflector loads them, and per case (`unbound_rules.cases.json`) the
//! aliases a host's set adds and deletes and every message `performValidation()` gives.

mod common;
mod difference;
mod unbound_lab;

use common::{golden, testdata, RecordedConfigd};
use difference::first_difference;
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::unbound::UNBOUND;
use ferrowall_model::{Backend, Context, Error, InstalledModels, Model, ModelDefinition};
use serde_json::{json, Value};
use unbound_lab::unbound_lab;

/// configd as the lab's box answered: `service list` as recorded with the facts, the rest
/// from the recorded actions.
#[derive(Debug)]
struct LabConfigd {
    service_list: String,
}

impl Backend for LabConfigd {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        if action == "service list" {
            return Ok(self.service_list.clone());
        }
        RecordedConfigd.configd_run(action)
    }
}

fn with_model<T>(backend: &dyn Backend, run: impl FnOnce(Model, &Context) -> T) -> T {
    let lab = unbound_lab();
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: &lab,
        system: &system,
        backend,
        models: &models,
        catalog: Catalog::english(),
    };
    let definition = ModelDefinition::load(&testdata("models"), UNBOUND).unwrap();
    let model = Model::load(&definition, &ctx).unwrap();
    run(model, &ctx)
}

fn lab_configd() -> LabConfigd {
    LabConfigd {
        service_list: golden("unbound_rules.json")["service_list"]
            .as_str()
            .unwrap()
            .to_string(),
    }
}

#[test]
fn unbound_loads_the_lab_as_php_does() {
    let recorded = golden("unbound_rules.json");
    with_model(&lab_configd(), |model, ctx| {
        for (part, actual) in [
            ("nodes", model.get_nodes(ctx)),
            ("content", model.get_node_content(ctx)),
        ] {
            let difference = first_difference(&actual, &recorded[part], "");
            assert!(
                difference.is_none(),
                "{part}{}",
                difference.unwrap_or_default()
            );
        }
    });
}

/// Each host's uuid by its host name.
fn host_uuid(model: &Model, hostname: &str) -> Option<String> {
    model
        .get_node_by_reference("hosts.host")?
        .items()
        .find(|(_, node)| node.child("hostname").unwrap().value() == hostname)
        .map(|(uuid, _)| uuid.to_string())
}

/// One case of `unbound_rules.cases.json`, as `validate_case()` runs it.
fn run_case(case: &Value, model: &mut Model, ctx: &Context) -> Value {
    let names: Vec<(String, String)> = model
        .get_node_by_reference("hosts.host")
        .unwrap()
        .items()
        .map(|(uuid, node)| {
            (
                uuid.to_string(),
                node.child("hostname").unwrap().value().to_string(),
            )
        })
        .collect();
    let known: Vec<String> = model
        .get_node_by_reference("aliases.alias")
        .unwrap()
        .items()
        .map(|(uuid, _)| uuid.to_string())
        .collect();
    let mut mask = None;
    let mut node_ref = None;
    if let Some(values) = case.get("model") {
        model.set_nodes(values).unwrap();
    } else {
        let reference = if case.get("blocklist").is_some() || case["host"] == "new" {
            let path = if case.get("blocklist").is_some() {
                "dnsbl.blocklist"
            } else {
                "hosts.host"
            };
            let item = model
                .get_node_by_reference_mut(path)
                .unwrap()
                .add(None)
                .unwrap();
            let uuid = item.attribute("uuid").unwrap().to_string();
            mask = Some(uuid.clone());
            format!("{path}.{uuid}")
        } else {
            let uuid = host_uuid(model, case["host"].as_str().unwrap()).unwrap();
            format!("hosts.host.{uuid}")
        };
        model
            .get_node_by_reference_mut(&reference)
            .unwrap()
            .set_nodes(&case["set"])
            .unwrap();
        model.reflect(&reference);
        node_ref = Some(reference);
    }
    let full = case["full"].as_bool().unwrap_or(false);
    let alias_uuid = regex_free_alias_mask(&known);
    let messages: Vec<Value> = model
        .perform_validation(ctx, full)
        .into_iter()
        .map(|message| {
            let field = match &mask {
                Some(uuid) => message.field.replace(uuid, "{new}"),
                None => message.field,
            };
            json!([alias_uuid(&field), message.message])
        })
        .collect();
    let name_of = |uuid: &str| -> String {
        if mask.as_deref() == Some(uuid) {
            return "{new}".into();
        }
        names
            .iter()
            .find(|(known, _)| known == uuid)
            .map_or_else(|| uuid.to_string(), |(_, name)| name.clone())
    };
    let aliases: Vec<Value> = model
        .get_node_by_reference("aliases.alias")
        .unwrap()
        .items()
        .map(|(_, alias)| {
            let value = |tag: &str| alias.child(tag).unwrap().value().to_string();
            json!([
                name_of(&value("host")),
                value("hostname"),
                value("domain"),
                value("enabled"),
                value("description")
            ])
        })
        .collect();
    let mut result = json!({"name": case["name"], "messages": messages, "aliases": aliases});
    if let Some(reference) = node_ref {
        if let Some(field) = model.get_node_by_reference(&format!("{reference}.aliases")) {
            result["host_aliases"] = json!(field.value());
        }
    }
    result
}

/// `aliases.alias.<uuid>` of an alias the lab didn't have, written `aliases.alias.{alias}`.
fn regex_free_alias_mask(known: &[String]) -> impl Fn(&str) -> String + '_ {
    move |field: &str| {
        let Some(rest) = field.strip_prefix("aliases.alias.") else {
            return field.to_string();
        };
        match rest.get(..36) {
            Some(uuid) if !known.iter().any(|k| k == uuid) => {
                format!("aliases.alias.{{alias}}{}", &rest[36..])
            }
            _ => field.to_string(),
        }
    }
}

#[test]
fn aliases_are_reflected_as_php_does() {
    let cases = golden("unbound_rules.cases.json");
    let recorded = golden("unbound_rules.validate.json");
    let backend = lab_configd();
    let mut checked = 0;
    for (case, expected) in cases
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded.as_array().unwrap())
    {
        let actual = with_model(&backend, |mut model, ctx| run_case(case, &mut model, ctx));
        assert_eq!(actual, *expected, "{}", case["name"]);
        checked += 1;
    }
    assert_eq!(checked, 25);
}

/// Faked `service list` answers, which the lab can't give: a faulty `dns_ports` is skipped,
/// a port another service names is refused, and no answer refuses nothing.
#[test]
fn unbound_validation_matches_php() {
    let set_port = |answer: &str, port: &str| -> Vec<String> {
        let backend = LabConfigd {
            service_list: answer.to_string(),
        };
        with_model(&backend, |mut model, ctx| {
            model
                .set_nodes(&json!({"general": {"port": port}}))
                .unwrap();
            model
                .perform_validation(ctx, false)
                .into_iter()
                .map(|message| format!("{}: {}", message.field, message.message))
                .collect()
        })
    };
    let dnsmasq = r#"[{"name":"dnsmasq","description":"Dnsmasq DNS/DHCP","dns_ports":["5353"]}]"#;
    assert_eq!(
        set_port(dnsmasq, "5353"),
        ["general.port: Dnsmasq DNS/DHCP is currently using this port."]
    );
    let faulty = r#"[{"name":"x","description":"X","dns_ports":"5353"},{"name":"unbound","description":"Unbound","dns_ports":["5353"]}]"#;
    assert!(set_port(faulty, "5353").is_empty());
    assert!(set_port("", "5353").is_empty());
    assert!(set_port(r#"{"status":"failed"}"#, "5353").is_empty());
    let numeric = r#"[{"name":"other","description":"Other","dns_ports":[5353]}]"#;
    assert_eq!(set_port(numeric, "5353").len(), 1);
}
