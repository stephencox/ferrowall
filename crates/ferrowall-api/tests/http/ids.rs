//! Services: Intrusion Detection's API (`IDS/Api/{Settings,Service}Controller.php`) against
//! the stock answers recorded on the throwaway VM in the `ids` state (tools/goldens/
//! recipes.txt: opt1, the lab's rules installed, two alert logs, suricata stopped), each
//! with configd's answers recorded just before it: the installed rules with the
//! adjustments laid over them (filters, phrase, sort, page, PHP's TypeError), a rule's
//! details, the metadata, the rulesets and their properties, the rule toggles (setRule's
//! enabled 0 flipping), the user rules, policies and adjustments, and the service: rule
//! reload, alerts, alert logs, and the first reconfigure (its update cron job).

use crate::lab::{lab_with, replay_masked, with_ids_lab, Lab};

fn ids_lab() -> Lab {
    let lab = lab_with(&[]);
    with_ids_lab(&lab);
    // What the service asks besides the recorded answers.
    lab.configd.answer("template reload OPNsense/IDS", "OK");
    lab.configd.answer("ids install rules", "OK");
    lab.configd.answer("'ids' start", "OK");
    lab
}

/// The root password as http.sh masks it everywhere.
fn root_masked(text: &str) -> String {
    text.replace(crate::lab::ROOT_PASSWORD, "<secret>")
}

#[tokio::test]
async fn the_ids_settings_answer_like_php_in_sequence() {
    let lab = ids_lab();
    let checked = replay_masked(&lab, |name| name.starts_with("ids_settings_"), root_masked).await;
    assert_eq!(checked, 45);
}

#[tokio::test]
async fn the_ids_service_answers_like_php_in_sequence() {
    let lab = ids_lab();
    let checked = replay_masked(&lab, |name| name.starts_with("ids_service_"), root_masked).await;
    assert_eq!(checked, 14);
}

/// A GET as root, its status and body.
async fn get(lab: &Lab, path: &str) -> (u16, String, Option<String>) {
    let (session, _) = crate::lab::sign_in(&lab.router, "root", crate::lab::ROOT_PASSWORD).await;
    let answer = crate::lab::send(
        &lab.router,
        "GET",
        path,
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    (answer.status, answer.body, answer.content_type)
}

async fn post(lab: &Lab, path: &str) -> String {
    let (session, token) =
        crate::lab::sign_in(&lab.router, "root", crate::lab::ROOT_PASSWORD).await;
    crate::lab::send(
        &lab.router,
        "POST",
        path,
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        "{}",
    )
    .await
    .body
}

/// Over 100 adjustments: the advice, its link written as the controller writes it (its own
/// json_encode(), not escaped as an action's answer is).
#[tokio::test]
async fn more_than_a_hundred_adjustments_get_the_policy_advice() {
    let lab = ids_lab();
    let path = lab.dir.path().join("config.xml");
    let config = std::fs::read_to_string(&path).unwrap();
    let mut rules = String::new();
    for sid in 0..101 {
        rules.push_str(&format!(
            "<rule uuid=\"00000000-0000-4000-8000-{sid:012}\"><sid>{}</sid><enabled>0</enabled><action>alert</action></rule>",
            8_000_000 + sid
        ));
    }
    let stored = regex::Regex::new(r"(?s)(<IDS[^>]*>\s*)<rules>.*?</rules>").unwrap();
    let config = stored.replacen(&config, 1, format!("${{1}}<rules>{rules}</rules>"));
    std::fs::write(&path, config.as_ref()).unwrap();
    let (status, body, content_type) = get(&lab, "/api/ids/settings/check_policy_rule").await;
    assert_eq!(status, 200);
    assert_eq!(
        content_type.as_deref(),
        Some("application/json; charset=UTF-8")
    );
    assert_eq!(
        body,
        r#"{"status":"warning","count":101,"message":"We strongly advise to use policies instead of single rule based changes to limit the size of the configuration. A list of all manual changes can be revised in the policy editor (available <a href='\/ui\/ids\/policy#rules'> here <\/a>)"}"#
    );
}

/// `update_rules` reaches out (`ids update` downloads rules), so it is never recorded: its
/// answer passed on untrimmed, and with `wait` the detached job's id.
#[tokio::test]
async fn update_rules_passes_on_configds_answer() {
    let lab = ids_lab();
    lab.configd.answer("ids update", "OK\n\n");
    assert_eq!(
        post(&lab, "/api/ids/service/update_rules").await,
        r#"{"status":"OK\n\n"}"#
    );
    let sent = lab.configd.sent();
    assert_eq!(
        &sent[sent.len() - 2..],
        ["template reload OPNsense/IDS", "ids update"]
    );
}
