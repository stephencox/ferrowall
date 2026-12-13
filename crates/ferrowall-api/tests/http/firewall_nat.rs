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
        87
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
    // PHP's answer to the search after the moves lists these (26.7.10): the first move put
    // the new rule at the start (1, the gap before the first rule fits it), the tight one
    // the third right after it (2), and the seeded one, which was in the way, 50 on (51).
    let rules = one_to_one_rules(&lab);
    let sequence = |description: &str| {
        rules
            .iter()
            .find(|(found, _)| found == description)
            .map(|(_, sequence)| sequence.clone())
    };
    assert_eq!(sequence("rec_binat edited").as_deref(), Some("1"));
    assert_eq!(sequence("rec_third").as_deref(), Some("2"));
    assert_eq!(sequence("lab_binat").as_deref(), Some("51"));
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
    // Every case but the deletes, so the uploads' results stay in the config (and the model
    // get/set cases, recorded after them).
    assert_eq!(
        replay(&lab, |name| name.starts_with("firewall_nat_")
            && !name.contains("_del")
            && !name.contains("_model_"))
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
async fn a_copy_is_numbered_after_its_rule() {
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
    // PHP answers the sequence as a number: 26.7.10 the rule's own plus 1 (was the highest
    // plus 100).
    assert_eq!(body["rule"]["sequence"], json!(101));
    assert_eq!(body["rule"]["description"], json!("lab_binat"));
}

/// The stamps' times (`%0.2f` of now) masked: they differ from run to run.
fn stamp_times(text: &str) -> String {
    regex::Regex::new(r#""((?:created\.|updated\.)?time)":"[0-9]+\.[0-9]{2}""#)
        .unwrap()
        .replace_all(text, r#""$1":"<time>""#)
        .into_owned()
}

#[tokio::test]
async fn source_nat_answers_like_php_in_sequence() {
    let lab = rules_lab();
    assert_eq!(
        replay(&lab, |name| name.starts_with("firewall_snat_")).await,
        32
    );
    // The last mode set (hybrid) went to the legacy outbound section.
    let doc = document(&lab);
    let mode = doc.find("nat/outbound/mode");
    assert_eq!(
        mode.first().map(|mode| mode.text()).as_deref(),
        Some("hybrid")
    );
}

#[tokio::test]
async fn destination_nat_answers_like_php_in_sequence() {
    let lab = rules_lab();
    assert_eq!(
        crate::lab::replay_masked(&lab, |name| name.starts_with("firewall_dnat_"), stamp_times)
            .await,
        29
    );
}

#[tokio::test]
async fn new_port_forwards_number_as_php_numbers_them() {
    let lab = rules_lab();
    let adds = |name: &str| {
        name.starts_with("firewall_dnat_")
            && (name.contains("get_rule") || name.starts_with("firewall_dnat_add"))
    };
    assert_eq!(crate::lab::replay_masked(&lab, adds, stamp_times).await, 7);
    // As PHP numbered them: the counter starts at the highest stored (200) and goes up 100
    // for each new rule, and each add is a request of its own.
    let doc = document(&lab);
    let rules = doc.find("nat/rule");
    let rule = |description: &str| {
        rules
            .iter()
            .find(|rule| {
                rule.child("descr")
                    .map(ferrowall_model::Element::text)
                    .as_deref()
                    == Some(description)
            })
            .copied()
            .unwrap_or_else(|| panic!("{description}"))
    };
    let text = |rule: &ferrowall_model::Element, path: &str| {
        path.split('/')
            .try_fold(rule, |element, name| element.child(name))
            .map(ferrowall_model::Element::text)
            .unwrap_or_default()
    };
    assert_eq!(text(rule("rec_rdr"), "sequence"), "300");
    assert_eq!(text(rule("rec_rdr created"), "sequence"), "400");
    // 26.7.10: the stamp is the rule's `audit` (base64 JSON), by "<user>@<address>"; the
    // posted `created` reaches nothing (a volatile JsonAuditField takes no value).
    let forged = rule("rec_rdr created");
    let audit: Value = {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(text(forged, "audit"))
            .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    };
    let username = audit["created"]["username"].as_str().unwrap_or_default();
    assert!(username.starts_with("root@"), "{audit}");
    assert_eq!(audit["created"]["description"], "/api/api.php made changes");
    assert_eq!(text(forged, "created/username"), "");
}

/// 26.7.10's automatic rows come from configd's `filter list automatic_source_nat`: an
/// ISAKMP and a catch-all rule per interface, from its networks, named by the interface's
/// description (an empty `<descr/>` stays empty, upstream row B2; an interface the config
/// lacks is its key in capitals); shown in the automatic and hybrid modes only.
#[tokio::test]
async fn the_source_nat_list_follows_the_mode() {
    for mode in ["automatic", "hybrid", "advanced", "disabled"] {
        let lab = rules_lab();
        lab.configd.answer(
            "filter list automatic_source_nat",
            r#"{"pf":{"wan":{"lan":"LAN net","lo0":"Loopback net"},"opt7":{"lan":"LAN net"},"opt8":{}}}"#,
        );
        let path = lab.dir.path().join("config.xml");
        let mut config = ferrowall_model::Config::open(&path).unwrap();
        let added = ferrowall_model::Document::parse(
            "<x><wan><if>vtnet1</if><descr>Uplink</descr></wan><opt7><if>vtnet2</if><descr/></opt7></x>",
        )
        .unwrap();
        let interfaces = config.document.find_or_create("interfaces");
        interfaces.children.extend(
            added
                .root
                .elements()
                .cloned()
                .map(ferrowall_model::Node::Element),
        );
        config
            .document
            .find_or_create("nat/outbound/mode")
            .set_text(mode);
        std::fs::write(&path, config.document.to_xml()).unwrap();
        let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
        let answer = send(
            &lab.router,
            "GET",
            "/api/firewall/source_nat/search_rule",
            &[("cookie", format!("ferrowall_session={session}"))],
            "",
        )
        .await;
        let body: Value = serde_json::from_str(&answer.body).unwrap();
        let rows = body["rows"].as_array().unwrap();
        let automatic: Vec<(String, String, String, String)> = rows
            .iter()
            .filter(|row| row["is_automatic"] == json!(true))
            .map(|row| {
                let text = |key: &str| row[key].as_str().unwrap_or_default().to_string();
                (
                    text("uuid"),
                    text("%interface"),
                    text("source_net"),
                    text("sequence"),
                )
            })
            .collect();
        let shown = matches!(mode, "automatic" | "hybrid");
        let row = |uuid: &str, descr: &str, net: &str, sequence: &str| {
            (
                uuid.to_string(),
                descr.to_string(),
                net.to_string(),
                sequence.to_string(),
            )
        };
        let wanted = if shown {
            vec![
                row("automatic_isakmp_wan", "Uplink", "lan,lo0", "1"),
                row("automatic_wan", "Uplink", "lan,lo0", "2"),
                row("automatic_isakmp_opt7", "", "lan", "3"),
                row("automatic_opt7", "", "lan", "4"),
                row("automatic_isakmp_opt8", "OPT8", "", "5"),
                row("automatic_opt8", "OPT8", "", "6"),
            ]
        } else {
            Vec::new()
        };
        assert_eq!(automatic, wanted, "{mode}");
        let isakmp = rows
            .iter()
            .find(|row| row["uuid"] == "automatic_isakmp_wan");
        if let Some(isakmp) = isakmp {
            assert_eq!(isakmp["destination_port"], "500");
            assert_eq!(isakmp["staticnatport"], "1");
            assert!(isakmp.get("target").is_none(), "{isakmp}");
        }
        let manual = rows
            .iter()
            .any(|row| row["description"] == json!("lab_snat"));
        assert_eq!(manual, matches!(mode, "hybrid" | "advanced"), "{mode}");
    }
}

/// The Filter model's three option lists (diverts and both gateway lists) are asked
/// together when it loads, and the answer is still the stock GUI's. Loading the model takes
/// longer than `together`'s margin in a debug build, so this counts the actions configd
/// answered at once rather than timing them.
#[tokio::test]
async fn the_filter_models_options_are_asked_together() {
    let lab = rules_lab();
    replay(&lab, |name| name == "firewall_snat_configd_automatic").await;
    lab.advance(5000);
    lab.configd.delay(200);
    let before = lab.configd.sent().len();
    assert_eq!(replay(&lab, |name| name == "firewall_snat_get").await, 1);
    let sent = lab.configd.sent()[before..].to_vec();
    for action in [
        "filter list diverts",
        "interface gateways list -g",
        "interface gateways list",
    ] {
        assert!(sent.iter().any(|sent| sent == action), "{action}: {sent:?}");
    }
    assert_eq!(lab.configd.most_at_once(), 3, "{sent:?}");
}
