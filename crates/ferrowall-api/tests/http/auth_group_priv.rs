//! System: Access: Groups and Privileges: `Auth/Api/GroupController.php` and
//! `PrivController.php`, against the stock GUI's answers (testdata/http/auth_group_* and
//! auth_priv_*), and what a privilege change does to the users and groups.

use serde_json::{json, Value};

use crate::lab::{lab_with, replay_masked, send, sign_in, Lab, LIMITED_PASSWORD, ROOT_PASSWORD};

async fn call(
    lab: &Lab,
    user: (&str, &str),
    method: &str,
    path: &str,
    body: &Value,
) -> (u16, Value) {
    let (session, token) = sign_in(&lab.router, user.0, user.1).await;
    let answer = send(
        &lab.router,
        method,
        path,
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        &if method == "POST" {
            body.to_string()
        } else {
            String::new()
        },
    )
    .await;
    (
        answer.status,
        serde_json::from_str(&answer.body).unwrap_or(Value::Null),
    )
}

const ROOT: (&str, &str) = ("root", ROOT_PASSWORD);

/// The uuid of the `tag` element named `name` in the lab's config.
fn uuid_of(lab: &Lab, tag: &str, name: &str) -> String {
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    let doc = ferrowall_model::Document::parse(&config).unwrap();
    let found = doc
        .root
        .child("system")
        .unwrap()
        .children_named(tag)
        .find(|node| {
            node.child("name")
                .map(ferrowall_model::Element::text)
                .as_deref()
                == Some(name)
        })
        .and_then(|node| {
            node.attributes
                .iter()
                .find(|(key, _)| key == "uuid")
                .map(|(_, value)| value.clone())
        })
        .unwrap_or_default();
    found
}

fn privileges_of(lab: &Lab, tag: &str, name: &str) -> String {
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    let doc = ferrowall_model::Document::parse(&config).unwrap();
    let found = doc
        .root
        .child("system")
        .unwrap()
        .children_named(tag)
        .find(|node| {
            node.child("name")
                .map(ferrowall_model::Element::text)
                .as_deref()
                == Some(name)
        })
        .and_then(|node| node.child("priv").map(ferrowall_model::Element::text))
        .unwrap_or_default();
    found
}

#[tokio::test]
async fn the_group_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    let checked = replay_masked(&lab, |name| name.starts_with("auth_group_"), str::to_string).await;
    assert_eq!(checked, 10);
}

#[tokio::test]
async fn the_priv_search_lists_each_privilege_with_its_users_and_groups() {
    let lab = lab_with(&[]);
    let checked = replay_masked(&lab, |name| name.starts_with("auth_priv_"), str::to_string).await;
    assert_eq!(checked, 7);
}

#[tokio::test]
async fn each_group_change_syncs_through_configd_and_admins_stays() {
    let lab = lab_with(&[]);
    let ops = json!({"group": {"name": "ops", "description": "", "priv": "", "member": "", "source_networks": ""}});
    let (_, added) = call(&lab, ROOT, "POST", "/api/auth/group/add", &ops).await;
    let uuid = added["uuid"].as_str().unwrap().to_string();
    call(
        &lab,
        ROOT,
        "POST",
        &format!("/api/auth/group/del/{uuid}"),
        &json!({}),
    )
    .await;
    let synced = lab
        .configd
        .sent()
        .iter()
        .filter(|event| *event == "auth sync group 'ops'")
        .count();
    assert_eq!(synced, 2);
    let admins = uuid_of(&lab, "group", "admins");
    let (status, refused) = call(
        &lab,
        ROOT,
        "POST",
        &format!("/api/auth/group/del/{admins}"),
        &json!({}),
    )
    .await;
    assert_eq!(status, 500);
    assert_eq!(
        refused,
        json!({"errorMessage": "Not allowed to delete system group admins", "errorTitle": "", "errorLevel": "error"})
    );
}

#[tokio::test]
async fn setting_a_privilege_changes_the_users_and_groups_php_changes() {
    let lab = lab_with(&[]);
    let limited = uuid_of(&lab, "user", "limited");
    let admins = uuid_of(&lab, "group", "admins");
    // page-system-cron: deutsch had it, limited and admins get it.
    let body = json!({"priv": {"users": limited, "groups": admins}});
    let (_, answer) = call(
        &lab,
        ROOT,
        "POST",
        "/api/auth/priv/set_item/page-system-cron",
        &body,
    )
    .await;
    assert_eq!(answer["result"], "saved", "{answer}");
    assert_eq!(
        privileges_of(&lab, "user", "limited"),
        "page-diagnostics-backup-restore,page-system-cron"
    );
    assert_eq!(
        privileges_of(&lab, "user", "deutsch"),
        "page-diagnostics-backup-restore"
    );
    assert_eq!(
        privileges_of(&lab, "group", "admins"),
        "page-all,page-system-cron"
    );
}

#[tokio::test]
async fn a_privilege_granted_here_opens_the_page_for_that_user() {
    let lab = lab_with(&[]);
    let limited_user = ("limited", LIMITED_PASSWORD);
    let (before, _) = call(
        &lab,
        limited_user,
        "GET",
        "/api/cron/settings/get",
        &json!({}),
    )
    .await;
    assert_ne!(before, 200);
    let limited = uuid_of(&lab, "user", "limited");
    let deutsch = uuid_of(&lab, "user", "deutsch");
    let body = json!({"priv": {"users": format!("{limited},{deutsch}"), "groups": ""}});
    call(
        &lab,
        ROOT,
        "POST",
        "/api/auth/priv/set_item/page-system-cron",
        &body,
    )
    .await;
    let (after, _) = call(
        &lab,
        limited_user,
        "GET",
        "/api/cron/settings/get",
        &json!({}),
    )
    .await;
    assert_eq!(after, 200);
}

/// 26.7.10's `MemberField`: users sharing a uid are one member, named by all of them in the
/// users' order ("root, toor").
#[tokio::test]
async fn users_sharing_a_uid_are_one_member_named_by_all() {
    let lab = lab_with(&[]);
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    std::fs::write(
        &lab.state.config_path,
        config.replacen(
            "</user>",
            "</user><user><name>toor</name><uid>0</uid><scope>user</scope></user>",
            1,
        ),
    )
    .unwrap();
    let admins = uuid_of(&lab, "group", "admins");
    let (_, got) = call(
        &lab,
        ROOT,
        "GET",
        &format!("/api/auth/group/get/{admins}"),
        &Value::Null,
    )
    .await;
    assert_eq!(got["group"]["member"]["0"]["value"], "root, toor", "{got}");
}
