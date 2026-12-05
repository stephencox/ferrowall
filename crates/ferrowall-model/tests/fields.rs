//! Each case in `testdata/goldens/fields.cases.json` was run through OPNsense's own
//! BaseModel by `tools/goldens/fields.php`; the results are in `fields.php.json`. Here the
//! same case runs through ferrowall and every recorded result must match.

mod common;
mod masking;

use std::cmp::Ordering;

use common::{golden, lab_with, testdata, RecordedConfigd};
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::{
    strnatcasecmp, Backend, Context, Document, Element, Error, InstalledModels, Model,
    ModelDefinition,
};
use masking::{canonical, masked};
use serde_json::{json, Value};

/// OPNsense 26.7's German catalog, cut down to the msgids `gettext.php` recorded.
fn german() -> Catalog {
    Catalog::load(&testdata("locale/de_DE/LC_MESSAGES/OPNsense.mo")).unwrap()
}

/// The same flow as `fields.php`'s `record()`.
fn run(case: &Value, catalog: &Catalog) -> Value {
    let items = case["items"].as_str().unwrap();
    let model = format!(
        "<model><mount>//OPNsense/golden</mount><version>1.0.0</version><description>golden</description><items>{items}</items></model>"
    );
    // The throwaway VM recorded these against its own config, which is the lab config, with
    // the case's sections put in as install_document() and install_config() do.
    let mut lab = lab_with(case.get("document"));
    let result = (|| {
        if let Some(config) = case["config"].as_str() {
            let section = Document::parse(&format!("<golden>{config}</golden>"))?.root;
            *lab.find_or_create("OPNsense/golden") = section;
        }
        let system = SystemFiles::at(&testdata("system"));
        // A case's further one-off models go, with this one, in a models directory of their
        // own, as fields.php writes them.
        let extra = extra_models(case, &model);
        let models = InstalledModels::new(
            extra
                .as_ref()
                .map_or_else(|| testdata("models"), |dir| dir.path().to_path_buf()),
        );
        let ctx = Context {
            document: &lab,
            system: &system,
            backend: &RecordedConfigd,
            models: &models,
            catalog,
        };
        let definition = ModelDefinition::parse(r"OPNsense\Golden\Golden", &model, "golden")?;
        let mut model = Model::load(&definition, &ctx)?;
        if let Some(set) = case.get("set") {
            model.set_nodes(set)?;
        }
        let changed: serde_json::Map<String, Value> = model
            .flat_nodes()
            .into_iter()
            .map(|node| (node.state.reference.clone(), Value::Bool(node.is_changed())))
            .collect();
        let messages = |full| {
            model
                .perform_validation(&ctx, full)
                .into_iter()
                .map(|message| json!([message.field, message.message]))
                .collect::<Vec<_>>()
        };
        // fields.php drops the section's version, persisted_at and description.
        let mut section = Element::new("golden");
        model.fields().add_to_xml(&mut section);
        let mut result = json!({
            "nodes": model.get_nodes(&ctx),
            "changed": changed,
            "messages": messages(false),
            "messages_full": messages(true),
            "xml": Document { root: section }.to_xml(),
        });
        if let Some(sort) = case.get("sorted_by") {
            let fields: Vec<&str> = sort["fields"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f.as_str().unwrap())
                .collect();
            let array = model
                .get_node_by_reference(sort["path"].as_str().unwrap())
                .unwrap();
            let descending = sort["descending"].as_bool().unwrap_or(false);
            let order: Vec<Value> = array
                .sorted_by(&fields, descending, &ctx)
                .into_iter()
                .map(|item| json!(item.attribute("uuid")))
                .collect();
            result["sorted"] = Value::Array(order);
        }
        Ok::<Value, ferrowall_model::Error>(result)
    })();
    match result {
        Ok(result) => masked(&result),
        Err(err) => json!({ "error": err.to_string() }),
    }
}

