//! Interfaces: Devices: VLAN (`Interfaces/Api/VlanSettingsController.php`), against the
//! stock API's sequence recorded on the throwaway VM (`interfaces_vlan_`), which starts from
//! the lab's VLANs (`vlan01` on vtnet1 and `qinq01` on it): VLANs and a QinQ added, renamed
//! and deleted; then, with `vlan01` assigned as an interface, what an assigned VLAN refuses.

use serde_json::json;

use crate::interfaces::assign;
use crate::lab::{lab_with, replay, send, sign_in, Lab, ROOT_PASSWORD};

const VLAN01: &str = "456aacd6-a89b-442e-80e2-9bac3746ee38";

/// The lab, configd answering the reconfigure as it did on the VM (`OK`, which PHP answers
/// in lower case).
fn vlan_lab() -> Lab {
    let lab = lab_with(&[]);
    lab.configd.answer("interface vlan configure", "OK");
    lab
}

fn unassigned(name: &str) -> bool {
    name.starts_with("interfaces_vlan_") && !name.starts_with("interfaces_vlan_assigned_")
}

/// The VLANs as stored, each `vlanif` with its uuid.
fn stored(lab: &Lab) -> Vec<(String, String)> {
    let doc = ferrowall_model::Config::open(&lab.dir.path().join("config.xml"))
        .unwrap()
        .document;
    doc.root
        .child("vlans")
        .map(|vlans| {
            vlans
                .children_named("vlan")
                .map(|vlan| {
                    let text = |name: &str| vlan.child(name).map(|e| e.text()).unwrap_or_default();
                    (
                        vlan.attr("uuid").unwrap_or_default().to_string(),
                        text("vlanif"),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `/tmp/.vlans.removed`, which reconfigure_vlans.php reads.
fn removed(lab: &Lab) -> String {
    std::fs::read_to_string(lab.dir.path().join("tmp/.vlans.removed")).unwrap_or_default()
}

#[tokio::test]
async fn the_vlan_controller_answers_like_php_in_sequence() {
    let lab = vlan_lab();
    assert_eq!(replay(&lab, unassigned).await, 18);
    assign(&lab, "opt1", "vlan01", "LABVLAN");
    let assigned = |name: &str| name.starts_with("interfaces_vlan_assigned_");
    assert_eq!(replay(&lab, assigned).await, 6);
}

#[tokio::test]
async fn a_new_vlan_is_named_as_php_names_it() {
    let lab = vlan_lab();
    let until_qinq = |name: &str| {
        unassigned(name)
            && [
                "interfaces_vlan_ifconfig",
                "interfaces_vlan_add",
                "interfaces_vlan_add_named",
                "interfaces_vlan_add_qinq",
            ]
            .contains(&name)
    };
    replay(&lab, until_qinq).await;
    let names: Vec<String> = stored(&lab).into_iter().map(|(_, name)| name).collect();
    // vlan01 and qinq01 were the lab's: the next of each prefix, and a name given kept.
    assert_eq!(names, ["vlan01", "qinq01", "vlan02", "vlan0.40", "qinq02"]);

    // A legacy name stays as long as it matches its parent and tag.
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    config.lock().unwrap();
    let vlans = config.document.root.child_mut("vlans").unwrap();
    let legacy = vlans.append_element("vlan");
    legacy.set_attr("uuid", "7d0a8a3e-0f1e-4b9c-8a6d-2f3e4a5b6c7d");
    for (tag, text) in [
        ("if", "vtnet2"),
        ("tag", "11"),
        ("pcp", "0"),
        ("vlanif", "vtnet2_vlan11"),
    ] {
        legacy.append_element(tag).set_text(text);
    }
    config.save(&ferrowall_model::Revision::default()).unwrap();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let saved = send(
        &lab.router,
        "POST",
        "/api/interfaces/vlan_settings/set_item/7d0a8a3e-0f1e-4b9c-8a6d-2f3e4a5b6c7d",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        &json!({"vlan": {"if": "vtnet2", "tag": "11", "pcp": "3", "descr": "Legacy", "vlanif": ""}})
            .to_string(),
    )
    .await;
    assert_eq!(saved.body, r#"{"result":"saved"}"#);
    assert!(stored(&lab).iter().any(|(_, name)| name == "vtnet2_vlan11"));
}

/// Review Focus 1: an assigned VLAN, or one carrying a QinQ, is neither renamed nor deleted,
/// and nothing is left for reconfigure.
#[tokio::test]
async fn a_vlan_in_use_is_not_deleted_or_retagged() {
    let lab = vlan_lab();
    replay(&lab, unassigned).await;
    assign(&lab, "opt1", "vlan01", "LABVLAN");
    let (before, left) = (stored(&lab), removed(&lab));
    let refused = |name: &str| {
        [
            "interfaces_vlan_assigned_rename",
            "interfaces_vlan_assigned_del_parent",
        ]
        .contains(&name)
    };
    replay(&lab, refused).await;
    assert_eq!((stored(&lab), removed(&lab)), (before, left.clone()));

    // With its QinQ gone, the assigned VLAN still keeps its name and stays.
    replay(&lab, |name| name == "interfaces_vlan_assigned_del_qinq").await;
    let before = stored(&lab);
    assert!(before
        .iter()
        .any(|(uuid, name)| uuid == VLAN01 && name == "vlan01"));
    let assigned = |name: &str| {
        [
            "interfaces_vlan_assigned_rename_alone",
            "interfaces_vlan_assigned_del",
        ]
        .contains(&name)
    };
    replay(&lab, assigned).await;
    assert_eq!(stored(&lab), before);
    assert_eq!(removed(&lab), format!("{left}qinq01\n"));
}

/// A renamed or deleted VLAN's old device goes to `/tmp/.vlans.removed`, one per line, for
/// reconfigure to destroy.
#[tokio::test]
async fn each_removed_device_is_left_for_reconfigure() {
    let lab = vlan_lab();
    replay(&lab, unassigned).await;
    assert_eq!(removed(&lab), "qinq02\nvlan02\nvlan09\nvlan0.40\n");
    assert_eq!(
        lab.configd
            .sent()
            .iter()
            .filter(|sent| sent.as_str() == "interface vlan configure")
            .count(),
        1,
        "the POST only"
    );
}

/// 26.7.10: each device controller's reconfigure registers the interfaces after configuring
/// (`runInterfaceRegistration()`).
#[tokio::test]
async fn a_reconfigure_registers_the_interfaces_after_it() {
    let lab = vlan_lab();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    for kind in ["vlan", "bridge", "gif", "gre", "lagg", "loopback", "vxlan"] {
        let from = lab.configd.sent().len();
        send(
            &lab.router,
            "POST",
            &format!("/api/interfaces/{kind}_settings/reconfigure"),
            &headers,
            &json!({}).to_string(),
        )
        .await;
        let sent = lab.configd.sent()[from..].to_vec();
        assert_eq!(
            sent,
            [
                format!("interface {kind} configure"),
                "interface invoke registration".to_string(),
                "!interface list assign-opts".to_string(),
            ],
            "{kind}"
        );
    }
}
