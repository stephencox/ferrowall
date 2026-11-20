//! Neighbors: Automatic Discovery (`Hostdiscovery/Api/SettingsController.php`,
//! `ServiceController.php`), against the stock API's sequence recorded on the throwaway VM
//! (`hostdiscovery_`): the settings, the service, and the hosts hostwatch found.

use crate::lab::{lab_with, replay, Lab};

/// The lab, configd answering the reconfigure's template reload and restart as on the VM.
fn discovery_lab() -> Lab {
    let lab = lab_with(&[]);
    lab.configd
        .answer("template reload 'OPNsense/Hostdiscovery'", "OK");
    lab.configd.answer("'hostwatch' restart", "OK");
    lab
}

#[tokio::test]
async fn the_hostdiscovery_service_answers_like_php() {
    let lab = discovery_lab();
    let checked = replay(&lab, |name| name.starts_with("hostdiscovery_")).await;
    assert_eq!(checked, 8);
}

/// Each host's device is named by its interface's description, or its key in capitals,
/// and a device no interface has keeps its name.
#[tokio::test]
async fn the_discovered_hosts_are_named_by_interface_as_php_names_them() {
    let lab = discovery_lab();
    replay(&lab, |name| name.starts_with("hostdiscovery_")).await;
    let found = crate::lab::recording("hostdiscovery_search");
    let body = found["body"].as_str().unwrap();
    assert!(body.contains(r#""interface_name":"LAN""#), "{body}");
    assert!(!body.contains(r#""interface_name":"vtnet0""#));
}
