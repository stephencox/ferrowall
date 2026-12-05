//! Services: Kea DHCP's settings (`Kea/Api/CtrlAgentController.php`, `DdnsController.php`,
//! `Dhcpv4Controller.php`, `Dhcpv6Controller.php`, `ServiceController.php`) against the stock
//! API's sequence recorded on the throwaway VM over the DHCP lab, and the configd calls the
//! service and KeaDhcpv4's `set` send.

use serde_json::json;

use crate::lab::{lab_with, replay, with_dhcp_lab, Lab};
use crate::radvd::post_body;

/// The DHCP lab, configd answering the service's template reload as on the VM.
fn kea_lab() -> Lab {
    let lab = lab_with(&[]);
    with_dhcp_lab(&lab);
    lab.configd.answer("template reload 'OPNsense/Kea'", "OK");
    lab
}

/// Each prefix is its own recorded run (its `{uuidN}` counted from 0), so each is replayed
/// on its own lab.
#[tokio::test]
async fn the_kea_controllers_answer_like_php_in_sequence() {
    let mut checked = Vec::new();
    for prefix in [
        "kea_agent_",
        "kea_ddns_",
        "kea_v4_",
        "kea_v6_",
        "kea_service_",
    ] {
        let lab = kea_lab();
        checked.push(replay(&lab, |name| name.starts_with(prefix)).await);
    }
    assert_eq!(checked, [6, 4, 43, 27, 4]);
}

#[tokio::test]
async fn the_kea_service_sends_phps_configd_calls() {
    let lab = kea_lab();
    lab.configd
        .answer("'kea' status", "kea-dhcp[v4] is running as pid 1.");
    let from = lab.configd.sent().len();
    assert_eq!(
        post_body(&lab, "/api/kea/service/reconfigure", "{}").await,
        json!({"status": "ok"})
    );
    let sent: Vec<String> = lab.configd.sent().into_iter().skip(from).collect();
    assert_eq!(
        sent,
        [
            // KeaDhcpv4's option codes, as the model loads (JsonKeyValueStoreField).
            "kea list dhcp_options",
            // reconfigureForceRestart() is the base's own: true.
            "'kea' stop",
            "template reload 'OPNsense/Kea'",
            "'kea' start",
        ]
    );
}

/// KeaDhcpv4's `setNodes()` asks configd for the interfaces once, before the save, and fills
/// the autocollecting subnet's router, DNS and NTP options with opt1's address.
#[tokio::test]
async fn set_autocollects_before_saving() {
    let lab = kea_lab();
    let ifconfig = crate::lab::recording("kea_v4_ifconfig_answer")["body"]
        .as_str()
        .unwrap()
        .to_string();
    lab.configd.answer("interface list ifconfig", &ifconfig);
    let from = lab.configd.sent().len();
    assert_eq!(
        post_body(
            &lab,
            "/api/kea/dhcpv4/set",
            r#"{"dhcpv4":{"general":{"valid_lifetime":"4100"}}}"#
        )
        .await,
        json!({"result": "saved"})
    );
    let sent: Vec<String> = lab.configd.sent().into_iter().skip(from).collect();
    assert_eq!(
        sent.iter()
            .filter(|action| *action == "interface list ifconfig")
            .count(),
        1
    );
    let config = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    let subnet = &config[config.find("<subnet>192.0.2.0/24</subnet>").unwrap()..];
    let options = &subnet[..subnet.find("</option_data>").unwrap()];
    assert!(
        options.contains("<routers>192.0.2.1</routers>"),
        "{options}"
    );
    assert!(
        options.contains("<domain_name_servers>192.0.2.1</domain_name_servers>"),
        "{options}"
    );
    assert!(
        options.contains("<ntp_servers>192.0.2.1</ntp_servers>"),
        "{options}"
    );
}
