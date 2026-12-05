//! Services: Captive Portal's vouchers (`CaptivePortal/Api/VoucherController.php`) against
//! the stock answers recorded on the throwaway VM in the `portal` state (the voucher server
//! labvouchers, its group labgroup). They go through the port's helper, which answers as
//! PHP's Voucher provider does: the replay's helper answers with what stock's controller
//! answered for the same request, so what is checked here is the controller's own part (its
//! checks, wrappers and the provider test) and what reaches configd.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::lab::{lab_with, recording, replay, send, sign_in, with_portal_lab, Lab, ROOT_PASSWORD};

fn portal_lab() -> Lab {
    let lab = lab_with(&[]);
    with_portal_lab(&lab);
    lab
}

/// The helper's answers: for each step and input, stock's answers to those requests in the
/// order the replay asks; an unknown provider is not a voucher server.
fn voucher_helper(lab: &Lab) -> Arc<Mutex<Vec<String>>> {
    let body = |name: &str| -> Value {
        serde_json::from_str(recording(name)["body"].as_str().unwrap()).unwrap()
    };
    let mut answers: HashMap<(String, String, String), Vec<Value>> = HashMap::new();
    let mut add = |step: &str, provider: &str, group: &str, result: Value| {
        answers
            .entry((step.into(), provider.into(), group.into()))
            .or_default()
            .push(result);
    };
    add("providers", "", "", body("portal_voucher_providers"));
    for name in [
        "portal_voucher_groups",
        "portal_voucher_groups_after",
        "portal_voucher_groups_end",
    ] {
        add("groups", "labvouchers", "", body(name));
    }
    add(
        "vouchers",
        "labvouchers",
        "labgroup",
        body("portal_voucher_list"),
    );
    add(
        "generate",
        "labvouchers",
        "labgen2",
        body("portal_voucher_generate"),
    );
    add("expire", "labvouchers", "", Value::Null);
    add(
        "expired",
        "labvouchers",
        "labgroup",
        body("portal_voucher_drop_expired")["count"].clone(),
    );
    add("drop", "labvouchers", "labgen2", Value::Null);
    let answers = Arc::new(Mutex::new(answers));
    let inputs = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&inputs);
    lab.configd.handle(move |event| {
        let rest = event.strip_prefix("ferrowall vouchers ")?;
        let mut parts = rest.split(' ');
        let step = parts.next()?.trim_matches('\'').to_string();
        let path = parts.next()?.trim_matches('\'');
        let text = std::fs::read_to_string(path).ok()?;
        seen.lock().unwrap().push(text.clone());
        let input: Value = serde_json::from_str(&text).ok()?;
        let field = |name: &str| input[name].as_str().unwrap_or_default().to_string();
        if step != "providers" && field("provider") != "labvouchers" {
            return Some(json!({"provider": false}).to_string());
        }
        let key = (step, field("provider"), field("group"));
        let mut answers = answers.lock().unwrap();
        let queue = answers.get_mut(&key)?;
        let result = if queue.len() > 1 {
            queue.remove(0)
        } else {
            queue[0].clone()
        };
        Some(json!({"provider": true, "result": result}).to_string())
    });
    inputs
}

#[tokio::test]
async fn the_portal_vouchers_answer_like_php_in_sequence() {
    let lab = portal_lab();
    voucher_helper(&lab);
    let checked = replay(&lab, |name| name.starts_with("portal_voucher_")).await;
    assert_eq!(checked, 16);
}

/// What goes to configd is `ferrowall vouchers '<step>' '<input file>'`, nothing more; the
/// input (which never holds a password: generated ones come back in the answer only) is
/// removed after each call.
#[tokio::test]
async fn vouchers_never_reach_configd() {
    let lab = portal_lab();
    let inputs = voucher_helper(&lab);
    replay(&lab, |name| name.starts_with("portal_voucher_")).await;
    let sent = lab.configd.sent();
    let calls: Vec<&String> = sent
        .iter()
        .filter(|event| event.starts_with("ferrowall vouchers "))
        .collect();
    assert!(!calls.is_empty());
    let steps = [
        "providers",
        "groups",
        "vouchers",
        "drop",
        "expired",
        "generate",
        "expire",
    ];
    for event in &calls {
        let parts: Vec<&str> = event.split(' ').collect();
        assert_eq!(parts.len(), 4, "{event}");
        let step = parts[2].trim_matches('\'');
        assert!(steps.contains(&step), "{event}");
        let path = std::path::Path::new(parts[3].trim_matches('\''));
        assert!(
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&format!("vouchers-{step}-"))),
            "{event}"
        );
        assert!(!path.exists(), "{event}");
    }
    for input in inputs.lock().unwrap().iter() {
        assert!(!input.contains("password"), "{input}");
    }
}

/// A generate whose helper answer is garbled, or refused with output after configd's first
/// line, fails as PHP's catch-all (500) without the answer: not in the reply, and not in the
/// error the API logs (`trust::helper`'s, tested in ferrowall-model for both shapes).
#[tokio::test]
async fn a_failed_generate_never_shows_its_passwords() {
    for answer in [
        r#"Deprecated: x {"provider":true,"result":[{"password":"pw-SECRET-1""#,
        "Execute error\n{\"provider\":true,\"result\":[{\"password\":\"pw-SECRET-1\"}]}",
    ] {
        let lab = portal_lab();
        lab.configd.handle(move |event| {
            event
                .starts_with("ferrowall vouchers 'generate' ")
                .then(|| answer.to_string())
        });
        let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
        let reply = send(
            &lab.router,
            "POST",
            "/api/captiveportal/voucher/generate_vouchers/labvouchers/",
            &[
                ("cookie", format!("ferrowall_session={session}")),
                ("x-csrftoken", token),
                ("content-type", "application/json".into()),
            ],
            r#"{"count":"1","validity":"600","vouchergroup":"g"}"#,
        )
        .await;
        assert_eq!(reply.status, 500, "{}", reply.body);
        assert!(!reply.body.contains("pw-SECRET-1"), "{}", reply.body);
    }
}

/// The provider and group are `urldecode()`d, as every action does: a voucher server and a
/// group with a space in their names (the page sends the group through encodeURIComponent(),
/// the browser the provider's space as %20).
#[tokio::test]
async fn provider_and_group_reach_the_helper_url_decoded() {
    let lab = portal_lab();
    let inputs = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen = Arc::clone(&inputs);
    lab.configd.handle(move |event| {
        let path = event
            .strip_prefix("ferrowall vouchers ")?
            .split(' ')
            .nth(1)?;
        let text = std::fs::read_to_string(path.trim_matches('\'')).ok()?;
        seen.lock().unwrap().push(serde_json::from_str(&text).ok()?);
        Some(json!({"provider": true, "result": []}).to_string())
    });
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".into()),
    ];
    let answer = send(
        &lab.router,
        "GET",
        "/api/captiveportal/voucher/list_vouchers/Guest%20Vouchers/Week%2049%2Bmore/",
        &headers,
        "",
    )
    .await;
    assert_eq!(answer.body, "[]");
    send(
        &lab.router,
        "POST",
        "/api/captiveportal/voucher/drop_voucher_group/Guest+Vouchers/Week%2049/",
        &headers,
        "{}",
    )
    .await;
    let inputs = inputs.lock().unwrap();
    assert_eq!(inputs[0]["provider"], "Guest Vouchers");
    assert_eq!(inputs[0]["group"], "Week 49+more");
    assert_eq!(inputs[1]["provider"], "Guest Vouchers");
    assert_eq!(inputs[1]["group"], "Week 49");
}
