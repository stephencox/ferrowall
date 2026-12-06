//! Reporting: Insight (`Diagnostics/Api/NetworkinsightController.php`), against the stock
//! API's answers recorded on the NetFlow lab (`diagnostics_networkinsight_`): the interface
//! names, protocols and services, the aggregators, the interface and port time series by
//! measure (daily: get_timeseries.py pads every sample up to now), the top ports, sources,
//! totals and details with their filters (as typed: a space, a quote, a comma), the export,
//! and a user without the privilege. configd's answer before each call is PHP's own.

use crate::diagnostics_netflow::with_netflow_lab;
use crate::lab::{lab_with, replay, sign_in, Lab, ROOT_PASSWORD};

const T0: i64 = 1767225600;
const T1: i64 = 1767232800;
const DETAILS: &str = "service_port,protocol,if,src_addr,dst_addr";

#[tokio::test]
async fn insight_answers_like_php() {
    let lab = lab_with(&[]);
    with_netflow_lab(&lab);
    let cases = |name: &str| name.starts_with("diagnostics_networkinsight_");
    assert_eq!(replay(&lab, cases).await, 21);
}

async fn get(lab: &Lab, path: &str) -> String {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
    ];
    crate::lab::send(&lab.router, "GET", path, &headers, "")
        .await
        .body
}

fn details(query: &str) -> String {
    format!("/api/diagnostics/networkinsight/top/FlowSourceAddrDetails/{T0}/{T1}/{DETAILS}/octets/100/?{query}")
}

#[tokio::test]
async fn top_filters_reach_configd_as_php_sends_them() {
    let lab = lab_with(&[]);
    get(
        &lab,
        &details("filter_field=if,dst_addr&filter_value=vtnet2,192.0.2.80"),
    )
    .await;
    get(&lab, &details("")).await;
    // A field without its value keeps the comma before it (`$data_filter .= ','`).
    get(
        &lab,
        &details("filter_field=if,dst_addr&filter_value=vtnet2"),
    )
    .await;
    let sent = lab.configd.sent();
    let top = |filter: &str| {
        format!(
            "netflow aggregate top FlowSourceAddrDetails {T0} {T1} {DETAILS} octets {filter} 100"
        )
    };
    for filter in ["'if=vtnet2,dst_addr=192.0.2.80'", "''", "'if=vtnet2,'"] {
        assert!(sent.contains(&top(filter)), "{filter} not in {sent:?}");
    }
}

#[tokio::test]
async fn the_path_is_sanitized_as_php_sanitizes_it() {
    let lab = lab_with(&[]);
    get(
        &lab,
        "/api/diagnostics/networkinsight/top/Flow-Totals/12abc/0/if/a'b/5x/",
    )
    .await;
    assert!(lab
        .configd
        .sent()
        .contains(&"netflow aggregate top FlowTotals 12 0 if a&#039;b '' 5".to_string()));
}

#[tokio::test]
async fn port_labels_read_services_and_protocols() {
    let lab = lab_with(&[]);
    let event =
        format!("netflow aggregate top FlowDstPortTotals {T0} {T1} dst_port,protocol octets '' 25");
    lab.configd.answer(
        &event,
        r#"[{"dst_port": 443, "protocol": 6, "last_seen": 1767226200}, {"dst_port": 65000, "protocol": 6}, {"dst_port": 65001}, {"src_addr": "192.0.2.1"}]"#,
    );
    let answer: serde_json::Value = serde_json::from_str(
        &get(
            &lab,
            &format!("/api/diagnostics/networkinsight/top/FlowDstPortTotals/{T0}/{T1}/dst_port,protocol/octets/25/"),
        )
        .await,
    )
    .unwrap();
    assert_eq!(answer[0]["label"], "https (tcp)");
    assert_eq!(answer[0]["last_seen_str"], "2026-01-01 00:10:00");
    assert_eq!(answer[1]["label"], "65000 (tcp)");
    assert_eq!(answer[1]["last_seen_str"], "");
    assert_eq!(answer[2]["label"], "65001");
    // A record without a port is passed on as it is.
    assert_eq!(answer[3], serde_json::json!({"src_addr": "192.0.2.1"}));
}
