//! Reporting: Unbound DNS (`Unbound/Api/OverviewController.php`), against the stock API's
//! answers recorded on the throwaway VM: from the Unbound lab (`unbound_overview_`: whether
//! statistics are on, the policies, the query counts over 24 hours, 1 hour and by client,
//! the totals and top domains, the query log searched, paged and drilled into by client,
//! the reset) and from the golden box with Unbound stopped (`unbound_none_overview_`).
//! configd's answer before each call is PHP's own; numbers that moved since are masked.

use crate::lab::{lab_with, live_numbers, replay_masked, with_unbound_lab};

#[tokio::test]
async fn the_overview_answers_like_php() {
    let lab = lab_with(&[]);
    with_unbound_lab(&lab);
    // `qstats reset` is a script action: PHP's Backend gets its `OK` with two line ends.
    lab.configd.answer("unbound qstats reset", "OK\n\n");
    let cases = |name: &str| name.starts_with("unbound_overview_");
    assert_eq!(replay_masked(&lab, cases, live_numbers).await, 19);
}

async fn get(lab: &crate::lab::Lab, path: &str) -> serde_json::Value {
    let (session, token) =
        crate::lab::sign_in(&lab.router, "root", crate::lab::ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let method = if path.ends_with("search_queries") {
        "POST"
    } else {
        "GET"
    };
    let body = if method == "POST" {
        r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":""}"#
    } else {
        ""
    };
    let answer = crate::lab::send(&lab.router, method, path, &headers, body).await;
    serde_json::from_str(&answer.body).unwrap()
}

/// Review Focus 4, from OverviewController.php: configd answering nothing or not JSON gives
/// `[]` (rolling, totals) and an empty search; a blocked domain on a list the types don't
/// name keeps its code, without a category; a known one gets its name and category.
#[tokio::test]
async fn the_overview_without_data_answers_as_php_does() {
    use serde_json::json;
    let lab = lab_with(&[]);
    with_unbound_lab(&lab);
    for answer in ["", "not json"] {
        lab.configd
            .answer("unbound qstats rolling '600' '24'", answer);
        lab.configd.answer("unbound qstats totals '10'", answer);
        lab.configd.answer("unbound qstats details '1000'", answer);
        assert_eq!(
            get(&lab, "/api/unbound/overview/rolling/24").await,
            json!([])
        );
        assert_eq!(
            get(&lab, "/api/unbound/overview/totals/10").await,
            json!([])
        );
        assert_eq!(
            get(&lab, "/api/unbound/overview/search_queries").await,
            json!({"total": 0, "rowCount": 0, "current": 1, "rows": []})
        );
    }
    lab.configd.answer(
        "unbound qstats totals '10'",
        r#"{"total":2,"top_blocked":{"x.":{"total":1,"blocklist":"nope"},"y.":{"total":1,"blocklist":"ag"}}}"#,
    );
    let totals = get(&lab, "/api/unbound/overview/totals/10").await;
    assert_eq!(
        totals["top_blocked"]["x."],
        json!({"total": 1, "blocklist": "nope"})
    );
    assert_eq!(
        totals["top_blocked"]["y."],
        json!({"total": 1, "blocklist": "AdGuard List", "category": "General Blocklists"})
    );
}