/// The case's `models` and the golden model itself, written where `InstalledModels` finds
/// them; `None` when the case has no further models.
fn extra_models(case: &Value, golden: &str) -> Option<tempfile::TempDir> {
    let extra = case.get("models")?.as_array()?;
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, xml: &str| {
        let at = dir.path().join("OPNsense").join(name);
        std::fs::create_dir_all(&at).unwrap();
        std::fs::write(at.join(format!("{name}.xml")), xml).unwrap();
    };
    write("Golden", golden);
    for model in extra {
        write(
            model["class"].as_str().unwrap(),
            &format!(
                "<model><mount>{}</mount><version>1.0.0</version><description>golden</description><items>{}</items></model>",
                model["mount"].as_str().unwrap(),
                model["items"].as_str().unwrap()
            ),
        );
    }
    Some(dir)
}

fn normalise(mut expected: Value) -> Value {
    if let Some(xml) = expected.get("xml").and_then(Value::as_str) {
        expected["xml"] = Value::String(canonical(xml));
    }
    expected.as_object_mut().unwrap().shift_remove("name");
    expected
}

fn assert_matches_php(prefix: &str) {
    matches_php_in(prefix, "fields.php.json", Catalog::english());
}

/// Every case whose name is `prefix` or starts with `prefix ` (every case for `""`), against
/// `recording`, made in `catalog`'s language.
fn matches_php_in(prefix: &str, recording: &str, catalog: &Catalog) {
    let cases = golden("fields.cases.json");
    let recorded = golden(recording);
    let mut checked = 0;
    for (case, expected) in cases
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded.as_array().unwrap())
    {
        let name = case["name"].as_str().unwrap();
        if !prefix.is_empty() && name != prefix && !name.starts_with(&format!("{prefix} ")) {
            continue;
        }
        assert_eq!(expected["name"], case["name"]);
        let expected = normalise(expected.clone());
        let actual = run(case, catalog);
        assert_eq!(
            serde_json::to_string_pretty(&actual).unwrap(),
            serde_json::to_string_pretty(&expected).unwrap(),
            "{name}"
        );
        checked += 1;
    }
    assert!(checked > 0, "no cases for {prefix}");
}

/// The option labels, blank descriptions and messages gettext() translates in PHP.
#[test]
fn every_field_case_matches_php_in_german() {
    matches_php_in("", "fields.de_DE.php.json", &german());
}

/// `sprintf(gettext("%s is not a valid source IP address or alias."), $value)`: the value
/// goes into the translation, which only works when the msgid is translated first.
#[test]
fn validation_messages_are_translated_before_substitution() {
    matches_php_in("NetworkAliasField", "fields.de_DE.php.json", &german());
    matches_php_in("PortField", "fields.de_DE.php.json", &german());
}

macro_rules! field_matches_php {
    ($($test:ident => $prefix:literal,)*) => {
        $(
            #[test]
            fn $test() {
                assert_matches_php($prefix);
            }
        )*
    };
}

