//! Interfaces: Wireless (26.7.10's `Interfaces/Api/WirelessSettingsController.php` over
//! `OPNsense\Interfaces\Wlan`), against the stock API's sequence recorded on the throwaway
//! VM with the wtap radios wtap0 and wtap1 (`interfaces_wireless_`): the clone names it
//! picks, its use_common and radio checks, and a clone assigned to an interface kept.

use crate::lab::{lab_with, replay_with_guests, Lab};

/// The golden lab with the radios as `sysctl net.wlan.devices` listed them on the VM.
fn with_wireless_lab() -> Lab {
    let lab = lab_with(&[]);
    lab.configd.answer(
        "interface list wlan-adapters",
        r#"{"wtap1":"wtap1","wtap0":"wtap0"}"#,
    );
    lab.configd.answer("interface wlan configure", "OK");
    lab
}

/// `interfaces_wireless_in_use_setup`: an interface on the first clone, without a
/// description (the refusal then names it by its key).
fn guest(lab: &Lab, name: &str) {
    assert_eq!(
        name, "interfaces_wireless_in_use_setup",
        "no guest step {name}"
    );
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    config.lock().unwrap();
    let interfaces = config.document.root.child_mut("interfaces").unwrap();
    interfaces
        .append_element("opt1")
        .append_element("if")
        .set_text("wtap0_wlan1");
    config.save(&ferrowall_model::Revision::default()).unwrap();
}

#[tokio::test]
async fn the_wireless_controller_answers_like_php_in_sequence() {
    let lab = with_wireless_lab();
    let checked = replay_with_guests(
        &lab,
        |name| name.starts_with("interfaces_wireless_"),
        |name| guest(&lab, name),
    )
    .await;
    assert_eq!(checked, 19);
}
