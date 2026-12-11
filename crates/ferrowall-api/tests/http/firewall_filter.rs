//! Firewall: Rules (`Firewall/Api/FilterController.php`, `FilterUtilController.php`),
//! against the stock API's sequence recorded on the throwaway VM (`firewall_filter_`) from
//! rules_lab.xml, applied: the automatic and legacy rules configd lists, each tab (all,
//! an interface with its groups, floating, a group, two interfaces), categories, Inspect with
//! the rule statistics, an address found through the alias tables, the rule actions, moves
//! within and across priority groups, the CSV round trip, and Apply.

use serde_json::Value;

use crate::lab::{lab_with, replay_masked, with_rules_lab, Lab};

/// The recorded configd answer of a `configd` case.
fn configd_answer(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/http")
        .join(format!("{name}.json"));
    let recorded: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    recorded["body"].as_str().unwrap().to_string()
}

/// The MVC rules pf counted when the statistics were recorded: every enabled one but
/// lab_shaped (its schedule and shaper keep it out of the ruleset).
const COUNTED: [&str; 8] = [
    "3151ef82-349c-4581-b1fb-793e7e660ee2",
    "9d2f5a2c-4f1d-425b-9cc4-fdfd92a00f3b",
    "f8daeafd-d69b-4003-aa08-3c445ac1d34a",
    "54e566dc-0f93-4bb7-978e-d27235d4c93a",
    "eae56c08-0feb-4f6f-a1ac-90008f893336",
    "c8a0b06c-38ce-4f5d-b40c-dce285d4e191",
    "3ff3c62c-1646-4fdf-814b-5a2e65e62e8b",
    "76469d23-41fd-4a9d-8253-174b304aff5b",
];

/// The recorded statistics with the rules' uuids, which the recorder masks, put back: the
/// counters are masked when compared, so which rule gets which counts doesn't matter.
fn rule_stats() -> String {
    let mut text = configd_answer("firewall_filter_configd_rule_stats");
    for uuid in COUNTED {
        text = text.replacen("<uuid>", uuid, 1);
    }
    assert!(!text.contains("<uuid>"));
    text
}

fn rules_lab() -> Lab {
    let lab = lab_with(&[]);
    with_rules_lab(&lab);
    lab.configd.answer("filter reload skip_alias", "OK\n\n");
    // `!` asks configd for a fresh answer: the same statistics.
    lab.configd
        .answer("filter rule stats", rule_stats().trim_end());
    lab.configd
        .answer("!filter rule stats", rule_stats().trim_end());
    lab
}

/// The cases of `prefix` but the recorded statistics' configd step, whose masked uuids the
/// test's own answer replaces.
fn cases(name: &str) -> bool {
    name.starts_with("firewall_filter_") && name != "firewall_filter_configd_rule_stats"
}

