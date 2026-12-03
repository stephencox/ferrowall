//! Interfaces: Devices: Bridge, GIF, GRE, Loopback, TAP and VXLAN (their
//! `Interfaces/Api/*SettingsController.php`), against the stock API's sequences recorded on
//! the throwaway VM (`interfaces_bridge_`, `_gif_`, `_gre_`, `_loopback_`, `_tap_`, `_vxlan_`), each
//! from the lab's own items. A bridge needs an assigned member, and an "in use" device an
//! interface on it: the recordings' guest steps assign them, and the tests do the same.

use std::os::unix::fs::PermissionsExt;

use crate::interfaces::{assign, stored};
use crate::lab::{lab_with, replay_with_guests, send, sign_in, Lab, ROOT_PASSWORD};

const BRIDGE0: &str = "e07226df-8ef5-4300-b510-b98257895ef3";
const GIF0: &str = "a9abbb9e-d62e-4f4c-bded-e0ef169a1940";
const GRE0: &str = "45dbed2f-5bc9-4b8e-963e-e5fbfa582946";

fn device_lab() -> Lab {
    let lab = lab_with(&[]);
    for kind in ["loopback", "tap", "vxlan"] {
        // As configd answered the VM's reconfigure (PHP answers it in lower case).
        lab.configd
            .answer(&format!("interface {kind} configure"), "OK");
    }
    lab
}

/// The guest steps of every device sequence.
fn guest(lab: &Lab, name: &str) {
    match name {
        "interfaces_bridge_setup" => assign(lab, "opt1", "vtnet1", "LABOPT"),
        "interfaces_bridge_in_use_setup" => assign(lab, "opt2", "bridge1", "LABBRIDGE"),
        "interfaces_gif_in_use_setup" => assign(lab, "opt1", "gif0", "LABGIF"),
        "interfaces_gre_in_use_setup" => assign(lab, "opt1", "gre0", "LABGRE"),
        other => panic!("no guest step {other}"),
    }
}

async fn sequence(lab: &Lab, kind: &str) -> usize {
    let prefix = format!("interfaces_{kind}_");
    replay_with_guests(
        lab,
        |name| name.starts_with(&prefix),
        |name| guest(lab, name),
    )
    .await
}

#[tokio::test]
async fn each_device_controller_answers_like_php_in_sequence() {
    for (kind, cases) in [
        ("bridge", 12),
        ("gif", 15),
        ("gre", 15),
        ("loopback", 10),
        ("tap", 11),
        ("vxlan", 12),
    ] {
        let lab = device_lab();
        assert_eq!(sequence(&lab, kind).await, cases, "{kind}");
    }
}

/// Where a GIF or GRE tunnel may start: "Manual address", then the interfaces, the CARP
/// VIPs and the IP aliases (the lab's), as LinkAddressField's groups list them.
#[tokio::test]
async fn the_tunnel_start_options_match_php() {
    for kind in ["gif", "gre"] {
        let lab = device_lab();
        let only = format!("interfaces_{kind}_if_options");
        let checked = replay_with_guests(&lab, |name| name == only, |_| {}).await;
        assert_eq!(checked, 1, "{kind}");
    }
}

/// Review Focus 1: a bridge or tunnel assigned as an interface stays.
#[tokio::test]
async fn a_bridge_or_tunnel_in_use_is_not_deleted() {
    for (kind, section, tag, kept) in [
        ("bridge", "bridges", "bridged", None),
        ("gif", "gifs", "gif", Some(GIF0)),
        ("gre", "gres", "gre", Some(GRE0)),
    ] {
        let lab = device_lab();
        sequence(&lab, kind).await;
        let left: Vec<String> = stored(&lab, section, tag, "descr")
            .into_iter()
            .map(|(uuid, _)| uuid)
            .collect();
        match kept {
            Some(uuid) => assert!(left.iter().any(|found| found == uuid), "{kind}: {left:?}"),
            // The lab's bridge0 was deleted; the second one, now assigned, stays.
            None => assert!(left.len() == 1 && left[0] != BRIDGE0, "{kind}: {left:?}"),
        }
    }
}

/// Each GIF or GRE save leaves its device in `/tmp/.<kind>.todo` (0750), as `stashUpdate()`
/// does: the add, the set (its name kept whatever was posted), and both of the delete.
#[tokio::test]
async fn each_tunnel_save_is_stashed_for_reconfigure() {
    for kind in ["gif", "gre"] {
        let lab = device_lab();
        sequence(&lab, kind).await;
        let todo = lab.dir.path().join(format!("tmp/.{kind}.todo"));
        let expected = format!("{kind}1\n{kind}2\n{kind}1\n{kind}1\n{kind}2\n");
        assert_eq!(std::fs::read_to_string(&todo).unwrap(), expected, "{kind}");
        let mode = std::fs::metadata(&todo).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o750, "{kind}");
    }
}

/// 26.7.10 queues only the tunnels a delete found: a uuid that matches none (here beside the
/// lab's own) adds no empty line to `/tmp/.<kind>.todo`.
#[tokio::test]
async fn a_delete_stashes_only_the_tunnels_it_found() {
    for (kind, uuid, device) in [("gif", GIF0, "gif0"), ("gre", GRE0, "gre0")] {
        let lab = device_lab();
        let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
        let missing = "00000000-0000-4000-8000-000000000000";
        let answer = send(
            &lab.router,
            "POST",
            &format!("/api/interfaces/{kind}_settings/del_item/{uuid},{missing}"),
            &[
                ("cookie", format!("ferrowall_session={session}")),
                ("x-csrftoken", token),
                ("content-type", "application/json".into()),
            ],
            "{}",
        )
        .await;
        assert_eq!(answer.status, 200, "{kind}: {}", answer.body);
        let todo = lab.dir.path().join(format!("tmp/.{kind}.todo"));
        assert_eq!(
            std::fs::read_to_string(&todo).unwrap(),
            format!("{device}\n"),
            "{kind}"
        );
    }
}