field_matches_php! {
    field_matches_php_for_text_field => "TextField",
    field_matches_php_for_strict_text_field => "StrictTextField",
    field_matches_php_for_description_field => "DescriptionField",
    field_matches_php_for_update_only_text_field => "UpdateOnlyTextField",
    field_matches_php_for_base64_field => "Base64Field",
    field_matches_php_for_boolean_field => "BooleanField",
    field_matches_php_for_integer_field => "IntegerField",
    field_matches_php_for_numeric_field => "NumericField",
    field_matches_php_for_email_field => "EmailField",
    field_matches_php_for_url_field => "UrlField",
    field_matches_php_for_json_field => "JsonField",
    field_matches_php_for_json_audit_field => "JsonAuditField",
    field_matches_php_for_unique_id_field => "UniqueIdField",
    field_matches_php_for_auto_number_field => "AutoNumberField",
    field_matches_php_for_array_field => "ArrayField",
    field_matches_php_for_container_field => "ContainerField",
    field_matches_php_for_option_field => "OptionField",
    field_matches_php_for_csv_list_field => "CSVListField",
    field_matches_php_for_hostname_field => "HostnameField",
    field_matches_php_for_mac_address_field => "MacAddressField",
    field_matches_php_for_network_field => "NetworkField",
    field_matches_php_for_ip_port_field => "IPPortField",
    field_matches_php_for_port_field => "PortField",
    field_matches_php_for_protocol_field => "ProtocolField",
    field_matches_php_for_country_field => "CountryField",
    field_matches_php_for_interface_field => "InterfaceField",
    field_matches_php_for_certificate_field => "CertificateField",
    field_matches_php_for_auth_group_field => "AuthGroupField",
    field_matches_php_for_authentication_server_field => "AuthenticationServerField",
    field_matches_php_for_network_alias_field => "NetworkAliasField",
    field_matches_php_for_virtual_ip_field => "VirtualIPField",
    field_matches_php_for_legacy_link_field => "LegacyLinkField",
    field_matches_php_for_configd_actions_field => "ConfigdActionsField",
    field_matches_php_for_json_key_value_store_field => "JsonKeyValueStoreField",
    field_matches_php_for_model_relation_field => "ModelRelationField",
    field_matches_php_for_tos_field => "TosField",
    field_matches_php_for_schedule_field => "ScheduleField",
    field_matches_php_for_category_field => "CategoryField",
    field_matches_php_for_snat_mode_field => "SNatModeField",
    field_matches_php_for_network_mapped_field => "NetworkMappedField",
    field_matches_php_for_filter_sequence_field => "FilterSequenceField",
    field_matches_php_for_dnat_sequence_field => "DNatSequenceField",
    field_matches_php_for_remote_host_field => "RemoteHostField",
    field_matches_php_for_instance_field => "InstanceField",
    field_matches_php_for_open_vpn_server_field => "OpenVPNServerField",
    field_matches_php_for_ike_address_field => "IKEAddressField",
    field_matches_php_for_ipsec_proposal_field => "IPsecProposalField",
    field_matches_php_for_pools_field => "PoolsField",
    field_matches_php_for_connnection_field => "ConnnectionField",
    field_matches_php_for_spd_field => "SPDField",
    field_matches_php_for_vti_field => "VTIField",
    field_matches_php_for_unbound_interface_field => "UnboundInterfaceField",
    field_matches_php_for_vip_link_local_field => "VipLinkLocalField",
    field_matches_php_for_kea_option_data_field => "KeaOptionDataField",
    field_matches_php_for_kea_pools_field => "KeaPoolsField",
    field_matches_php_for_kea_static_routes_field => "KeaStaticRoutesField",
    field_matches_php_for_kea_classless_static_route_field => "KeaClasslessStaticRouteField",
    field_matches_php_for_dnsmasq_hostname_field => "DnsmasqHostnameField",
    field_matches_php_for_dnsmasq_hostname_field_legacy_xml => "DnsmasqHostnameFieldLegacy",
    field_matches_php_for_origin_field => "OriginField",
    field_matches_php_for_range_address_field => "RangeAddressField",
    field_matches_php_for_domain_ip_field => "DomainIPField",
    field_matches_php_for_domain_ip_field_legacy => "DomainIPFieldLegacy",
    set_nodes_errors_match_php => "setNodes",
    unknown_setters_are_ignored_like_php => "unknown setters are ignored",
}

#[test]
fn strnatcasecmp_matches_php() {
    let pairs = golden("strnatcasecmp.cases.json");
    let recorded = golden("strnatcasecmp.php.json");
    for (pair, expected) in pairs
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded.as_array().unwrap())
    {
        let (a, b) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
        let expected = match expected.as_i64().unwrap() {
            -1 => Ordering::Less,
            0 => Ordering::Equal,
            _ => Ordering::Greater,
        };
        assert_eq!(strnatcasecmp(a, b), expected, "strnatcasecmp({a:?}, {b:?})");
    }
}

#[derive(Debug)]
struct ConfigdDown;

impl Backend for ConfigdDown {
    fn configd_run(&self, _action: &str) -> Result<String, Error> {
        Err(Error::Model("configd: connection refused".into()))
    }
}

#[test]
fn configd_failure_is_an_error_not_an_empty_list() {
    let lab = lab_with(None);
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: &lab,
        system: &system,
        backend: &ConfigdDown,
        models: &models,
        catalog: ferrowall_model::gettext::Catalog::english(),
    };
    let model = "<model><mount>//OPNsense/golden</mount><items>\
        <f type=\"JsonKeyValueStoreField\"><ConfigdPopulateAct>system list shells</ConfigdPopulateAct></f>\
        </items></model>";
    let definition = ModelDefinition::parse(r"OPNsense\Golden\Golden", model, "golden").unwrap();
    let err = Model::load(&definition, &ctx).unwrap_err();
    assert_eq!(err.to_string(), "configd: connection refused");
}
