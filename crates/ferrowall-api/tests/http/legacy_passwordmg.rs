//! Lobby › Password (`www/system_usermanager_passwordmg.php`) against the stock page's saves
//! and refusals recorded on the throwaway VM (tools/goldens/legacy.sh, `passwordmg_`; the
//! hashes, seeds and change times masked). The saves run as `limited` (given the page by a
//! replace), whose account has no shell: a root password change would change the guest's
//! own root login. Each save is compared by what it left in the user's entry (the lab's user
//! entries hold fewer fields than the guest's), the new hash checked against the password.

use serde_json::{json, Value};

use crate::lab::{send, sign_in, Lab, LIMITED_PASSWORD, ROOT_PASSWORD};
use crate::legacy::{changes, config, form, lab, post, recordings};

const PAGE: &str = "/ferrowall/www/system_usermanager_passwordmg.php";

fn password_of(user: &str) -> &'static str {
    if user == "root" {
        ROOT_PASSWORD
    } else {
        LIMITED_PASSWORD
    }
}

/// What a save left in `name`'s entry, as the recordings mask it: the language (absent or
/// its text), the OTP seed, the change time and the hash.
fn summary(entry: &Value) -> Value {
    let children = entry["children"].as_array().unwrap();
    let find = |tag: &str| {
        children
            .iter()
            .find(|pair| pair[0] == tag)
            .map(|pair| pair[1]["text"].as_str().unwrap().to_string())
    };
    let masked = |tag: &str, mask: &str| {
        find(tag).map(|text| {
            if text.is_empty() {
                text
            } else {
                mask.to_string()
            }
        })
    };
    json!({
        "language": find("language"),
        "otp_seed": masked("otp_seed", "masked-seed").unwrap_or_default(),
        "pwd_changed_at": masked("pwd_changed_at", "masked-time").unwrap_or_default(),
    })
}

/// The recorded entry of `name` after the case, from its changes.
fn recorded_entry(case: &Value, name: &str) -> Option<Value> {
    case["changes"]["system"]["user"]
        .as_array()?
        .iter()
        .find(|entry| {
            entry["children"]
                .as_array()
                .unwrap()
                .iter()
                .any(|pair| pair[0] == "name" && pair[1]["text"] == name)
        })
        .cloned()
}

/// `name`'s entry in the lab's config, as the recorder writes an element.
fn lab_entry(lab: &Lab, name: &str) -> Value {
    let doc = ferrowall_model::Document::parse(&config(lab)).unwrap();
    let entry = doc
        .root
        .child("system")
        .unwrap()
        .children_named("user")
        .find(|user| user.child("name").unwrap().text() == name)
        .unwrap()
        .clone();
    crate::legacy::node(&entry)
}

fn stored_hash(lab: &Lab, name: &str) -> String {
    let entry = lab_entry(lab, name);
    entry["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|pair| pair[0] == "password")
        .map(|pair| pair[1]["text"].as_str().unwrap().to_string())
        .unwrap()
}

fn posted(case: &Value, name: &str) -> String {
    case["posted"]
        .as_array()
        .unwrap()
        .iter()
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].as_str().unwrap().to_string())
        .unwrap_or_default()
}

