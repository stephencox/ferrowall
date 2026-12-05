//! Services: Unbound DNS's settings (`Unbound/Api/SettingsController.php`), against the
//! stock API's sequence recorded on the throwaway VM (`unbound_settings_`) from the Unbound
//! lab: the model's get and set; host overrides with their aliases (set through the host,
//! as `_children` in the search, deleted with it) and their CSV; the forward and DNS over
//! TLS actions over one list; access lists; blocklist policies; the overview's blocklist
//! quick action; the name servers.

use serde_json::Value;

use crate::lab::{
    lab_with, replay_with_guests, send, sign_in, with_unbound_lab, Lab, ROOT_PASSWORD,
};

fn unbound_lab() -> Lab {
    let lab = lab_with(&[]);
    with_unbound_lab(&lab);
    lab
}

fn replay_prefix(prefix: &'static str) -> impl Fn(&str) -> bool {
    move |name: &str| name.starts_with(prefix)
}

#[tokio::test]
async fn the_settings_controller_answers_like_php_in_sequence() {
    let lab = unbound_lab();
    // The lock steps are configd's: its `99` answer is recorded as a configd case.
    let checked = replay_with_guests(&lab, replay_prefix("unbound_settings_"), |_| {}).await;
    assert_eq!(checked, 102);
}

/// Review Focus 2: a DoT search lists only `type` dot and a forward search only
/// `forward`; an add or set through a `*_dot` action stores `dot` whatever was posted, one
/// through a forward action `forward`; an action the controller lacks answers nothing.
#[tokio::test]
async fn forward_and_dot_share_a_list_as_php_does() {
    let lab = unbound_lab();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let call = |method: &'static str, path: String, body: &'static str| {
        let headers = headers.clone();
        let router = lab.router.clone();
        async move { send(&router, method, &path, &headers, body).await }
    };
    let types = |answer: &str| -> Vec<String> {
        let value: Value = serde_json::from_str(answer).unwrap();
        value["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["type"].as_str().unwrap().to_string())
            .collect()
    };
    let search = r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":""}"#;
    let dots = call("POST", "/api/unbound/settings/search_dot".into(), search).await;
    assert_eq!(types(&dots.body), ["dot"]);
    let forwards = call(
        "POST",
        "/api/unbound/settings/search_forward".into(),
        search,
    )
    .await;
    assert_eq!(types(&forwards.body), ["forward", "forward"]);
    let body = r#"{"dot":{"type":"forward","server":"198.51.100.60","port":"853"}}"#;
    let added = call("POST", "/api/unbound/settings/add_dot".into(), body).await;
    let uuid = serde_json::from_str::<Value>(&added.body).unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    let stored = |answer: &str| -> String {
        let value: Value = serde_json::from_str(answer).unwrap();
        value["dot"]["type"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, option)| option["selected"] == 1)
            .map(|(key, _)| key.clone())
            .unwrap()
    };
    let got = call("GET", format!("/api/unbound/settings/get_dot/{uuid}"), "").await;
    assert_eq!(stored(&got.body), "dot");
    let body = r#"{"dot":{"type":"dot","description":"forward now"}}"#;
    call(
        "POST",
        format!("/api/unbound/settings/set_forward/{uuid}"),
        body,
    )
    .await;
    let got = call(
        "GET",
        format!("/api/unbound/settings/get_forward/{uuid}"),
        "",
    )
    .await;
    assert_eq!(stored(&got.body), "forward");
    let unknown = call("GET", "/api/unbound/settings/search_unknown_dot".into(), "").await;
    assert_eq!((unknown.status, unknown.body.as_str()), (200, ""));
}

/// Review Focus 3: an unknown policy, a domain already listed, a trailing dot, a domain
/// moved between the lists, a `type` that is another field, a missing field, a GET, a
/// read-only user, and configd's `99` (locked) as the UserException.
#[tokio::test]
async fn update_blocklist_answers_as_php_does() {
    let lab = unbound_lab();
    let wanted = |name: &str| name.starts_with("unbound_settings_blocklist_");
    assert_eq!(replay_with_guests(&lab, wanted, |_| {}).await, 12);
}
