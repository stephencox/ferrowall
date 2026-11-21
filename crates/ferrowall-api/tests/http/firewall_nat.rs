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
        31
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
        27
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
    // for each new rule, and each add is a request of its own; the forged creation stamp was dropped.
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
    let forged = rule("rec_rdr created");
    assert_eq!(text(forged, "created/username"), "root");
    assert_eq!(
        text(forged, "created/description"),
        "/api/api.php made changes"
    );
}

#[tokio::test]
async fn the_source_nat_list_follows_the_mode() {
    let recorded: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/goldens/firewall_rules.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let layouts = [
        ("lab", ""),
        ("dhcp wan", "<wan><enable>1</enable><if>vtnet1</if><ipaddr>dhcp</ipaddr></wan>"),
        (
            "static wan with a gateway, an opt",
            "<wan><enable>1</enable><if>vtnet1</if><descr>Uplink</descr><ipaddr>198.51.100.2</ipaddr><gateway>WAN_GW</gateway></wan><opt1><if>vtnet2</if><ipaddr>192.0.2.1</ipaddr></opt1>",
        ),
        (
            "pppoe and an OpenVPN with a gateway",
            "<wan><if>pppoe0</if><ipaddr>pppoe</ipaddr></wan><opt3><if>ovpns1</if><ipaddr>10.8.0.1</ipaddr><gateway>VPN_GW</gateway></opt3><opt4><if>vtnet3</if><ipaddr>dhcp6</ipaddr></opt4><opt5><if>vtnet4</if><ipaddr>none</ipaddr><gateway>none</gateway></opt5>",
        ),
    ];
    for (name, extra) in layouts {
        let expected = recorded["automatic_outbound"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry[0] == name)
            .map(|entry| entry[1].clone())
            .unwrap();
        for mode in ["automatic", "hybrid", "advanced", "disabled"] {
            let lab = rules_lab();
            let path = lab.dir.path().join("config.xml");
            let mut config = ferrowall_model::Config::open(&path).unwrap();
            let added = ferrowall_model::Document::parse(&format!("<x>{extra}</x>")).unwrap();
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
            // The automatic rows, as PHP made them for this layout, without what the search
            // adds to every row.
            let automatic: Vec<Value> = rows
                .iter()
                .filter(|row| row["is_automatic"] == json!(true))
                .map(|row| {
                    let mut row = row.as_object().unwrap().clone();
                    row.retain(|key, _| {
                        key != "category_colors" && !key.starts_with("alias_meta_")
                    });
                    Value::Object(row)
                })
                .collect();
            let shown = matches!(mode, "automatic" | "hybrid");
            let wanted = if shown { expected.clone() } else { json!([]) };
            assert_eq!(Value::Array(automatic), wanted, "{name}, {mode}");
            let manual = rows
                .iter()
                .any(|row| row["description"] == json!("lab_snat"));
            assert_eq!(
                manual,
                matches!(mode, "hybrid" | "advanced"),
                "{name}, {mode}"
            );
        }
    }
}
