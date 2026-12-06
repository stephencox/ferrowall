//! Reporting: NetFlow (`Diagnostics/Api/NetflowController.php`), against the stock API's
//! answers recorded on the NetFlow lab (`diagnostics_netflow_`: whether capture is on, the
//! settings read and saved with their validation, reconfigure with capture on vtnet2, the
//! status and cache statistics before and after, the reset); what reconfigure asks configd
//! and how status reads configd's line.

use std::path::PathBuf;

use crate::lab::{lab_with, live_numbers, replay_masked, sign_in, Lab, ROOT_PASSWORD};

/// The lab's config with the model crate's `netflow_lab.xml` sections, as `netflow_seed.sh
/// lab` puts them on the VM (opt2 in `<interfaces>`, `<Netflow>` in `<OPNsense>`), and the
/// configd actions the recordings leave to the test answered as configd answers a script
/// action.
pub(crate) fn with_netflow_lab(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    let sections = ferrowall_model::Document::parse(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/xml/netflow_lab.xml"),
        )
        .unwrap(),
    )
    .unwrap();
    for parent in sections.root.elements() {
        for section in parent.elements() {
            let home = config.document.find_or_create(&parent.name);
            let node = ferrowall_model::Node::Element(section.clone());
            match home.children.iter_mut().find(
                |existing| matches!(existing, ferrowall_model::Node::Element(e) if e.name == section.name),
            ) {
                Some(slot) => *slot = node,
                None => home.children.push(node),
            }
        }
    }
    std::fs::write(&path, config.document.to_xml()).unwrap();
    for event in [
        "netflow stop",
        "template reload OPNsense/Netflow",
        "netflow start",
        "netflow collect status",
        "netflow collect start",
        "netflow collect stop",
        "netflow aggregate restart",
        "netflow aggregate stop",
    ] {
        lab.configd.answer(event, "OK\n");
    }
    // A script action's OK, as PHP's Backend gets it (the recorded reset shows two).
    lab.configd.answer("netflow flush", "OK\n\n");
}

#[tokio::test]
async fn netflow_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_netflow_lab(&lab);
    let cases = |name: &str| name.starts_with("diagnostics_netflow_");
    assert_eq!(replay_masked(&lab, cases, live_numbers).await, 21);
}

async fn send(lab: &Lab, method: &str, path: &str) -> String {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let body = if method == "POST" { "{}" } else { "" };
    crate::lab::send(&lab.router, method, path, &headers, body)
        .await
        .body
}

/// The lab's NetFlow settings with local collection `on` or off.
fn collecting(lab: &Lab, on: bool) {
    let path = lab.dir.path().join("config.xml");
    let config = std::fs::read_to_string(&path).unwrap();
    let wanted = if on { "1" } else { "0" };
    let config = config.replacen(
        "<collect>\n        <enable>0</enable>",
        &format!("<collect>\n        <enable>{wanted}</enable>"),
        1,
    );
    std::fs::write(&path, config).unwrap();
}

const RECONFIGURE: &str = "/api/diagnostics/netflow/reconfigure";

#[tokio::test]
async fn reconfigure_runs_configd_as_php_does() {
    let lab = lab_with(&[]);
    collecting(&lab, true);
    for event in [
        "netflow stop",
        "template reload OPNsense/Netflow",
        "netflow start",
        "netflow collect start",
        "netflow aggregate restart",
    ] {
        lab.configd.answer(event, "OK\n");
    }
    lab.configd
        .answer("netflow collect status", "flowd is not running.\n");
    assert_eq!(send(&lab, "POST", RECONFIGURE).await, r#"{"status":"ok"}"#);
    let netflow: Vec<String> = lab
        .configd
        .sent()
        .into_iter()
        .filter(|event| {
            ["netflow", "template"].contains(&event.split(' ').next().unwrap_or_default())
        })
        .collect();
    assert_eq!(
        netflow,
        [
            "netflow stop",
            "template reload OPNsense/Netflow",
            "netflow start",
            "netflow collect status",
            "netflow collect start",
            "netflow aggregate restart"
        ]
    );

    let lab = lab_with(&[]);
    collecting(&lab, true);
    lab.configd
        .answer("netflow collect status", "flowd is running as pid 9.\n");
    send(&lab, "POST", RECONFIGURE).await;
    assert!(!lab
        .configd
        .sent()
        .contains(&"netflow collect start".to_string()));

    let lab = lab_with(&[]);
    collecting(&lab, false);
    send(&lab, "POST", RECONFIGURE).await;
    let sent = lab.configd.sent();
    assert!(sent.contains(&"netflow collect stop".to_string()));
    assert!(sent.contains(&"netflow aggregate stop".to_string()));
    assert_eq!(
        send(&lab, "GET", RECONFIGURE).await,
        r#"{"status":"error"}"#
    );
}

#[tokio::test]
async fn status_reads_the_count_after_the_colon() {
    let lab = lab_with(&[]);
    lab.configd
        .answer("netflow status", "netflow is active (flows : 12)\n");
    assert_eq!(
        send(&lab, "GET", "/api/diagnostics/netflow/status").await,
        r#"{"status":"active","collectors":"12"}"#
    );
    lab.configd
        .answer("netflow status", "netflow is not active\n");
    assert_eq!(
        send(&lab, "GET", "/api/diagnostics/netflow/status").await,
        r#"{"status":"inactive"}"#
    );
}
