//! A user with `user-config-readonly` saves nothing through a legacy page: `write_config()`
//! refuses such a user, and ferrowall refuses the save outright (no write, no steps) rather
//! than run the steps and say it was applied, as the stock page goes on to do.

use serde_json::{json, Value};

use crate::lab::LIMITED_PASSWORD;
use crate::legacy::{config, form, lab, pluginctl_log, post, testdata};

const REFUSED: &str = "User readonly denied for write access (user-config-readonly set)";

async fn refused(page: &str, case: &Value, body: &Value) {
    let lab = lab(case);
    let before = config(&lab);
    let sent = lab.configd.sent().len();
    let (status, answer) = post(&lab, page, "readonly", LIMITED_PASSWORD, body, true).await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(
        answer,
        json!({"result": "failed", "input_errors": [REFUSED]}),
        "{page}"
    );
    assert_eq!(config(&lab), before, "{page}");
    assert!(pluginctl_log(&lab).is_empty(), "{page}");
    let after = lab.configd.sent();
    assert!(
        // Reads (the reporter's header) may run; no step does.
        !after[sent..]
            .iter()
            .any(|event| event.starts_with("ferrowall configure")
                || event.contains("upload")
                || event.contains("reload")
                || event.contains("restart")),
        "{page}: {:?}",
        &after[sent..]
    );
}

#[tokio::test]
async fn a_readonly_user_cannot_save() {
    for (page, case) in [
        ("system_general.php", "general_hostname.json"),
        ("system_advanced_admin.php", "admin_flags.json"),
        ("system_advanced_misc.php", "misc_powerd.json"),
    ] {
        let case = testdata(case);
        refused(
            &format!("/ferrowall/www/{page}"),
            &case,
            &form(&case["posted"]),
        )
        .await;
    }
    // The reporter's `yes` would store the contact address.
    let case = testdata("misc_unchanged.json");
    refused(
        "/ferrowall/www/crash_reporter.php",
        &case,
        &json!({"Submit": "yes", "Email": "me@example.org", "Desc": "words"}),
    )
    .await;
}

/// 26.7.10: setting up a backup provider saves through the MVC config, which doesn't check
/// `user-config-readonly`, so the page refuses such a user itself, before the helper.
#[tokio::test]
async fn a_readonly_user_cannot_set_up_a_backup_provider() {
    let case = testdata("backup_count.json");
    let lab = lab(&case);
    lab.configd.handle(|action| {
        action.starts_with("ferrowall backup 'providers' ").then(|| {
            json!([{"id": "lab", "name": "Lab", "fields": [{"name": "enabled", "type": "checkbox"}]}])
                .to_string()
        })
    });
    let before = config(&lab);
    let (status, answer) = post(
        &lab,
        "/ferrowall/www/diag_backup.php",
        "readonly",
        LIMITED_PASSWORD,
        &json!({"setup_lab": "Setup/Test Lab", "lab_enabled": "on"}),
        true,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        answer,
        json!({"result": "failed", "input_errors": ["You do not have the permission to perform this action."]})
    );
    assert_eq!(config(&lab), before);
    assert!(!lab
        .configd
        .sent()
        .iter()
        .any(|event| event.starts_with("ferrowall backup 'setup'")));
}