#[tokio::test]
async fn passwordmg_saves_like_php() {
    let mut checked = 0;
    for (name, case) in recordings("passwordmg_") {
        let user = case["user"].as_str().unwrap();
        if !case["savemsg"].is_string() || user == "readonly" {
            continue;
        }
        let lab = lab(&case);
        let before = config(&lab);
        let sent = lab.configd.sent().len();
        let (status, answer) = post(
            &lab,
            PAGE,
            user,
            password_of(user),
            &form(&case["posted"]),
            true,
        )
        .await;
        assert_eq!(status, 200, "{name}");
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(answer["savemsg"], case["savemsg"], "{name}");
        let after = config(&lab);
        let ours = changes(&before, &after);
        // Nothing outside the users' entries.
        let sections: Vec<&String> = ours.as_object().unwrap().keys().collect();
        assert!(
            sections.iter().all(|section| *section == "system"),
            "{name}: {ours}"
        );
        let expected = summary(&recorded_entry(&case, user).unwrap());
        assert_eq!(summary(&lab_entry(&lab, user)), expected, "{name}");
        let new = posted(&case, "passwordfld1");
        let syncs: Vec<String> = lab.configd.sent()[sent..]
            .iter()
            .filter(|event| event.starts_with("auth sync user"))
            .cloned()
            .collect();
        if new.is_empty() {
            assert!(syncs.is_empty(), "{name}: {syncs:?}");
        } else {
            assert!(
                ferrowall_api::auth::password::verify(&new, &stored_hash(&lab, user)),
                "{name}: the new password"
            );
            assert_eq!(syncs, vec![format!("auth sync user '{user}'")], "{name}");
        }
        checked += 1;
    }
    assert_eq!(checked, 3);
}

#[tokio::test]
async fn passwordmg_refusals_are_phps() {
    let mut checked = 0;
    for (name, case) in recordings("passwordmg_") {
        if case["input_errors"].as_array().unwrap().is_empty() {
            continue;
        }
        let user = case["user"].as_str().unwrap();
        let lab = lab(&case);
        let before = config(&lab);
        let (_, answer) = post(
            &lab,
            PAGE,
            user,
            password_of(user),
            &form(&case["posted"]),
            true,
        )
        .await;
        assert_eq!(answer["result"], "failed", "{name}");
        assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        assert_eq!(config(&lab), before, "{name}: nothing written");
        checked += 1;
    }
    assert_eq!(checked, 4);
}

