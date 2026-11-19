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
