//! Firewall: NAT: One-to-One and NPTv6 (`Firewall/Api/OneToOneController.php`,
//! `NptController.php` and their `FilterBaseController.php`), against the stock API's
//! sequences recorded on the throwaway VM (`firewall_nat_`) from the rules lab: lists by
//! category, copies, adds and refusals, toggles, the log flag, moves (a wide gap, a gap of
//! one, the first place), the CSV round trip, deletes, the select options and Apply.

use serde_json::{json, Value};

use crate::lab::{lab_with, replay, send, sign_in, with_rules_lab, Lab, ROOT_PASSWORD};

const ONE_TO_ONE: &str = "bdc0bd57-bf67-49bb-9505-aa1d716307c8";

fn rules_lab() -> Lab {
    let lab = lab_with(&[]);
    with_rules_lab(&lab);
    lab.configd.answer("filter reload skip_alias", "OK\n\n");
    lab
}

fn document(lab: &Lab) -> ferrowall_model::Document {
    ferrowall_model::Config::open(&lab.dir.path().join("config.xml"))
        .unwrap()
        .document
}

/// Each One-to-One rule's description and sequence, in stored order.
fn one_to_one_rules(lab: &Lab) -> Vec<(String, String)> {
    document(lab)
        .find("//OPNsense/Firewall/Filter/onetoone/rule")
        .iter()
        .map(|rule| {
            let text = |name: &str| rule.child(name).map(ferrowall_model::Element::text);
            (
                text("description").unwrap_or_default(),
                text("sequence").unwrap_or_default(),
            )
        })
        .collect()
}

#[tokio::test]
async fn one_to_one_and_npt_answer_like_php_in_sequence() {
    let lab = rules_lab();
    assert_eq!(
        replay(&lab, |name| name.starts_with("firewall_nat_")).await,
        83
    );
    assert!(lab
        .configd
        .sent()
        .iter()
        .any(|event| event == "filter reload skip_alias"));
}

#[tokio::test]
async fn moving_a_nat_rule_renumbers_as_php_does() {
    let lab = rules_lab();
    // Up to the move of the third rule into a gap of one, as recorded.
    let moves = |name: &str| {
        name.starts_with("firewall_nat_one_to_one_")
            && !name.contains("upload")
            && !name.contains("del")
            && !name.contains("download")
    };
    assert_eq!(replay(&lab, moves).await, 30);
    // PHP's answer to the search after the moves lists these: the first move put the new
    // rule halfway from 1 (50), the tight one put the third after it (100) and the seeded
    // one, which was in its way, 50 further (150).
    let rules = one_to_one_rules(&lab);
    let sequence = |description: &str| {
        rules
            .iter()
            .find(|(found, _)| found == description)
            .map(|(_, sequence)| sequence.clone())
    };
    assert_eq!(sequence("rec_binat edited").as_deref(), Some("50"));
    assert_eq!(sequence("rec_third").as_deref(), Some("100"));
    assert_eq!(sequence("lab_binat").as_deref(), Some("150"));
}

#[tokio::test]
async fn hostile_nat_requests_answer_as_php_does() {
    let lab = rules_lab();
    let before = document(&lab).to_xml();
    let hostile = [
        "firewall_nat_one_to_one_log_two",
        "firewall_nat_one_to_one_log_shell",
        "firewall_nat_one_to_one_log_unknown",
        "firewall_nat_one_to_one_log_get",
        "firewall_nat_one_to_one_get_unknown",
        "firewall_nat_one_to_one_del_unknown",
        "firewall_nat_one_to_one_add_get",
        "firewall_nat_npt_log_two",
        "firewall_nat_npt_log_shell",
        "firewall_nat_apply_get",
    ];
    assert_eq!(replay(&lab, |name| hostile.contains(&name)).await, 10);
    // A log value the field refuses fails the save; nothing reaches the config, and the
    // value never reaches configd.
    assert_eq!(document(&lab).to_xml(), before);
    assert!(!lab.configd.sent().iter().any(|event| event.contains("id")));
}

#[tokio::test]
async fn a_nat_csv_round_trip_matches_php() {
    let lab = rules_lab();
    // Every case but the deletes, so the uploads' results stay in the config.
    assert_eq!(
        replay(&lab, |name| name.starts_with("firewall_nat_")
            && !name.contains("_del"))
        .await,
        75
    );
    // As PHP's searches after the uploads list them: each upload updated the new rule by its
    // @uuid (the category by name, the unknown one dropped), and the records PHP refused (an
    // empty sequence, a mismatched subnet, a bad @uuid) were left out.
    let doc = document(&lab);
    let category = "17a36811-f22a-4bd4-aa9e-157af0447e76";
    for section in ["onetoone", "npt"] {
        let rules = doc.find(&format!("//OPNsense/Firewall/Filter/{section}/rule"));
        let text = |rule: &ferrowall_model::Element, name: &str| {
            rule.child(name)
                .map(ferrowall_model::Element::text)
                .unwrap_or_default()
        };
        let names: Vec<String> = rules.iter().map(|rule| text(rule, "description")).collect();
        let edited = rules
            .iter()
            .find(|rule| text(rule, "description") == "uploaded edit")
            .unwrap_or_else(|| panic!("{section}: {names:?}"));
        assert_eq!(text(edited, "categories"), category, "{section}");
        assert!(
            names
                .iter()
                .all(|name| !name.starts_with("uploaded bad") && name != "uploaded new"),
            "{section}: {names:?}"
        );
    }
}

#[tokio::test]
async fn the_select_options_match_php() {
    let lab = rules_lab();
    assert_eq!(
        replay(&lab, |name| name.ends_with("_options")
            && name.starts_with("firewall_nat_"))
        .await,
        2
    );
}

#[tokio::test]
async fn a_copy_is_numbered_after_the_last_rule() {
    let lab = rules_lab();
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        &format!("/api/firewall/one_to_one/get_rule/{ONE_TO_ONE}?fetchmode=copy"),
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    let body: Value = serde_json::from_str(&answer.body).unwrap();
    // PHP answers the sequence as a number, the highest plus 100.
    assert_eq!(body["rule"]["sequence"], json!(200));
    assert_eq!(body["rule"]["description"], json!("lab_binat"));
}