#[tokio::test]
async fn the_otp_seed_is_written_for_a_permitted_user_only() {
    for (name, case) in recordings("passwordmg_otp_") {
        let lab = lab(&case);
        let before = config(&lab);
        let (_, mut answer) = post(
            &lab,
            PAGE,
            "root",
            ROOT_PASSWORD,
            &form(&case["posted"]),
            true,
        )
        .await;
        // Every legacy answer carries the steps that failed (none here).
        assert_eq!(answer["failed_steps"], json!([]), "{name}");
        answer.as_object_mut().unwrap().shift_remove("failed_steps");
        if case["answer"]["status"] == "ok" {
            let seed = answer["otp_seed"].as_str().unwrap().to_string();
            assert_eq!(seed.len(), 32, "{name}");
            assert!(seed
                .bytes()
                .all(|byte| b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".contains(&byte)));
            let masked =
                serde_json::from_str::<Value>(&answer.to_string().replace(&seed, "masked-seed"))
                    .unwrap();
            // The lab's host name is the guest's.
            assert_eq!(masked, case["answer"], "{name}");
            assert!(
                config(&lab).contains(&format!("<otp_seed>{seed}</otp_seed>")),
                "{name}"
            );
        } else {
            assert_eq!(answer, case["answer"], "{name}");
            assert_eq!(config(&lab), before, "{name}");
        }
    }
}

async fn page(lab: &Lab, user: &str, password: &str) -> Value {
    let (session, _) = sign_in(&lab.router, user, password).await;
    let answer = send(
        &lab.router,
        "GET",
        PAGE,
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    serde_json::from_str(&answer.body).unwrap()
}

/// The form as the stock page fills it: the user's language (root's empty, deutsch's own),
/// and the seed button only with `user_allow_gen_token` naming one of the user's groups.
#[tokio::test]
async fn the_page_is_the_users_own() {
    let case = &recordings("passwordmg_unchanged")[0].1;
    let lab = lab(case);
    let root = page(&lab, "root", ROOT_PASSWORD).await;
    assert_eq!(root["pconfig"]["language"], json!(posted(case, "language")));
    assert_eq!(root["user_allow_gen_token"], false);
    assert_eq!(root["savemsg"], Value::Null);
    let seeded = &recordings("passwordmg_otp_seed")[0].1;
    let lab = crate::legacy::lab(seeded);
    assert_eq!(
        page(&lab, "root", ROOT_PASSWORD).await["user_allow_gen_token"],
        true
    );
}

/// A password the policy refuses at sign-in: the page says so first, and a saved new
/// password ends the forced change (the session may then open other pages).
#[tokio::test]
async fn a_forced_change_shows_stocks_notice_first() {
    let case = &recordings("passwordmg_policy")[0].1;
    let mut forced = case.clone();
    // A policy of 13 characters: limited's own (12) must change at sign-in.
    forced["replace"][0][1] = json!(case["replace"][0][1]
        .as_str()
        .unwrap()
        .replace("<password_policy_length>10<", "<password_policy_length>13<"));
    let lab = lab(&forced);
    let (session, token) = sign_in(&lab.router, "limited", LIMITED_PASSWORD).await;
    let cookie = format!("ferrowall_session={session}");
    let get = send(&lab.router, "GET", PAGE, &[("cookie", cookie.clone())], "").await;
    let body: Value = serde_json::from_str(&get.body).unwrap();
    assert_eq!(
        body["savemsg"],
        "Your password does not match the selected security policies. Please provide a new one."
    );
    let new = "a-much-longer-lab-pw";
    let saved = send(
        &lab.router,
        "POST",
        PAGE,
        &[
            ("cookie", cookie.clone()),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        &json!({"passwordfld0": LIMITED_PASSWORD, "passwordfld1": new, "passwordfld2": new, "language": "", "save": "Save"})
            .to_string(),
    )
    .await;
    let saved: Value = serde_json::from_str(&saved.body).unwrap();
    assert_eq!(saved["result"], "saved", "{saved}");
    let again = send(&lab.router, "GET", PAGE, &[("cookie", cookie)], "").await;
    let body: Value = serde_json::from_str(&again.body).unwrap();
    assert_eq!(body["savemsg"], Value::Null);
}

/// A read-only user saves nothing (ferrowall refuses outright, as for every legacy page;
/// stock redirects with its saved message while `write_config()` writes nothing).
#[tokio::test]
async fn a_readonly_user_saves_nothing() {
    let case = &recordings("passwordmg_readonly")[0].1;
    assert_eq!(case["changes"], json!({}));
    let lab = lab(case);
    let before = config(&lab);
    let (_, answer) = post(
        &lab,
        PAGE,
        "readonly",
        LIMITED_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    assert_eq!(
        answer,
        json!({"result": "failed", "input_errors": ["User readonly denied for write access (user-config-readonly set)"]})
    );
    assert_eq!(config(&lab), before);
}

/// `checkPolicy()`'s refusals are gettext()'s, so a German user reads them in German (the
/// golden's own translations; the length's number put in after).
#[tokio::test]
async fn the_policy_refusals_are_in_the_users_language() {
    let case = &recordings("passwordmg_policy")[0].1;
    let mut german = case.clone();
    // deutsch given the page as limited is in the recording.
    german["replace"]
        .as_array_mut()
        .unwrap()
        .push(json!([
            "<priv>page-diagnostics-backup-restore,page-system-cron</priv>",
            "<priv>page-diagnostics-backup-restore,page-system-cron,page-system-usermanager-passwordmg</priv>"
        ]));
    let lab = lab(&german);
    let golden: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/goldens/gettext.php.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let translated = |msgid: &str| golden[msgid].as_str().unwrap_or(msgid).to_string();
    let body = json!({"passwordfld0": LIMITED_PASSWORD, "passwordfld1": "short-pw", "passwordfld2": "short-pw", "language": "de_DE", "save": "Save"});
    let (_, answer) = post(&lab, PAGE, "deutsch", LIMITED_PASSWORD, &body, true).await;
    let expected = translated("Password must have at least %d characters").replace("%d", "10");
    assert_ne!(
        expected, "Password must have at least 10 characters",
        "the golden has it in German"
    );
    assert_eq!(answer["input_errors"], json!([expected]));
}
