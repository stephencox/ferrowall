//! Interfaces: Devices: LAGG (`Interfaces/Api/LaggSettingsController.php`), against the stock
//! API's sequence recorded on the throwaway VM (`interfaces_lagg_`), which starts from the
//! lab's `lagg0` of vtnet2: a LAGG refused, added, set (its device name kept), reconfigured
//! and deleted; then `lagg0`, carrying a VLAN, refused.

use std::os::unix::fs::PermissionsExt;

use crate::lab::{lab_with, replay, Lab};

const LAGG0: &str = "a2193195-0ae7-4667-b1ed-066e7b09cf83";

fn before_in_use(name: &str) -> bool {
    name.starts_with("interfaces_lagg_") && !name.starts_with("interfaces_lagg_in_use_")
}

/// The guest step `interfaces_lagg_in_use_setup`: a VLAN on `lagg0`.
fn vlan_on_lagg0(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    config.lock().unwrap();
    let vlans = config.document.root.child_mut("vlans").unwrap();
    let vlan = vlans.append_element("vlan");
    vlan.set_attr("uuid", "0c6a2f5e-3d1b-4c8e-9f70-1a2b3c4d5e6f");
    for (tag, text) in [
        ("if", "lagg0"),
        ("tag", "70"),
        ("pcp", "0"),
        ("proto", ""),
        ("descr", "On the LAGG"),
        ("vlanif", "vlan03"),
    ] {
        vlan.append_element(tag).set_text(text);
    }
    config.save(&ferrowall_model::Revision::default()).unwrap();
}

fn laggs(lab: &Lab) -> Vec<String> {
    let doc = ferrowall_model::Config::open(&lab.dir.path().join("config.xml"))
        .unwrap()
        .document;
    doc.root
        .child("laggs")
        .map(|laggs| {
            laggs
                .children_named("lagg")
                .map(|lagg| lagg.attr("uuid").unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn the_lagg_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    assert_eq!(replay(&lab, before_in_use).await, 13);
    vlan_on_lagg0(&lab);
    assert_eq!(
        replay(&lab, |name| name == "interfaces_lagg_in_use_del").await,
        1
    );
}

/// Review Focus 1: a LAGG carrying a VLAN stays.
#[tokio::test]
async fn a_lagg_in_use_is_not_deleted() {
    let lab = lab_with(&[]);
    vlan_on_lagg0(&lab);
    replay(&lab, |name| name == "interfaces_lagg_in_use_del").await;
    assert_eq!(laggs(&lab), [LAGG0]);
}

/// Each save leaves its device in `/tmp/.lagg.todo` (one per line, mode 0750) for
/// reconfigure, as `stashUpdate()` does.
#[tokio::test]
async fn each_save_stashes_the_device_for_reconfigure() {
    let lab = lab_with(&[]);
    replay(&lab, before_in_use).await;
    let todo = lab.dir.path().join("tmp/.lagg.todo");
    assert_eq!(
        std::fs::read_to_string(&todo).unwrap(),
        "lagg1\nlagg1\nlagg1\n"
    );
    let mode = std::fs::metadata(&todo).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o750);
}
