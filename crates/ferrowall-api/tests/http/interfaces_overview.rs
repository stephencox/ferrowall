//! Interfaces: Overview (`Interfaces/Api/OverviewController.php`), against the stock API's
//! answers recorded on the throwaway VM (`interfaces_overview_`) with configd's answers at
//! the same points: the devices listed and searched, one in detail, the export, an
//! interface reloaded, and one whose device is gone.

use crate::interfaces::assign;
use crate::lab::{lab_with, replay_guided, Lab};

/// The counters and the uptime, which moved between configd's recorded answer and the
/// stock GUI's own call a moment later.
fn counters(text: &str) -> String {
    let statistics = regex::Regex::new(r#""statistics":\{[^{}]*\}"#).unwrap();
    let value = regex::Regex::new(r#""value":(?:"[0-9]+"|[0-9]+)"#).unwrap();
    let uptime =
        regex::Regex::new(r#"("uptime at attach or stat reset":\{"value":)"[^"]*""#).unwrap();
    let text = statistics.replace_all(text, r#""statistics":{}"#);
    let text = value.replace_all(&text, r#""value":"<n>""#);
    uptime.replace_all(&text, r#"$1"<t>""#).into_owned()
}

fn guest(lab: &Lab, name: &str) {
    match name {
        "interfaces_overview_assign" => assign(lab, "opt1", "vtnet1", "LABOPT"),
        "interfaces_overview_missing_setup" => assign(lab, "opt9", "vtnet9", "GONE"),
        other => panic!("no guest step {other}"),
    }
}

/// The routers the box's gif and gre configure left in /tmp (`ifctl -i <dev> -4 -rd -a
/// <endpoint>`) for the tunnels earlier runs on the same box made, which the recorded
/// ifconfig answer lists: each tunnel's IPv4 endpoint as `<dev>_router`.
fn tunnel_routers(lab: &Lab) {
    let recorded = crate::lab::recording("interfaces_overview_ifconfig");
    let ifconfig: serde_json::Value =
        serde_json::from_str(recorded["body"].as_str().unwrap()).unwrap();
    let tmp = lab.dir.path().join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    for (device, details) in ifconfig.as_object().unwrap() {
        let endpoint = details["ipv4"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|address| address["tunnel"] == true)
            .and_then(|address| address["endpoint"].as_str());
        if let Some(endpoint) = endpoint {
            std::fs::write(
                tmp.join(format!("{device}_router")),
                format!("{endpoint}\n"),
            )
            .unwrap();
        }
    }
}

async fn overview(lab: &Lab, wanted: impl Fn(&str) -> bool) -> usize {
    tunnel_routers(lab);
    // configd's answer as the stock reload passed it on, its socket's own line ends kept.
    lab.configd.answer("interface reconfigure 'opt1'", "OK\n\n");
    replay_guided(lab, wanted, counters, |name| guest(lab, name)).await
}

#[tokio::test]
async fn the_overview_answers_like_php() {
    let lab = lab_with(&[]);
    let checked = overview(&lab, |name| name.starts_with("interfaces_overview_")).await;
    assert_eq!(checked, 11);
}

/// Review Focus 5: an interface whose device ifconfig doesn't report isn't listed, and a
/// device no interface is assigned to shows as unassigned.
#[tokio::test]
async fn an_interface_missing_from_ifconfig_shows_as_php_shows_it() {
    let lab = lab_with(&[]);
    overview(&lab, |name| name.starts_with("interfaces_overview_")).await;
    let recorded = crate::lab::recording("interfaces_overview_info_missing");
    let body = recorded["body"].as_str().unwrap();
    assert!(!body.contains("vtnet9") && !body.contains("GONE"));
    assert!(body.contains(r#""device":"vtnet2""#) && body.contains("Unassigned Interface"));
}

/// The export is the detailed list, `json_encode()`d, as `text/html` without attachment
/// headers, as the stock GUI sends it.
#[tokio::test]
async fn the_export_is_what_php_exports() {
    let lab = lab_with(&[]);
    let until_export = |name: &str| {
        name.starts_with("interfaces_overview_")
            && [
                "interfaces_overview_ifconfig",
                "interfaces_overview_routes",
                "interfaces_overview_address",
                "interfaces_overview_stats",
                "interfaces_overview_export",
            ]
            .contains(&name)
    };
    assert_eq!(overview(&lab, until_export).await, 1);
    let recorded = crate::lab::recording("interfaces_overview_export");
    assert_eq!(recorded["content_type"], "text/html; charset=UTF-8");
}

/// A device's MAC address shows its vendor from `interface list macdb`, by its first three
/// octets (the QEMU NICs of the VM have none listed, so vtnet0's address is moved to a listed
/// prefix here, as `getInterfaceAction()` reads it).
#[tokio::test]
async fn a_mac_address_is_shown_with_its_vendor() {
    let lab = lab_with(&[]);
    let macdb: serde_json::Value = serde_json::from_str(
        crate::lab::recording("interfaces_overview_macdb")["body"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let (prefix, vendor) = macdb.as_object().unwrap().iter().next().unwrap();
    let mac = format!(
        "{}:{}:{}:00:00:01",
        &prefix[0..2],
        &prefix[2..4],
        &prefix[4..6]
    )
    .to_ascii_lowercase();
    let ifconfig = crate::lab::recording("interfaces_overview_ifconfig_lan")["body"]
        .as_str()
        .unwrap()
        .replace("52:54:00:12:34:56", &mac);
    lab.configd
        .answer("interface list ifconfig 'vtnet0'", ifconfig.trim_end());
    for (case, action) in [
        (
            "interfaces_overview_stats_lan",
            "interface list stats 'vtnet0'",
        ),
        ("interfaces_overview_macdb", "interface list macdb"),
        (
            "interfaces_overview_routes",
            "interface routes list -n json",
        ),
        ("interfaces_overview_address", "interface address"),
    ] {
        let body = crate::lab::recording(case)["body"]
            .as_str()
            .unwrap()
            .to_string();
        lab.configd.answer(action, body.trim_end());
    }
    let (session, _) = crate::lab::sign_in(&lab.router, "root", crate::lab::ROOT_PASSWORD).await;
    let answer = crate::lab::send(
        &lab.router,
        "GET",
        "/api/interfaces/overview/get_interface/vtnet0",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    let found: serde_json::Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(
        found["message"]["macaddr"]["value"],
        format!("{mac} - {}", vendor.as_str().unwrap())
    );
}

/// The devices, the routes and the addresses are asked together.
#[tokio::test]
async fn the_devices_routes_and_addresses_are_asked_together() {
    let lab = lab_with(&[]);
    overview(&lab, |name| {
        [
            "interfaces_overview_ifconfig",
            "interfaces_overview_routes",
            "interfaces_overview_address",
        ]
        .contains(&name)
    })
    .await;
    crate::lab::replay_together(&lab, "interfaces_overview_info", counters).await;
}
