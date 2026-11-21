//! The interfaces.inc functions, `$config`'s array view and `serialize()`, against
//! tools/goldens/interfaces_inc.php's recording over lab.in.xml with the seeded interface
//! sections (crates/ferrowall-api/testdata/legacy/interfaces_lab.xml) in place.

use std::path::Path;

use ferrowall_model::interfaces_inc::{
    config_section, convert_friendly_interface_to_friendly_descr,
    get_configured_interface_with_descr, get_interface_list, get_real_interface,
    get_real_interfaces, interface_dhcpv6_id, interface_get_wireless_base,
    interface_parent_devices, interface_ppps_capable, interface_sync_wireless_clones,
    is_ipaddr_configured, legacy_config_get_interfaces, link_interface_to_track6,
    set_config_section,
};
use ferrowall_model::{serialize, unserialize, Document, Node};
use serde_json::{json, Value};

fn golden() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/goldens/interfaces_inc.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// lab.in.xml with interfaces_lab.xml's sections in place of its own, as
/// tools/goldens/interfaces_inc.sh puts them together.
fn lab() -> Document {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |path: &Path| Document::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut doc = read(&manifest.join("testdata/xml/lab.in.xml"));
    let seeded = read(&manifest.join("../ferrowall-api/testdata/legacy/interfaces_lab.xml"));
    for section in seeded.root.elements() {
        let at = doc.root.children.iter().position(
            |node| matches!(node, Node::Element(element) if element.name == section.name),
        );
        let node = Node::Element(section.clone());
        match at {
            Some(at) => doc.root.children[at] = node,
            None => doc.root.children.push(node),
        }
    }
    doc
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

#[test]
fn config_arrays_read_as_php_reads_them() {
    let doc = lab();
    for (section, expected) in golden()["arrays"].as_object().unwrap() {
        let found = config_section(&doc, section);
        let expected = if expected.is_null() {
            json!({})
        } else {
            expected.clone()
        };
        assert_eq!(found.to_string(), expected.to_string(), "{section}");
    }
}

/// One recorded call through its Rust twin, compared with PHP's answer.
fn check(doc: &Document, golden: &Value, call: &Value) {
    let details = &golden["ifconfig"];
    let wlan: Vec<String> = golden["wlan"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|radio| text(radio).to_string())
        .collect();
    let args = &call["args"];
    let found = match text(&call["fn"]) {
        "get_real_interface" if args[1] == "both" => {
            json!(get_real_interfaces(doc, text(&args[0])))
        }
        "get_real_interface" => json!(get_real_interface(doc, text(&args[0]), text(&args[1]))),
        "interface_ppps_capable" => json!(interface_ppps_capable(&args[0], &args[1])),
        "interface_dhcpv6_id" => json!(interface_dhcpv6_id(doc, text(&args[0]))),
        "link_interface_to_track6" => json!(link_interface_to_track6(doc, text(&args[0]))),
        "convert_friendly_interface_to_friendly_descr" => {
            json!(convert_friendly_interface_to_friendly_descr(
                doc,
                text(&args[0])
            ))
        }
        "interface_get_wireless_base" => json!(interface_get_wireless_base(text(&args[0]))),
        "legacy_config_get_interfaces" => {
            let virtual_ = args[0].get("virtual").and_then(Value::as_bool);
            json!(legacy_config_get_interfaces(doc, virtual_))
        }
        "get_configured_interface_with_descr" => json!(get_configured_interface_with_descr(doc)),
        "interface_parent_devices" => json!(interface_parent_devices(doc, text(&args[0]))),
        "get_interface_list" => json!(get_interface_list(details, &wlan)),
        "is_ipaddr_configured" => {
            json!(is_ipaddr_configured(
                doc,
                details,
                text(&args[0]),
                text(&args[1])
            ))
        }
        other => panic!("no Rust twin for {other}"),
    };
    // PHP's empty array encodes as [], an empty Map as {}.
    let expected = match &call["result"] {
        Value::Array(items) if items.is_empty() && found.is_object() => json!({}),
        other => other.clone(),
    };
    // As text: serde_json's maps compare equal in any order, and PHP's order is the answer.
    assert_eq!(
        found.to_string(),
        expected.to_string(),
        "{}({})",
        call["fn"],
        args
    );
}

#[test]
fn interfaces_inc_matches_php() {
    let doc = lab();
    let golden = golden();
    let calls = golden["calls"].as_array().unwrap();
    for call in calls {
        check(&doc, &golden, call);
    }
    assert_eq!(calls.len(), 79);
}

#[test]
fn interfaces_the_lab_lacks_answer_as_php_answers() {
    let golden = golden();
    let mut checked = 0;
    for variant in golden["variants"].as_array().unwrap() {
        let mut doc = lab();
        set_config_section(&mut doc, "interfaces", &variant["interfaces"]);
        for call in variant["calls"].as_array().unwrap() {
            check(&doc, &golden, call);
            checked += 1;
        }
    }
    assert_eq!(checked, 17);
}

#[test]
fn wireless_clones_sync_as_php_syncs_them() {
    for case in golden()["sync"].as_array().unwrap() {
        let mut doc = lab();
        let before = &case["before"];
        set_config_section(&mut doc, "interfaces", &before["interfaces"]);
        set_config_section(&mut doc, "wireless", &before["wireless"]);
        let mut ifcfg = before["ifcfg"].clone();
        interface_sync_wireless_clones(&mut doc, &mut ifcfg, case["sync_changes"] == true);
        let after = &case["after"];
        assert_eq!(
            ifcfg.to_string(),
            after["ifcfg"].to_string(),
            "{}: ifcfg",
            case["name"]
        );
        assert_eq!(
            config_section(&doc, "interfaces").to_string(),
            after["interfaces"].to_string(),
            "{}",
            case["name"]
        );
        assert_eq!(
            config_section(&doc, "wireless").to_string(),
            after["wireless"].to_string(),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn the_pending_apply_file_round_trips_with_php() {
    for case in golden()["serialize"].as_array().unwrap() {
        let serialized = text(&case["serialized"]);
        assert_eq!(serialize(&case["value"]), serialized);
        let back = unserialize(serialized).expect("PHP's serialize() reads back");
        assert_eq!(serialize(&back), serialized);
    }
}
