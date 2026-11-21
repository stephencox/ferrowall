//! Interfaces: Diagnostics: ARP Table, NDP Table and Netstat (`Diagnostics/Api/
//! InterfaceController.php`). The tables against the stock API's sequence recorded on the
//! throwaway VM (`diagnostics_neighbors_`); the statistics against what the controller made
//! of configd's answers captured once (`tools/goldens/interface_stats.sh`), which a test can
//! give ferrowall too: they change from one moment to the next.

use serde_json::Value;

use crate::lab::{lab_with, recording, replay_masked, send, sign_in, testdata, Lab, ROOT_PASSWORD};

/// The seconds left before an ARP entry expires, which run down between configd's recorded
/// answer and the stock GUI's own call.
fn expiry(text: &str) -> String {
    regex::Regex::new(r#""expires":[0-9]+"#)
        .unwrap()
        .replace_all(text, r#""expires":<s>"#)
        .into_owned()
}

fn neighbor_lab() -> Lab {
    let lab = lab_with(&[]);
    let flushed = recording("diagnostics_neighbors_flush")["body"]
        .as_str()
        .unwrap()
        .to_string();
    // configd's answer, which the stock page passes on as it is.
    lab.configd.answer("interface flush arp", &flushed);
    lab
}

#[tokio::test]
async fn the_arp_and_ndp_searches_answer_like_php() {
    let lab = neighbor_lab();
    let checked = replay_masked(
        &lab,
        |name| name.starts_with("diagnostics_neighbors_"),
        expiry,
    )
    .await;
    assert_eq!(checked, 8);
}

#[tokio::test]
async fn flushing_arp_runs_configd_only_on_post() {
    let lab = neighbor_lab();
    replay_masked(
        &lab,
        |name| name.starts_with("diagnostics_neighbors_"),
        expiry,
    )
    .await;
    let flushed = lab
        .configd
        .sent()
        .iter()
        .filter(|sent| sent.as_str() == "interface flush arp")
        .count();
    assert_eq!(flushed, 1);
}

/// Each statistics action, given the captured answers, answers what the controller made of
/// them: the keys, their order and the values.
#[tokio::test]
async fn each_netstat_tab_answers_like_php() {
    let recorded: Value = serde_json::from_str(
        &std::fs::read_to_string(testdata("diagnostics/interface_stats.json")).unwrap(),
    )
    .unwrap();
    let lab = lab_with(&[]);
    for (action, answer) in recorded["answers"].as_object().unwrap() {
        lab.configd.answer(action, answer.as_str().unwrap());
    }
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    for (action, php) in recorded["outputs"].as_object().unwrap() {
        // getSocketStatistics is /api/diagnostics/interface/get_socket_statistics
        let snake: String = action
            .chars()
            .flat_map(|c| {
                if c.is_ascii_uppercase() {
                    vec!['_', c.to_ascii_lowercase()]
                } else {
                    vec![c]
                }
            })
            .collect();
        let answer = send(
            &lab.router,
            "GET",
            &format!("/api/diagnostics/interface/{snake}"),
            &[("cookie", format!("ferrowall_session={session}"))],
            "",
        )
        .await;
        let ours: Value = serde_json::from_str(&answer.body).unwrap();
        // What api.php sends a session client: the action's JSON with `&`, `<` and `>` escaped.
        let sent = php
            .as_str()
            .unwrap()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let php: Value = serde_json::from_str(&sent).unwrap();
        assert_eq!(
            serde_json::to_string(&ours).unwrap(),
            serde_json::to_string(&php).unwrap(),
            "{action}"
        );
    }
}
