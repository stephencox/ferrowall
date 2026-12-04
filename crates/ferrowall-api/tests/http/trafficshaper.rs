//! Firewall: Shaper (`TrafficShaper/Api/SettingsController.php` and `ServiceController.php`),
//! against the stock API's sequence recorded on the throwaway VM (`trafficshaper_`): two pipes
//! at 1000 Mbit/s, a queue on one, a rule for source 192.0.2.0/24 on LAN, their edits,
//! toggles, searches, the deletes the queue and rule refuse, the CSV round trip, reconfigure
//! and the statistics. `flushreload` (it flushes ipfw) never ran on the VM: the fake
//! configd answers it here.

use serde_json::{json, Value};

use crate::lab::{lab_with, replay_with_guests, send, sign_in, Lab, ROOT_PASSWORD};

/// The lab, configd reloading the shaper and ipfw as the VM did.
fn lab() -> Lab {
    let lab = lab_with(&[]);
    lab.configd.answer("shaper reload", "OK\n");
    lab.configd.answer("ipfw reload", "OK\n");
    lab
}

async fn post(lab: &Lab, path: &str) -> Value {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        &format!("/api/trafficshaper/{path}"),
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        "{}",
    )
    .await;
    serde_json::from_str(&answer.body).unwrap_or(Value::Null)
}

/// What configd was sent, but the option lists the models read as they load.
fn sent(lab: &Lab) -> Vec<String> {
    lab.configd
        .sent()
        .into_iter()
        .filter(|event| {
            ["template", "shaper", "ipfw"]
                .iter()
                .any(|start| event.starts_with(start))
        })
        .collect()
}

/// The uuid of the lab's one shaper rule, as config.xml holds it.
fn rule_uuid(lab: &Lab) -> String {
    let config = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    let shaper = &config[config.find("<TrafficShaper").unwrap()..];
    let rules = &shaper[shaper.find("<rules>").unwrap()..];
    let at = rules.find("<rule uuid=\"").unwrap() + "<rule uuid=\"".len();
    rules[at..at + 36].to_string()
}

#[tokio::test]
async fn the_shaper_answers_like_php_in_sequence() {
    let lab = lab();
    // configd's statistics name the rule by its uuid, masked in the recording: the rule
    // made here is put in its place (the `trafficshaper_stats_rule` step).
    let recorded: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("testdata/http/trafficshaper_stats_answer.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let stats = recorded["body"].as_str().unwrap().to_string();
    let checked = replay_with_guests(
        &lab,
        |name| name.starts_with("trafficshaper_"),
        |_| {
            lab.configd
                .answer("shaper stats", &stats.replace("<uuid>", &rule_uuid(&lab)));
        },
    )
    .await;
    assert_eq!(checked, 45);
}

#[tokio::test]
async fn a_failed_shaper_reload_reports_its_step() {
    let lab = lab_with(&[]);
    lab.configd.answer("shaper reload", "ERR\n");
    assert_eq!(
        post(&lab, "service/reconfigure").await,
        json!({"status": "error reloading shaper (ERR)"})
    );
    // The templates are written first; ipfw isn't reloaded after the shaper failed.
    assert_eq!(
        sent(&lab),
        [
            "template reload OPNsense/Shaper",
            "template reload OPNsense/IPFW",
            "shaper reload"
        ]
    );
    lab.configd.answer("shaper reload", "OK\n");
    lab.configd.answer("ipfw reload", " ERR \n");
    assert_eq!(
        post(&lab, "service/reconfigure").await,
        json!({"status": "error reloading ipfw (ERR)"})
    );
}

#[tokio::test]
async fn flushreload_flushes_then_reloads_and_answers_the_last_step() {
    let lab = lab();
    lab.configd.answer("ipfw flush", "flushed\n");
    lab.configd.answer("ipfw reload", "OK, reloaded\n");
    assert_eq!(
        post(&lab, "service/flushreload").await,
        json!({"status": "OK, reloaded"})
    );
    assert_eq!(sent(&lab), ["ipfw flush", "shaper reload", "ipfw reload"]);
}
