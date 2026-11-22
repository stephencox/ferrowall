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

/// The schedules a config holds, by name, in their order.
fn schedule_names(text: &str) -> Vec<String> {
    let doc = ferrowall_model::Document::parse(text).unwrap();
    doc.root
        .child("schedules")
        .map(|schedules| {
            schedules
                .elements()
                .filter_map(|schedule| schedule.child("name").map(|name| name.text()))
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn schedule_saves_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings("schedule_") {
        if case["status"] != 302 {
            continue;
        }
        let lab = new_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(answer["location"], case["location"], "{name}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 13);
}

#[tokio::test]
async fn the_schedule_pages_answer_like_php() {
    let mut checked = 0;
    for (name, case) in recordings("schedule_") {
        if case["status"] == 302 {
            continue;
        }
        let lab = new_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        if case["input_errors"]
            .as_array()
            .is_some_and(|errors| !errors.is_empty())
        {
            assert_eq!(answer["result"], "failed", "{name}: {answer}");
            assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        } else {
            assert_eq!(answer["result"], "unchanged", "{name}: {answer}");
            assert_eq!(answer["savemsg"], case["savemsg"], "{name}");
        }
        assert_eq!(config(&lab), before, "{name}");
        checked += 1;
    }
    assert_eq!(checked, 15);
    // The list describes each range as the stock page does.
    let lab = new_lab(&testdata("schedule_delete_unknown.json"));
    let page = get(&lab, "firewall_schedule.php").await;
    let ranges = |at: usize| page["schedules"][at]["ranges"].clone();
    assert_eq!(page["schedules"][0]["name"], "lab_sched");
    assert_eq!(
        ranges(0),
        serde_json::json!([{"days": "Mon - Fri", "time": "8:00-17:00", "descr": "Weekdays"}])
    );
    assert_eq!(
        ranges(1),
        serde_json::json!([
            {"days": "December 24 - 26<br />January 1", "time": "0:00-23:59", "descr": "Holidays"},
            {"days": "Sat - Sun", "time": "10:00-12:00", "descr": "Weekend"},
        ])
    );
    assert_eq!(ranges(2)[0]["days"], "Mon<br />Wed<br />Fri");
}

#[tokio::test]
async fn a_schedule_in_use_is_kept_as_php_keeps_it() {
    // A legacy rule's schedule is kept, with the stock message naming the rule.
    let case = testdata("schedule_delete_legacy_used.json");
    let lab = new_lab(&case);
    let answer = replay(&lab, &case).await;
    assert_eq!(
        answer["savemsg"],
        "Cannot delete Schedule. Currently in use by Lab legacy rule"
    );
    // The list's delete looks at the legacy rules only: an MVC rule's schedule goes
    // (upstream-php-bugs.md), and the rule still names it.
    let case = testdata("schedule_delete_mvc_used.json");
    let lab = new_lab(&case);
    replay(&lab, &case).await;
    let after = config(&lab);
    assert!(!schedule_names(&after).contains(&"lab_sched".to_string()));
    assert!(after.contains("<sched>lab_sched</sched>"));
    // The editor shows an in-use schedule's name read-only, legacy or MVC rule alike...
    let lab = new_lab(&testdata("schedule_edit_unchanged.json"));
    for (id, in_use) in [("0", true), ("1", false), ("2", true)] {
        let page = get(&lab, &format!("firewall_schedule_edit.php?id={id}")).await;
        assert_eq!(page["in_use"], in_use, "{id}");
    }
    // ...but a post that renames it is saved, as PHP saves it (upstream-php-bugs.md).
    let case = testdata("schedule_rename_in_use.json");
    let lab = new_lab(&case);
    replay(&lab, &case).await;
    let after = config(&lab);
    assert!(schedule_names(&after).contains(&"lab_renamed".to_string()));
    assert!(after.contains("<sched>lab_sched</sched>"));
}

#[tokio::test]
async fn hostile_schedule_posts_answer_as_php_does() {
    // Markup in the texts, a days list and a time PHP doesn't check, an unknown id.
    for name in [
        "new_hostile",
        "new_unknown_id",
        "delete_hostile_id",
        "act_unknown",
    ] {
        let case = testdata(&format!("schedule_{name}.json"));
        let lab = new_lab(&case);
        let before = config(&lab);
        replay(&lab, &case).await;
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
    }
    let case = testdata("schedule_new_hostile.json");
    let lab = new_lab(&case);
    replay(&lab, &case).await;
    let page = get(&lab, "firewall_schedule.php").await;
    let added = page["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|schedule| schedule["name"] == "lab_new")
        .cloned()
        .unwrap();
    assert_eq!(added["descr"], "<b>\"x\"&'y'</b>");
    assert_eq!(added["ranges"][0]["descr"], "<script>x</script>");
    assert_eq!(added["ranges"][0]["time"], "99:99-8:00");
}

/// What a save changed, the parts that differ on every save made alike: the Category
/// model's `persisted_at` and the uuid `Category::sync()` gives a new category.
fn masked(changes: &Value) -> Value {
    fn walk(value: &mut Value, tag: &str) {
        match value {
            Value::Object(node) => {
                if let Some(Value::Object(attrs)) = node.get_mut("attrs") {
                    if tag == "Category" {
                        attrs.insert("persisted_at".into(), "{time}".into());
                    }
                    let lab = "17a36811-f22a-4bd4-aa9e-157af0447e76";
                    if tag == "category" && attrs.get("uuid").is_some_and(|uuid| uuid != lab) {
                        attrs.insert("uuid".into(), "{uuid}".into());
                    }
                }
                for child in node.values_mut() {
                    walk(child, "");
                }
            }
            Value::Array(items) => {
                // `[tag, node]` pairs name the node they hold.
                if let [Value::String(name), node] = items.as_mut_slice() {
                    let name = name.clone();
                    walk(node, &name);
                } else {
                    for item in items {
                        walk(item, "");
                    }
                }
            }
            _ => {}
        }
    }
    let mut copy = changes.clone();
    // A section's changed children by tag hold their nodes directly.
    if let Value::Object(sections) = &mut copy {
        for section in sections.values_mut() {
            if let Value::Object(tags) = section {
                for (tag, nodes) in tags.iter_mut() {
                    for node in nodes.as_array_mut().into_iter().flatten() {
                        walk(node, tag);
                    }
                }
            }
        }
    }
    copy
}

fn marker(lab: &Lab, subsystem: &str) -> bool {
    lab.state
        .system
        .tmp_dir()
        .join(format!("{subsystem}.dirty"))
        .exists()
}

fn recorded_marker(case: &Value, subsystem: &str) -> bool {
    case["files"][format!("/tmp/{subsystem}.dirty")]
        .as_str()
        .is_some_and(|found| !found.is_empty())
}

#[tokio::test]
async fn outbound_saves_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings("nat_out_") {
        // ferrowall keeps the rules 26.7 loses there (a_crafted_bulk_toggle_…).
        if case["status"] != 302 || name == "disable_bad_name" {
            continue;
        }
        let lab = new_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(answer["location"], case["location"], "{name}");
        assert_eq!(
            masked(&changes(&before, &config(&lab))),
            masked(&case["changes"]),
            "{name}"
        );
        for subsystem in ["natconf", "filter"] {
            assert_eq!(
                marker(&lab, subsystem),
                recorded_marker(&case, subsystem),
                "{name} {subsystem}"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 31);
}

#[tokio::test]
async fn the_outbound_pages_answer_like_php() {
    let mut checked = 0;
    for (name, case) in recordings("nat_out_") {
        if case["status"] == 302 || case.get("api").is_some() || name == "apply" {
            continue;
        }
        let lab = new_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        if case["input_errors"]
            .as_array()
            .is_some_and(|errors| !errors.is_empty())
        {
            assert_eq!(answer["result"], "failed", "{name}: {answer}");
            assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        } else {
            assert_eq!(answer["result"], "unchanged", "{name}: {answer}");
        }
        assert_eq!(config(&lab), before, "{name}");
        checked += 1;
    }
    assert_eq!(checked, 14);
    // Apply writes, reloads the filter and clears both markers, then shows the page again.
    let case = testdata("nat_out_apply.json");
    let lab = new_lab(&case);
    let before = config(&lab);
    let answer = replay(&lab, &case).await;
    assert_eq!(answer["result"], "saved", "{answer}");
    assert_eq!(answer["location"], Value::Null);
    assert_eq!(
        masked(&changes(&before, &config(&lab))),
        masked(&case["changes"])
    );
    assert!(!marker(&lab, "natconf") && !marker(&lab, "filter"));
    let sent: Vec<String> = lab
        .configd
        .sent()
        .into_iter()
        .filter(|event| event.starts_with("filter reload"))
        .collect();
    assert_eq!(sent, ["filter reload"]);
    // The list as the page lists it: the mode, the manual rules described, no automatic
    // rule on a lab with no uplink.
    let page = get(&lab, "firewall_nat_out.php").await;
    assert_eq!(page["mode"], "hybrid");
    let rules = page["rules"].as_array().unwrap();
    assert_eq!(rules.len(), 4);
    assert_eq!(rules[0]["interface"], "LAN");
    assert_eq!(rules[0]["source"]["label"], "lab_group net");
    assert_eq!(rules[2]["nat_address"], "198.51.100.0/24");
    assert_eq!(rules[2]["static_port"], "YES");
    assert_eq!(rules[3]["nat_address"], "<I>NO NAT</I>");
    assert_eq!(page["automatic"]["uplinks"], serde_json::json!([]));
}

#[tokio::test]
async fn outbound_bulk_actions_answer_as_php_does() {
    // An index that isn't a rule adds an entry, as on 26.7 (upstream-php-bugs.md #48).
    for name in [
        "enable_selected",
        "disable_selected",
        "enable_unknown_index",
        "disable_text_index",
        "delete_selected",
        "delete_selected_unknown",
        "move_before",
        "move_end",
        "move_unknown_target",
    ] {
        let case = testdata(&format!("nat_out_{name}.json"));
        let lab = new_lab(&case);
        let before = config(&lab);
        replay(&lab, &case).await;
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        for subsystem in ["natconf", "filter"] {
            assert_eq!(
                marker(&lab, subsystem),
                recorded_marker(&case, subsystem),
                "{name} {subsystem}"
            );
        }
    }
}

#[tokio::test]
async fn the_outbound_mode_is_saved_as_php_saves_it() {
    for name in [
        "mode_automatic",
        "mode_advanced",
        "mode_disabled",
        "mode_bogus",
    ] {
        let case = testdata(&format!("nat_out_{name}.json"));
        let lab = new_lab(&case);
        let before = config(&lab);
        replay(&lab, &case).await;
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
    }
    // A mode that isn't one of the four is stored as posted (#47); the Source NAT page then
    // reads it as automatic, as the stock API answered over the same config.
    let case = testdata("nat_out_mode_bogus_mvc.json");
    let lab = new_lab(&case);
    let answer = send(
        &lab.router,
        "GET",
        "/api/firewall/source_nat/get",
        &[("authorization", crate::lab::basic(&lab.root_key))],
        "",
    )
    .await;
    assert_eq!(
        serde_json::from_str::<Value>(&answer.body).unwrap(),
        case["answer"]
    );
    // Without the page's `Save` the post changes nothing.
    let case = testdata("nat_out_mode_no_save_value.json");
    let lab = new_lab(&case);
    let before = config(&lab);
    let answer = replay(&lab, &case).await;
    assert_eq!(answer["result"], "unchanged");
    assert_eq!(config(&lab), before);
}

#[tokio::test]
async fn hostile_outbound_posts_answer_as_php_does() {
    for name in [
        "add_hostile",
        "add_nonat_ports",
        "delete_unknown",
        "toggle_unknown",
        "act_unknown",
    ] {
        let case = testdata(&format!("nat_out_{name}.json"));
        let lab = new_lab(&case);
        let before = config(&lab);
        replay(&lab, &case).await;
        assert_eq!(
            masked(&changes(&before, &config(&lab))),
            masked(&case["changes"]),
            "{name}"
        );
    }
    let case = testdata("nat_out_add_hostile.json");
    let lab = new_lab(&case);
    replay(&lab, &case).await;
    let page = get(&lab, "firewall_nat_out.php").await;
    let rules = page["rules"].as_array().unwrap();
    assert_eq!(rules[2]["descr"], "<b>\"q\"&'s</b>");
    assert_eq!(rules.last().unwrap()["descr"], "<script>\"x\"&'y'</script>");
}

/// The lab for a Settings: Advanced case, configd answering its steps as the throwaway did.
fn advanced_lab(case: &Value) -> Lab {
    let lab = lab(case);
    lab.configd.handle(|event| {
        matches!(
            event,
            "filter reload" | "cron restart" | "service restart 'sysctl'"
        )
        .then(|| "OK".to_string())
    });
    lab
}

#[tokio::test]
async fn advanced_settings_save_and_apply_as_php_does() {
    let mut checked = 0;
    for (name, case) in recordings("advanced_firewall_") {
        if case["savemsg"].is_null() {
            continue;
        }
        let lab = advanced_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(answer["savemsg"], case["savemsg"], "{name}");
        assert_eq!(answer["failed_steps"], serde_json::json!([]), "{name}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        // system_cron_configure(), system_sysctl_configure(), then filter_configure().
        let steps: Vec<String> = lab
            .configd
            .sent()
            .into_iter()
            .filter(|event| !event.starts_with("system sysctl values"))
            .collect();
        assert_eq!(
            steps,
            ["cron restart", "service restart 'sysctl'", "filter reload"],
            "{name}"
        );
        checked += 1;
    }
    assert_eq!(checked, 4);
}

#[tokio::test]
async fn the_advanced_firewall_page_answers_like_php() {
    let mut checked = 0;
    for (name, case) in recordings("advanced_firewall_") {
        if case["input_errors"].as_array().is_none_or(Vec::is_empty) {
            continue;
        }
        let lab = advanced_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        assert_eq!(answer["result"], "failed", "{name}: {answer}");
        assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        assert_eq!(config(&lab), before, "{name}");
        checked += 1;
    }
    assert_eq!(checked, 8);
    // The form as the page fills it, the defaults from the memory the throwaway has.
    let lab = advanced_lab(&testdata("advanced_firewall_unchanged.json"));
    let page = get(&lab, "system_advanced_firewall.php").await;
    assert_eq!(page["pconfig"]["optimization"], "normal");
    // The lab stores <disablenatreflection>, so the stock form posts no natreflection.
    assert_eq!(page["pconfig"]["natreflection"], false);
    let posted = testdata("advanced_firewall_unchanged.json")["posted"].clone();
    assert!(!posted
        .as_array()
        .unwrap()
        .iter()
        .any(|pair| pair[0] == "natreflection"));
    assert_eq!(page["pconfig"]["pfdebug"], "urgent");
    assert_eq!(page["pconfig"]["logdefaultblock"], true);
    assert_eq!(page["default_state_size"], 404_700);
    assert_eq!(page["default_table_entries"], 6_070_500);
    assert_eq!(page["lockout_interface"], "LAN");
}

#[tokio::test]
async fn hostile_advanced_firewall_posts_answer_as_php_does() {
    // Text where the page takes it as given.
    let case = testdata("advanced_firewall_hostile_text.json");
    let lab = advanced_lab(&case);
    let before = config(&lab);
    replay(&lab, &case).await;
    assert_eq!(changes(&before, &config(&lab)), case["changes"]);
    // A syncookies or debug value the page doesn't know kills the stock page before it saves
    // (upstream-php-bugs.md #52): ferrowall answers its error, and saves nothing either.
    for name in ["syncookies_bogus", "pfdebug_bogus"] {
        let case = testdata(&format!("advanced_firewall_{name}.json"));
        let lab = advanced_lab(&case);
        let before = config(&lab);
        let (status, _) = post(
            &lab,
            &path(&case),
            "root",
            ROOT_PASSWORD,
            &form(&case["posted"]),
            true,
        )
        .await;
        assert_eq!(status, 500, "{name}");
        assert_eq!(config(&lab), before, "{name}");
        assert!(
            lab.configd
                .sent()
                .iter()
                .all(|event| event.starts_with("system sysctl values")),
            "{name}"
        );
    }
}

/// The lookup's page at ferrowall's address, as the case asked the stock one.
fn lookup_path(case: &Value) -> String {
    format!("/ferrowall/www/{}", case["fetch"].as_str().unwrap())
}

#[tokio::test]
async fn the_rule_lookup_redirects_as_php_does() {
    let mut checked = 0;
    for (name, case) in recordings("rule_lookup_") {
        let lab = lab(&case);
        let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
        let headers = vec![("cookie", format!("ferrowall_session={session}"))];
        let answer = send(&lab.router, "GET", &lookup_path(&case), &headers, "").await;
        assert_eq!(answer.status, 200, "{name}: {}", answer.body);
        let page: Value = serde_json::from_str(&answer.body).unwrap();
        // The stock page's redirect, or none (its script closes the window).
        assert_eq!(page["location"], case["location"], "{name}");
        // The helper is asked only for a rid, with the rid as its one parameter.
        let asked: Vec<String> = lab
            .configd
            .sent()
            .into_iter()
            .filter(|event| event.starts_with("ferrowall firewall"))
            .collect();
        let expected: Vec<String> = case["configd"]
            .as_object()
            .into_iter()
            .flat_map(|answers| answers.keys().cloned())
            .collect();
        assert_eq!(asked, expected, "{name}");
        checked += 1;
    }
    assert_eq!(checked, 10);
}

#[tokio::test]
async fn hostile_rule_lookup_requests_answer_as_php_does() {
    // A rid with spaces, a semicolon or a path reaches the helper quoted, as one parameter.
    let case = testdata("rule_lookup_hostile.json");
    let lab = lab(&case);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = vec![("cookie", format!("ferrowall_session={session}"))];
    let answer = send(&lab.router, "GET", &lookup_path(&case), &headers, "").await;
    let page: Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(page["location"], Value::Null);
    assert!(lab
        .configd
        .sent()
        .contains(&"ferrowall firewall lookup 'a b;ls'".to_string()));
    // Only an address on this host is redirected to: the helper's answer comes from the
    // rule set's references, and one that names another host is never followed.
    let lab = lab_for_answer("//evil.example/ui");
    let answer = send(
        &lab.router,
        "GET",
        "/ferrowall/www/firewall_rule_lookup.php?rid=x",
        &[(
            "cookie",
            format!(
                "ferrowall_session={}",
                sign_in(&lab.router, "root", ROOT_PASSWORD).await.0
            ),
        )],
        "",
    )
    .await;
    let page: Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(page["location"], Value::Null);
}

fn lab_for_answer(location: &str) -> Lab {
    let lab = lab(&testdata("rule_lookup_unknown.json"));
    lab.configd
        .answer("ferrowall firewall lookup 'x'", location);
    lab
}

#[tokio::test]
async fn an_api_error_is_written_as_api_php_writes_it() {
    // api.php's error_output() is json_encode() alone: a UserException's message, which the
    // alias controller escaped itself, is not escaped again.
    let case = testdata("alias_del_in_use_markup.json");
    let lab = lab(&case);
    let (status, answer) = post(
        &lab,
        case["api"].as_str().unwrap(),
        "root",
        ROOT_PASSWORD,
        &case["body"],
        true,
    )
    .await;
    assert_eq!(status, 500);
    assert_eq!(answer, case["answer"]);
}

#[tokio::test]
async fn a_crafted_bulk_toggle_never_makes_the_config_unreadable() {
    // `$a_out[$rulei]` makes an element of any posted index (upstream-php-bugs.md #48); one
    // that isn't an XML name is left out rather than written as markup no reader parses.
    let case = testdata("nat_out_disable_text_index.json");
    let lab = new_lab(&case);
    let (status, answer) = post(
        &lab,
        "/ferrowall/www/firewall_nat_out.php",
        "root",
        ROOT_PASSWORD,
        &serde_json::json!({"act": "toggle_disable", "rule": ["01", "a b", "x<y", "x"]}),
        true,
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    let saved = config(&lab);
    let doc = ferrowall_model::Document::parse(&saved).expect("config.xml still parses");
    let outbound = doc
        .root
        .child("nat")
        .and_then(|nat| nat.child("outbound"))
        .unwrap();
    // The valid name is written as PHP writes it; the others are not.
    assert!(outbound.child("x").is_some());
    // 26.7 itself drops every outbound rule and the mode on such a post (recorded:
    // nat_out_disable_bad_name); ferrowall keeps them.
    let recorded = testdata("nat_out_disable_bad_name.json");
    let kept = recorded["changes"]["nat"]["outbound"][0]["children"]
        .as_array()
        .unwrap();
    assert!(!kept.iter().any(|pair| pair[0] == "rule"));
    assert_eq!(outbound.elements().filter(|e| e.name == "rule").count(), 4);
    assert_eq!(
        outbound
            .elements()
            .filter(|e| e.name != "rule" && e.name != "mode" && e.name != "x")
            .count(),
        0
    );
}

#[tokio::test]
async fn a_large_proxy_arp_range_keeps_the_outbound_editor_quick() {
    // formTranslateAddresses() lists every address of a Proxy ARP range; a /14 is 262,144 of
    // them, which PHP's array takes in its stride.
    let case = testdata("nat_out_edit_unchanged.json");
    let lab = new_lab(&case);
    let path = lab.dir.path().join("config.xml");
    let text = std::fs::read_to_string(&path).unwrap().replacen(
        "<mode>ipalias</mode>\n      <subnet>10.0.2.240</subnet>\n      <subnet_bits>32</subnet_bits>",
        "<mode>proxyarp</mode>\n      <subnet>198.48.0.0</subnet>\n      <subnet_bits>14</subnet_bits>",
        1,
    );
    assert!(text.contains("<subnet>198.48.0.0</subnet>"));
    std::fs::write(&path, text).unwrap();
    let started = std::time::Instant::now();
    let page = get(&lab, "firewall_nat_out_edit.php?id=0").await;
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    let targets = page["choices"]["targets"].as_array().unwrap();
    assert!(targets.iter().any(|pair| pair[0] == "198.48.0.0/14"));
    assert!(targets.iter().any(|pair| pair[0] == "198.51.255.255"));
}

#[tokio::test]
async fn a_crafted_schedule_still_opens() {
    // The editor stores whatever month and day text is posted (as PHP does); a schedule
    // holding extreme numbers is listed and opened, as the stock pages render it.
    let case = testdata("schedule_delete_unknown.json");
    let lab = new_lab(&case);
    let path = lab.dir.path().join("config.xml");
    let text = std::fs::read_to_string(&path).unwrap().replacen(
        "<month>12,12,12,1</month>\n        <day>24,25,26,1</day>",
        "<month>999999,12</month>\n        <day>1,9223372036854775807</day>",
        1,
    );
    assert!(text.contains("<month>999999,12</month>"));
    std::fs::write(&path, text).unwrap();
    let list = get(&lab, "firewall_schedule.php").await;
    assert_eq!(list["schedules"][1]["name"], "lab_dates");
    let page = get(&lab, "firewall_schedule_edit.php?id=1").await;
    assert_eq!(page["pconfig"]["name"], "lab_dates");
}
