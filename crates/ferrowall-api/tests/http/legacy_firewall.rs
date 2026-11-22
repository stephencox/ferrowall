//! Firewall's legacy pages at `/ferrowall/www/`, against the stock pages' saves recorded on
//! the throwaway VM over the rules lab (tools/goldens/legacy.sh with `"lab": "rules"`):
//! Normalization (`firewall_scrub.php`, `firewall_scrub_edit.php`).

use serde_json::Value;

use crate::lab::{send, sign_in, Lab, ROOT_PASSWORD};
use crate::legacy::{changes, config, form, lab, post, recordings, testdata};

/// The page a case posted to, at ferrowall's address (the query is only for its GET).
fn path(case: &Value) -> String {
    let page = case["page"].as_str().unwrap_or_default();
    format!(
        "/ferrowall/www/{}",
        page.split('?').next().unwrap_or_default()
    )
}

/// The case's lab, configd answering `filter reload` as the throwaway did.
fn new_lab(case: &Value) -> Lab {
    let lab = lab(case);
    lab.configd
        .handle(|event| (event == "filter reload").then(|| "OK".to_string()));
    lab
}

/// The case's earlier posts, then its own; the answer of the last.
async fn replay(lab: &Lab, case: &Value) -> Value {
    for posted in case["before_posted"].as_array().into_iter().flatten() {
        let (status, _) = post(lab, &path(case), "root", ROOT_PASSWORD, &form(posted), true).await;
        assert_eq!(status, 200);
    }
    let (status, answer) = post(
        lab,
        &path(case),
        "root",
        ROOT_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    answer
}

async fn get(lab: &Lab, page: &str) -> Value {
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = vec![("cookie", format!("ferrowall_session={session}"))];
    let answer = send(
        &lab.router,
        "GET",
        &format!("/ferrowall/www/{page}"),
        &headers,
        "",
    )
    .await;
    assert_eq!(answer.status, 200, "{page}: {}", answer.body);
    serde_json::from_str(&answer.body).unwrap()
}

/// The page's message as the recorder read it from the page after the redirect: the saved
/// message, else the apply box's, each without its markup.
fn shown(page: &Value) -> Value {
    let message = page["savemsg"]
        .as_str()
        .or_else(|| page["apply"].as_str())
        .map(|text| {
            regex::Regex::new("<[^>]+>")
                .unwrap()
                .replace_all(text, "")
                .to_string()
        });
    message.map_or(Value::Null, Value::String)
}

fn dirty(lab: &Lab) -> bool {
    lab.state.system.tmp_dir().join("filter.dirty").exists()
}

/// Whether the recorder found the marker after the case.
fn recorded_dirty(case: &Value) -> bool {
    case["files"]["/tmp/filter.dirty"]
        .as_str()
        .is_some_and(|found| !found.is_empty())
}

#[tokio::test]
async fn scrub_saves_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings("scrub_") {
        if case["status"] != 302 {
            continue;
        }
        let lab = new_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(answer["location"], case["location"], "{name}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        assert_eq!(dirty(&lab), recorded_dirty(&case), "{name}");
        checked += 1;
    }
    assert_eq!(checked, 25);
}

#[tokio::test]
async fn the_scrub_pages_answer_like_php() {
    let mut checked = 0;
    for (name, case) in recordings("scrub_") {
        let lab = new_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        if case["status"] == 302 {
            // The page the browser is sent to shows the message the stock page showed.
            let location = case["location"].as_str().unwrap().trim_start_matches('/');
            assert_eq!(shown(&get(&lab, location).await), case["savemsg"], "{name}");
        } else if case["input_errors"]
            .as_array()
            .is_some_and(|errors| !errors.is_empty())
        {
            assert_eq!(answer["result"], "failed", "{name}: {answer}");
            assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
            assert_eq!(config(&lab), before, "{name}");
            assert!(!dirty(&lab), "{name}");
        } else {
            // No action PHP takes: the page is shown again, nothing written.
            assert_eq!(answer["result"], "unchanged", "{name}: {answer}");
            assert_eq!(config(&lab), before, "{name}");
            assert!(!dirty(&lab), "{name}");
        }
        checked += 1;
    }
    assert_eq!(checked, 41);
}

#[tokio::test]
async fn moving_scrub_rules_orders_them_as_php_does() {
    let descriptions = |text: &str| -> Vec<String> {
        let doc = ferrowall_model::Document::parse(text).unwrap();
        doc.root
            .child("filter")
            .and_then(|filter| filter.child("scrub"))
            .map(|scrub| {
                scrub
                    .elements()
                    .map(|rule| rule.child("descr").map(|d| d.text()).unwrap_or_default())
                    .collect()
            })
            .unwrap_or_default()
    };
    let seeded = ["Lab scrub", "<b>\"q\"&'s</b>", "lab_scrub2"];
    for (name, expected) in [
        ("move_before", vec![2, 0, 1]),
        ("move_end", vec![1, 2, 0]),
        ("move_unknown_target", vec![2, 0, 1]),
        ("move_onto_selected", vec![0, 2, 1]),
        ("move_loose_index", vec![2, 0, 1]),
    ] {
        let case = testdata(&format!("scrub_{name}.json"));
        let lab = new_lab(&case);
        replay(&lab, &case).await;
        let order: Vec<String> = expected.iter().map(|at| seeded[*at].to_string()).collect();
        assert_eq!(descriptions(&config(&lab)), order, "{name}");
    }
}

#[tokio::test]
async fn apply_clears_the_markers_the_stock_gui_reads() {
    let case = testdata("scrub_toggle_off.json");
    let lab = new_lab(&case);
    // A save in the stock GUI leaves its marker; ferrowall's page shows the apply box.
    std::fs::write(lab.state.system.tmp_dir().join("filter.dirty"), "").unwrap();
    let page = get(&lab, "firewall_scrub.php").await;
    assert_eq!(page["dirty"], true);
    assert!(page["apply"]
        .as_str()
        .is_some_and(|text| text.contains("<br />")));
    let apply = testdata("scrub_apply.json");
    let (status, answer) = post(
        &lab,
        "/ferrowall/www/firewall_scrub.php",
        "root",
        ROOT_PASSWORD,
        &form(&apply["posted"]),
        true,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(answer["location"], apply["location"]);
    let sent: Vec<String> = lab
        .configd
        .sent()
        .into_iter()
        .filter(|event| event.starts_with("filter reload"))
        .collect();
    assert_eq!(sent, ["filter reload"]);
    assert!(!dirty(&lab));
    let page = get(&lab, "firewall_scrub.php?savemsg=yes").await;
    assert_eq!(page["dirty"], false);
    assert_eq!(shown(&page), apply["savemsg"]);
}

#[tokio::test]
async fn hostile_scrub_posts_answer_as_php_does() {
    // Ids and indices that aren't one of the list's keys, and text with markup and quotes.
    for name in [
        "delete_hostile_id",
        "toggle_unknown",
        "act_unknown",
        "edit_spaced_id",
        "hostile_descr_saved",
        "bad_ports",
        "bad_mask_text",
    ] {
        let case = testdata(&format!("scrub_{name}.json"));
        let lab = new_lab(&case);
        let before = config(&lab);
        replay(&lab, &case).await;
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
    }
    // The page gives the text as stored; the UI shows it as text, as the stock page shows
    // its escaped form.
    let case = testdata("scrub_hostile_descr_saved.json");
    let lab = new_lab(&case);
    replay(&lab, &case).await;
    let page = get(&lab, "firewall_scrub.php").await;
    let rules = page["rules"].as_array().unwrap();
    assert_eq!(rules[1]["descr"], "<b>\"q\"&'s</b>");
    assert_eq!(rules.last().unwrap()["descr"], "<script>\"x\"&'y'</script>");
}
