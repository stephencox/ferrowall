//! Interfaces: Wireless: Devices: `www/interfaces_wireless.php` and
//! `www/interfaces_wireless_edit.php` at `/ferrowall/www/`, against the stock pages' saves
//! recorded on the throwaway VM's wtap radios (tools/goldens/legacy.sh `wireless_`).
//!
//! The stock page makes a clone in-process; ferrowall asks the interfaces helper, which
//! answers the device when ifconfig made it and nothing when it didn't
//! (port/test/configure.sh). The fake configd answers so: the device for a case the stock
//! page saved, nothing for one it refused with the clone message.

use serde_json::Value;

use crate::lab::{Lab, ROOT_PASSWORD};
use crate::legacy::{changes, config, form, lab, post, recordings, testdata};

const LIST: &str = "/ferrowall/www/interfaces_wireless.php";
const EDIT: &str = "/ferrowall/www/interfaces_wireless_edit.php";

fn path(case: &Value) -> &'static str {
    if case["page"]
        .as_str()
        .unwrap_or_default()
        .starts_with("interfaces_wireless.php")
    {
        LIST
    } else {
        EDIT
    }
}

/// The first quoted argument of a `ferrowall interfaces <step>` event.
fn device(event: &str) -> Option<String> {
    event.split('\'').nth(1).map(str::to_string)
}

/// The lab of the case, its clones made (or not) as the guest made them.
fn wireless_lab(case: &Value) -> Lab {
    let lab = lab(case);
    let saved = case["status"] == 302;
    lab.configd.handle(move |event| {
        if event.starts_with("ferrowall interfaces clone ") {
            return Some(if saved {
                device(event).unwrap_or_default()
            } else {
                String::new()
            });
        }
        event
            .starts_with("ferrowall interfaces destroy ")
            .then(|| "OK".to_string())
    });
    lab
}

async fn replay(case: &Value) -> (Lab, String, Value) {
    let lab = wireless_lab(case);
    let before = config(&lab);
    let (status, answer) = post(
        &lab,
        path(case),
        "root",
        ROOT_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    assert_eq!(status, 200);
    (lab, before, answer)
}

fn sent(lab: &Lab, step: &str) -> Vec<String> {
    let prefix = format!("ferrowall interfaces {step} ");
    lab.configd
        .sent()
        .into_iter()
        .filter(|event| event.starts_with(&prefix))
        .collect()
}

#[tokio::test]
async fn wireless_clone_saves_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings("wireless_") {
        if case["status"] != 302 {
            continue;
        }
        let (lab, before, answer) = replay(&case).await;
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 6);
}

#[tokio::test]
async fn wireless_clone_messages_are_phps_in_order() {
    let mut checked = 0;
    for (name, case) in recordings("wireless_") {
        if case["status"] == 302 || case["input_errors"].as_array().is_none_or(Vec::is_empty) {
            continue;
        }
        let (lab, before, answer) = replay(&case).await;
        assert_eq!(answer["result"], "failed", "{name}: {answer}");
        assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        assert_eq!(config(&lab), before, "{name}");
        checked += 1;
    }
    assert_eq!(checked, 7);
}

#[tokio::test]
async fn an_assigned_clone_is_not_deleted_or_destroyed() {
    let case = testdata("wireless_delete_assigned.json");
    let (lab, _, _) = replay(&case).await;
    assert!(sent(&lab, "destroy").is_empty());
    let case = testdata("wireless_delete_spare.json");
    let (lab, _, _) = replay(&case).await;
    assert_eq!(
        sent(&lab, "destroy"),
        ["ferrowall interfaces destroy 'wtap0_wlan2'"]
    );
}

#[tokio::test]
async fn an_unknown_clone_id_edits_a_new_clone() {
    let case = testdata("wireless_unknown_id.json");
    let (lab, _, answer) = replay(&case).await;
    assert_eq!(answer["result"], "saved");
    assert_eq!(
        sent(&lab, "clone"),
        ["ferrowall interfaces clone 'wtap1_wlan1' 'wtap1' 'adhoc'"]
    );
    assert!(sent(&lab, "destroy").is_empty());
    let case = testdata("wireless_delete_unknown.json");
    let (lab, before, _) = replay(&case).await;
    assert_eq!(config(&lab), before);
    assert!(sent(&lab, "destroy").is_empty());
}

#[tokio::test]
async fn a_parent_with_shell_characters_reaches_configd_as_one_parameter() {
    let case = testdata("wireless_parent_shell.json");
    let (lab, _, answer) = replay(&case).await;
    assert_eq!(
        sent(&lab, "clone"),
        ["ferrowall interfaces clone 'wtap0;id_wlan1' 'wtap0;id' 'adhoc'"]
    );
    assert_eq!(answer["input_errors"], case["input_errors"]);
}

#[tokio::test]
async fn changing_a_clones_parent_destroys_the_old_one_after_the_new_one_is_made() {
    let case = testdata("wireless_spare_parent.json");
    let (lab, _, _) = replay(&case).await;
    let events = lab.configd.sent();
    let at = |wanted: &str| events.iter().position(|event| event == wanted).unwrap();
    assert!(
        at("ferrowall interfaces clone 'wtap1_wlan1' 'wtap1' 'adhoc'")
            < at("ferrowall interfaces destroy 'wtap0_wlan2'")
    );
}
