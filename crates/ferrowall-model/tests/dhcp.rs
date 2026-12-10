//! The DHCP models over the DHCP lab, against what OPNsense's own models did over the same
//! config (`tools/goldens/dhcp_rules.php`): each model's nodes and content, and per case
//! (`dhcp_rules.cases.json`) every message its `performValidation()` gives.

mod common;
mod dhcp_lab;
mod difference;

use common::{golden, testdata, RecordedConfigd};
use dhcp_lab::dhcp_lab;
use difference::first_difference;
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::{
    Backend, Context, Document, Error, InstalledModels, Model, ModelDefinition, Node,
};
use serde_json::{json, Value};

/// configd as the lab's box answered: `service list` and `interface list ifconfig` as
/// recorded with the facts.
#[derive(Debug)]
struct LabConfigd {
    service_list: String,
    ifconfig: String,
}

impl Backend for LabConfigd {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        match action {
            "service list" => Ok(self.service_list.clone()),
            "interface list ifconfig" => Ok(self.ifconfig.clone()),
            _ => RecordedConfigd.configd_run(action),
        }
    }
}

/// `interface list ifconfig` as the recorder's box answered, decoded as KeaDhcpv4 decodes it.
fn ifconfig() -> Value {
    serde_json::from_str(facts()["interface_list_ifconfig"].as_str().unwrap()).unwrap()
}

fn facts() -> Value {
    golden("dhcp_rules.json")
}

fn with_model<T>(lab: &Document, class: &str, run: impl FnOnce(Model, &Context) -> T) -> T {
    let backend = LabConfigd {
        service_list: facts()["service_list"].as_str().unwrap().to_string(),
        ifconfig: facts()["interface_list_ifconfig"]
            .as_str()
            .unwrap()
            .to_string(),
    };
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: lab,
        system: &system,
        backend: &backend,
        models: &models,
        catalog: Catalog::english(),
    };
    let definition = ModelDefinition::load(&testdata("models"), class).unwrap();
    let model = Model::load(&definition, &ctx).unwrap();
    run(model, &ctx)
}

/// The models `facts` loaded, each against the recording (those PHP loads that ferrowall
/// ports so far).
fn loads_as_php_does(classes: &[&str]) {
    let lab = dhcp_lab();
    let recorded = facts();
    for class in classes {
        with_model(&lab, class, |model, ctx| {
            for (part, actual) in [
                ("nodes", model.get_nodes(ctx)),
                ("content", model.get_node_content(ctx)),
            ] {
                let difference = first_difference(&actual, &recorded[*class][part], "");
                assert!(
                    difference.is_none(),
                    "{class} {part}{}",
                    difference.unwrap_or_default()
                );
            }
        });
    }
}

#[test]
fn the_relay_radvd_and_kea_agents_load_the_lab_as_php_does() {
    loads_as_php_does(&[
        r"OPNsense\Radvd\Radvd",
        r"OPNsense\DHCRelay\DHCRelay",
        r"OPNsense\Kea\KeaCtrlAgent",
        r"OPNsense\Kea\KeaDdns",
    ]);
}

/// The case's `virtualip` and `sections` in place of the lab's own root sections.
fn with_sections(lab: &mut Document, sections: &[&str]) {
    for xml in sections {
        let section = Document::parse(xml).unwrap().root;
        lab.root
            .children
            .retain(|node| !matches!(node, Node::Element(e) if e.name == section.name));
        lab.root.children.push(Node::Element(section));
    }
}

/// One step of a case, as `apply_step()` runs it: the new item's uuid when it adds one.
fn apply_step(model: &mut Model, ctx: &Context, class: &str, step: &Value) -> Option<String> {
    if let Some(values) = step.get("set_model") {
        // KeaDhcpv4::setNodes() autocollects first.
        if class == ferrowall_model::kea::DHCPV4 {
            ferrowall_model::kea::autocollect(model, &ifconfig(), ctx.document);
        }
        model.set_nodes(values).unwrap();
        return None;
    }
    let (reference, added) = if let Some(path) = step["add"].as_str() {
        let item = model
            .get_node_by_reference_mut(path)
            .unwrap()
            .add(None)
            .unwrap();
        let uuid = item.attribute("uuid").unwrap().to_string();
        (format!("{path}.{uuid}"), Some(uuid))
    } else {
        let path = step["item"].as_str().unwrap();
        let (field, wanted) = (step["match"].as_str().unwrap(), &step["value"]);
        let uuid = model
            .get_node_by_reference(path)
            .unwrap()
            .items()
            .find(|(_, item)| {
                item.child(field)
                    .is_some_and(|f| json!(f.value()) == *wanted)
            })
            .map(|(uuid, _)| uuid.to_string())
            .unwrap();
        (format!("{path}.{uuid}"), None)
    };
    model
        .get_node_by_reference_mut(&reference)
        .unwrap()
        .set_nodes(&step["set"])
        .unwrap();
    model.reflect(&reference);
    added
}