/// The rule statistics' counters masked: pf counts every packet it sees.
fn counters(text: &str) -> String {
    regex::Regex::new(r#""(pf_rules|evaluations|packets|bytes|states)":\s*[0-9]+"#)
        .unwrap()
        .replace_all(text, r#""$1":"<n>""#)
        .into_owned()
}

#[tokio::test]
async fn the_filter_controller_answers_like_php_in_sequence() {
    let lab = rules_lab();
    assert_eq!(replay_masked(&lab, cases, counters).await, 65);
}

fn document(lab: &Lab) -> ferrowall_model::Document {
    ferrowall_model::Config::open(&lab.dir.path().join("config.xml"))
        .unwrap()
        .document
}

/// The MVC rules' (description, sequence, overload, categories), in stored order.
fn rules(lab: &Lab) -> Vec<(String, String, String, String)> {
    document(lab)
        .find("//OPNsense/Firewall/Filter/rules/rule")
        .iter()
        .map(|rule| {
            let text = |name: &str| {
                rule.child(name)
                    .map(ferrowall_model::Element::text)
                    .unwrap_or_default()
            };
            (
                text("description"),
                text("sequence"),
                text("overload"),
                text("categories"),
            )
        })
        .collect()
}

/// The recorded address search found its rules through the alias tables (configd's
/// `filter find_table_references`): a recording made while the box had no alias tables
/// would replay an empty search, which any answer matches.
#[test]
fn the_recorded_address_search_finds_rules_through_the_aliases() {
    let answer: Value = serde_json::from_str(
        crate::lab::recording("firewall_filter_search_address")["body"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let descriptions: Vec<&str> = answer["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| row["description"].as_str())
        .collect();
    assert!(descriptions.contains(&"Lab rule"), "{answer}");
    let tables: Value = serde_json::from_str(
        crate::lab::recording("firewall_filter_configd_find")["body"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert!(tables["matches"].as_array().unwrap().len() > 1, "{tables}");
}

#[tokio::test]
async fn each_interface_tab_lists_the_rules_php_lists() {
    let lab = rules_lab();
    // Every tab's search before anything changes: all rules, LAN (with lab_group, LAN its
    // member), floating (an empty interface), the group, two interfaces, a category, and
    // a hostile interface list, as PHP filtered and sorted each.
    let tabs = |name: &str| {
        (name.starts_with("firewall_filter_configd_") && cases(name))
            || (name.starts_with("firewall_filter_search_")
                && !name.ends_with("_moved")
                && !name.ends_with("_uploaded"))
    };
    assert_eq!(replay_masked(&lab, tabs, counters).await, 15);
}

#[tokio::test]
async fn moving_a_rule_stays_in_its_priority_group() {
    let lab = rules_lab();
    let upto = |name: &str| {
        cases(name)
            && !["download", "upload", "del", "apply", "flush", "rule_stats"]
                .iter()
                .any(|step| name.contains(step))
    };
    assert_eq!(replay_masked(&lab, upto, counters).await, 53);
    // As PHP's search after the moves lists it (26.7.10): the new rule into the gap after
    // the LAN rule at 11 (12), the move to before the floating rule refused (another
    // priority group), the move onto itself refused; then lab_shaped and lab_off, picked in
    // that order, right after it (13, 14), lab_pass left where it was.
    let found = rules(&lab);
    let sequence = |wanted: &str| {
        found
            .iter()
            .find(|(description, ..)| description == wanted)
            .map(|found| found.1.clone())
            .unwrap()
    };
    assert_eq!(sequence("rec_rule edited"), "12");
    assert_eq!(sequence("lab_shaped"), "13");
    assert_eq!(sequence("lab_off"), "14");
    assert_eq!(sequence("lab_pass"), "311");
}

#[tokio::test]
async fn hostile_rule_requests_answer_as_php_does() {
    let lab = rules_lab();
    let before = document(&lab).to_xml();
    let hostile = [
        "firewall_filter_configd_non_mvc",
        "firewall_filter_configd_find",
        "firewall_filter_configd_find_none",
        "firewall_filter_search_category_string",
        "firewall_filter_search_hostile_interface",
        "firewall_filter_search_phrase",
        "firewall_filter_log_unknown",
        "firewall_filter_add_get",
        "firewall_filter_flush_inspect_get",
        "firewall_filter_apply_get",
    ];
    assert_eq!(
        replay_masked(&lab, |name| hostile.contains(&name), counters).await,
        7
    );
    assert_eq!(document(&lab).to_xml(), before);
    // The interface list never reached configd; the search phrase reached it only as the
    // one address `find_table_references` was asked about.
    let sent = lab.configd.sent();
    assert!(!sent.iter().any(|event| event.contains("id")), "{sent:?}");
}

#[tokio::test]
async fn a_rules_csv_round_trip_matches_php() {
    let lab = rules_lab();
    assert_eq!(
        replay_masked(
            &lab,
            // the model get/set cases come after the deletes
            |name| cases(name) && !name.contains("_del") && !name.contains("_model_"),
            counters
        )
        .await,
        62
    );
    // As PHP's search after the upload lists it: the new rule updated by its @uuid, its
    // overload alias given by name (lab_table) and its categories by name, the unknown one
    // dropped; the record naming an unknown alias refused; sort_order and prio_group left
    // out.
    let found = rules(&lab);
    let uploaded = found
        .iter()
        .find(|(description, ..)| description == "uploaded rule")
        .unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(uploaded.1, "150");
    assert_eq!(uploaded.2, "ee45fca2-5c8a-444f-bf76-bf7c18fcb87e");
    assert_eq!(uploaded.3, "17a36811-f22a-4bd4-aa9e-157af0447e76");
    assert!(!found
        .iter()
        .any(|(description, ..)| description == "uploaded bad alias"));
}

#[tokio::test]
async fn a_rules_search_without_configd_answers_as_php_does() {
    let lab = lab_with(&[]);
    with_rules_lab(&lab);
    lab.configd.handle(|event| {
        if event.starts_with("filter list non_mvc_rules")
            || event.starts_with("filter rule stats")
            || event.starts_with("filter find_table_references")
        {
            Some("Execute error".to_string())
        } else {
            None
        }
    });
    let (session, token) =
        crate::lab::sign_in(&lab.router, "root", crate::lab::ROOT_PASSWORD).await;
    let answer = crate::lab::send(
        &lab.router,
        "POST",
        "/api/firewall/filter/search_rule",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":"192.0.2.10","show_all":"1"}"#,
    )
    .await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    let body: Value = serde_json::from_str(&answer.body).unwrap();
    // configdRun() answers '' when configd fails: no automatic or legacy rules, no
    // statistics, and the address searched for as itself, as in the search without Inspect.
    // So the rows are PHP's answer to that search (recorded with configd up) less what
    // configd listed.
    let rows = body["rows"].as_array().unwrap();
    assert!(
        rows.iter().all(|row| row["evaluations"].is_null()),
        "{rows:?}"
    );
    let plain: Value =
        serde_json::from_str(&configd_answer("firewall_filter_search_address_plain")).unwrap();
    let wanted: Vec<&str> = plain["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["legacy"].is_null() && row["is_automatic"].is_null())
        .filter_map(|row| row["description"].as_str())
        .collect();
    let found: Vec<&str> = rows
        .iter()
        .filter_map(|row| row["description"].as_str())
        .collect();
    // 26.7.10 searches before it adds the alias details, so the address, which only an
    // alias' summary held, finds no rule at all (PHP's own answer is empty too).
    assert!(wanted.is_empty(), "{wanted:?}");
    assert_eq!(found, wanted);
}

/// 26.7.10's `/ui/diagnostics/firewall/rule_lookup` (in place of firewall_rule_lookup.php):
/// each recorded lookup answers PHP's status and `Location`: an MVC rule to the rules page
/// searching for it, a legacy rule with a `ref` to its page, anything else a 404 (a POST
/// without its token is refused first).
#[tokio::test]
async fn the_rule_lookup_redirects_as_php_does() {
    let lab = rules_lab();
    // configd's `filter list non_mvc_rules` as recorded on the box.
    crate::lab::replay(&lab, |name| name == "firewall_filter_configd_non_mvc").await;
    let (session, token) =
        crate::lab::sign_in(&lab.router, "root", crate::lab::ROOT_PASSWORD).await;
    let mut checked = 0;
    for name in [
        "mvc",
        "antilockout",
        "default_deny",
        "dhcp",
        "unknown",
        "empty",
        "none",
        "array",
        "post",
    ] {
        let name = format!("firewall_filter_lookup_{name}");
        let cases: Value = serde_json::from_str(
            &std::fs::read_to_string(crate::lab::testdata("http/cases.json")).unwrap(),
        )
        .unwrap();
        let case = cases
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"] == name.as_str())
            .unwrap()
            .clone();
        let php = crate::lab::recording(&name);
        let method = case["method"].as_str().unwrap();
        let mut headers = vec![("cookie", format!("ferrowall_session={session}"))];
        if method == "POST" {
            headers.push(("content-type", "application/json".into()));
            headers.push(("x-csrftoken", token.clone()));
        }
        let answer = crate::lab::send(
            &lab.router,
            method,
            case["path"].as_str().unwrap(),
            &headers,
            case["body"].as_str().unwrap_or(""),
        )
        .await;
        assert_eq!(serde_json::json!(answer.status), php["status"], "{name}");
        assert_eq!(
            answer.location.as_deref(),
            php["location"].as_str(),
            "{name}"
        );
        checked += 1;
    }
    assert_eq!(checked, 9);
}
