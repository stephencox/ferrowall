//! Services: Kea DHCP's leases (`Kea/Api/LeasesController.php`): the search over configd's
//! records, each given its interface, vendor, lease type and sort keys, with the counts and
//! the interfaces seen, against the stock answers recorded over the DHCP lab
//! (`kea_leases_`); and what the search and `del_lease` answer to configd's odd answers.

use serde_json::{json, Value};

use crate::lab::{lab_with, recording, replay, with_dhcp_lab, Lab};
use crate::radvd::post_body;

const SEARCH: &str = r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":""}"#;

/// The lab with configd's MAC vendor list as the box answered it.
fn leases_lab() -> Lab {
    let lab = lab_with(&[]);
    with_dhcp_lab(&lab);
    let macdb = recording("interfaces_overview_macdb")["body"]
        .as_str()
        .unwrap()
        .to_string();
    lab.configd.answer("interface list macdb", &macdb);
    lab
}

#[tokio::test]
async fn the_kea_leases_answer_like_php() {
    let lab = leases_lab();
    // The script's answer to the recorded delete, which removed the lease on the box.
    lab.configd.answer(
        "kea delete lease '192.0.2.100'",
        r#"{"failed": [], "removed": ["192.0.2.100"]}"#,
    );
    assert_eq!(
        replay(&lab, |name| name.starts_with("kea_leases_")).await,
        8
    );
}

async fn search(lab: &Lab, records: &str) -> Value {
    lab.configd.answer("kea list leases4", records);
    post_body(lab, "/api/kea/leases4/search", SEARCH).await
}

/// configd answering nothing, or what isn't JSON: no leases. A lease on a device no
/// interface uses has no interface; one without fields reads them as empty.
#[tokio::test]
async fn leases_without_answers_as_php_does() {
    let lab = leases_lab();
    for answer in ["", "not json", r#"{"records": "x"}"#, "5"] {
        let body = search(&lab, answer).await;
        assert_eq!(body["rows"], json!([]), "{answer}");
        assert_eq!(
            body["stats"],
            json!({"active": 0, "inactive": 0, "total": 0})
        );
        assert_eq!(body["interfaces"], json!([]));
    }
    let body = search(
        &lab,
        r#"{"records":[{"address":"192.0.2.9","hwaddr":"02:00:00:00:00:09","state":0,"if":"vtnet9"},{"state":"0"}]}"#,
    )
    .await;
    assert_eq!(
        body["stats"],
        json!({"active": 1, "inactive": 1, "total": 2})
    );
    assert_eq!(body["interfaces"], json!([]));
    let rows = body["rows"].as_array().unwrap();
    let lease = rows
        .iter()
        .find(|row| row["address"] == "192.0.2.9")
        .unwrap();
    assert_eq!(lease["if_descr"], "");
    assert_eq!(lease["sort_address"], "192.000.002.009");
    assert_eq!(lease["lease_type"], "dynamic");
}

/// `del_lease`: an answer that isn't a non-empty array, and one naming failures, are user
/// errors; failures given as text are a TypeError in implode().
#[tokio::test]
async fn deleting_leases_answers_configds_failures_as_php_does() {
    let lab = leases_lab();
    let delete = "kea delete lease '192.0.2.100,192.0.2.10'";
    let path = "/api/kea/leases4/del_lease/192.0.2.100,192.0.2.10";
    for answer in ["", "[]", "true"] {
        lab.configd.answer(delete, answer);
        assert_eq!(
            post_body(&lab, path, "{}").await,
            json!({"errorMessage": "Invalid backend response", "errorTitle": "", "errorLevel": "error"}),
            "{answer}"
        );
    }
    lab.configd.answer(
        delete,
        r#"{"failed": ["192.0.2.100: not found", "192.0.2.10: busy"], "removed": []}"#,
    );
    assert_eq!(
        post_body(&lab, path, "{}").await,
        json!({
            "errorMessage": "Failed to delete lease(s): 192.0.2.100: not found, 192.0.2.10: busy",
            "errorTitle": "",
            "errorLevel": "error"
        })
    );
    lab.configd.answer(delete, r#"{"failed": "x"}"#);
    assert_eq!(
        post_body(&lab, path, "{}").await,
        json!({"errorMessage": "Unexpected error, check log for details"})
    );
    lab.configd
        .answer(delete, r#"{"removed": ["192.0.2.100"]}"#);
    assert_eq!(post_body(&lab, path, "{}").await, json!({"status": "ok"}));
}

/// The leases and the vendors' list are asked together (leases6 shares the code), the list
/// cut to the leases' own vendors (`vendors_of`).
#[tokio::test]
async fn the_leases_and_the_vendors_are_asked_together() {
    let lab = leases_lab();
    replay(&lab, |name| name == "kea_leases_v4_answer").await;
    let leases = recording("kea_leases_v4_answer")["body"]
        .as_str()
        .unwrap()
        .to_string();
    lab.configd
        .answer("interface list macdb", &crate::lab::vendors_of(&leases));
    crate::lab::replay_together(&lab, "kea_leases_v4_search", str::to_string).await;
}
