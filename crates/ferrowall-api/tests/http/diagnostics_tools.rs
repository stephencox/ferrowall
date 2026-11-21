//! Interfaces: Diagnostics: DNS Lookup, Port Probe and Trace Route (`Diagnostics/Api/
//! DnsDiagnosticsController.php`, `PortprobeController.php`, `TracerouteController.php`),
//! against the stock API's answers recorded on the throwaway VM (`diagnostics_tools_`): a
//! query each, and hosts with shell characters refused.

use crate::lab::{lab_with, recording, replay, Lab};

/// Each tool's configd line for the recorded query, as PHP sends it.
const QUERIES: [(&str, &str); 3] = [
    ("diagnostics_tools_dns_set", "dns query '' 'localhost'"),
    (
        "diagnostics_tools_portprobe_set",
        "interface portprobe '127.0.0.1' '22' 'inet' '' '' '0'",
    ),
    (
        "diagnostics_tools_traceroute_set",
        "interface traceroute '127.0.0.1' 'inet' '' 'icmp'",
    ),
];

/// The lab, configd answering each query with what the stock page shows as its response.
fn tools_lab() -> Lab {
    let lab = lab_with(&[]);
    for (case, action) in QUERIES {
        let body: serde_json::Value =
            serde_json::from_str(recording(case)["body"].as_str().unwrap()).unwrap();
        lab.configd.answer(action, &body["response"].to_string());
    }
    lab
}

fn tools(name: &str) -> bool {
    name.starts_with("diagnostics_tools_")
}

#[tokio::test]
async fn each_tool_runs_configd_with_phps_parameters() {
    let lab = tools_lab();
    assert_eq!(replay(&lab, tools).await, 18);
    let sent = lab.configd.sent();
    for (_, action) in QUERIES {
        assert!(
            sent.iter().any(|found| found == action),
            "{action}: {sent:?}"
        );
    }
}

/// Review Focus 3: a host with `;`, `$(…)` or a newline is refused by the model, so no query
/// runs for it; and a parameter reaches configd quoted whole, whatever it holds.
#[tokio::test]
async fn a_host_with_shell_characters_reaches_configd_as_one_parameter() {
    let lab = tools_lab();
    replay(&lab, tools).await;
    let queries = lab
        .configd
        .sent()
        .iter()
        .filter(|sent| {
            sent.starts_with("dns query")
                || sent.starts_with("interface portprobe")
                || sent.starts_with("interface traceroute")
        })
        .count();
    assert_eq!(queries, 3, "only the valid queries ran");
    assert_eq!(
        ferrowall_api::backend::configdp("dns query", &["", "example.org; reboot $(id)\n'x'"]),
        r#"dns query '' 'example.org; reboot $(id)
'\''x'\'''"#
    );
}

#[tokio::test]
async fn an_invalid_host_is_refused_with_phps_message() {
    let lab = tools_lab();
    replay(&lab, |name| name.ends_with("_set_shell")).await;
    let refused = recording("diagnostics_tools_dns_set_shell");
    assert!(refused["body"]
        .as_str()
        .unwrap()
        .contains("Provide a valid hostname or address to query."));
}