/// One case of `dhcp_rules.cases.json`, as `validate_case()` runs it.
fn run_case(case: &Value) -> Value {
    let mut lab = dhcp_lab();
    let mut sections: Vec<&str> = case["virtualip"].as_str().into_iter().collect();
    sections.extend(
        case["sections"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str),
    );
    with_sections(&mut lab, &sections);
    let class = case["model"].as_str().unwrap();
    with_model(&lab, class, |mut model, ctx| {
        let steps = match case.get("steps") {
            Some(Value::Array(steps)) => steps.clone(),
            _ => vec![case.clone()],
        };
        let mut masks: Vec<(String, String)> = Vec::new();
        for step in &steps {
            if let Some(uuid) = apply_step(&mut model, ctx, class, step) {
                let mask = match masks.len() {
                    0 => "{new}".to_string(),
                    n => format!("{{new{n}}}"),
                };
                masks.push((uuid, mask));
            }
        }
        let full = case["full"].as_bool().unwrap_or(false);
        let messages: Vec<Value> = model
            .perform_validation(ctx, full)
            .into_iter()
            .map(|message| {
                let field = masks.iter().fold(message.field, |field, (uuid, mask)| {
                    field.replace(uuid, mask)
                });
                json!([field, message.message])
            })
            .collect();
        json!({"name": case["name"], "messages": messages})
    })
}

/// The recorded cases whose model is one of `classes`; how many ran.
fn validation_matches_php(classes: &[&str]) -> usize {
    let cases = golden("dhcp_rules.cases.json");
    let recorded = golden("dhcp_rules.validate.json");
    let mut checked = 0;
    for (case, expected) in cases
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded.as_array().unwrap())
    {
        if !classes.contains(&case["model"].as_str().unwrap()) {
            continue;
        }
        assert_eq!(run_case(case), *expected, "{}", case["name"]);
        checked += 1;
    }
    checked
}

#[test]
fn radvd_and_dhcrelay_validation_matches_php() {
    assert_eq!(
        validation_matches_php(&[r"OPNsense\Radvd\Radvd", r"OPNsense\DHCRelay\DHCRelay"]),
        18
    );
}

#[test]
fn kea_loads_the_lab_as_php_does() {
    loads_as_php_does(&[ferrowall_model::kea::DHCPV4, ferrowall_model::kea::DHCPV6]);
}

#[test]
fn kea_validation_matches_php() {
    assert_eq!(
        validation_matches_php(&[ferrowall_model::kea::DHCPV4, ferrowall_model::kea::DHCPV6]),
        32
    );
}

#[test]
fn autocollect_fills_a_subnets_options_as_php_does() {
    let lab = dhcp_lab();
    with_model(&lab, ferrowall_model::kea::DHCPV4, |mut model, ctx| {
        ferrowall_model::kea::autocollect(&mut model, &ifconfig(), ctx.document);
        model.set_nodes(&json!([])).unwrap();
        let difference =
            first_difference(&model.get_node_content(ctx), &facts()["autocollect"], "");
        assert!(difference.is_none(), "{}", difference.unwrap_or_default());
    });
}

#[test]
fn dnsmasq_loads_the_lab_as_php_does() {
    loads_as_php_does(&[ferrowall_model::dnsmasq::CLASS]);
}

#[test]
fn dnsmasq_validation_matches_php() {
    assert_eq!(
        validation_matches_php(&[ferrowall_model::dnsmasq::CLASS]),
        30
    );
}

/// configd's `service list` with a service whose `dns_ports` isn't a list (logged and
/// skipped, as PHP does) before one using the port.
#[derive(Debug)]
struct FaultyServices;

impl Backend for FaultyServices {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        if action == "service list" {
            return Ok(r#"[{"name":"odd","description":"Odd","dns_ports":"53053"},{"name":"dnsmasq","description":"Dnsmasq DNS/DHCP","dns_ports":["53053"]},{"name":"other","description":"Other DNS","dns_ports":["53053"]}]"#.into());
        }
        RecordedConfigd.configd_run(action)
    }
}

#[test]
fn a_faulty_dns_ports_entry_is_skipped() {
    let lab = dhcp_lab();
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: &lab,
        system: &system,
        backend: &FaultyServices,
        models: &models,
        catalog: Catalog::english(),
    };
    let definition =
        ModelDefinition::load(&testdata("models"), ferrowall_model::dnsmasq::CLASS).unwrap();
    let model = Model::load(&definition, &ctx).unwrap();
    let messages: Vec<(String, String)> = model
        .perform_validation(&ctx, true)
        .into_iter()
        .map(|message| (message.field, message.message))
        .collect();
    assert_eq!(
        messages,
        [(
            "port".to_string(),
            "Other DNS is currently using this port.".to_string()
        )]
    );
}
