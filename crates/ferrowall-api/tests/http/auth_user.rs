//! System: Access: Users: `Auth/Api/UserController.php`, against the stock GUI's answers
//! (testdata/http/auth_user_*), and what each change does besides.

use base64::Engine;
use serde_json::{json, Value};

use crate::lab::{lab_with, replay_masked, send, sign_in, Lab, ROOT_PASSWORD};

/// A password change's time (`pwd_changed_at`, `microtime(true)`), which is now; and the
/// lab's API key names where the recorder wrote `<secret>` for the VM's.
fn timeless(text: &str) -> String {
    regex::Regex::new(r"1[0-9]{9}\.[0-9]{1,4}")
        .unwrap()
        .replace_all(text, "<time>")
        .replace("KEYROOT", "<secret>")
        .replace("KEYLIMITED", "<secret>")
}

async fn call(lab: &Lab, method: &str, path: &str, body: &Value) -> (u16, String) {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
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
    (answer.status, answer.body)
}

fn json(body: &str) -> Value {
    serde_json::from_str(body).unwrap()
}

fn alice() -> Value {
    json!({"user": {
        "name": "alice", "password": "Secret-pw-1", "descr": "Alice",
        "group_memberships": "1999", "priv": "", "shell": "", "scope": "user",
        "disabled": "0", "expires": "", "email": "", "comment": "", "landing_page": "",
        "language": "", "otp_seed": "", "authorizedkeys": "", "dashboard": ""
    }})
}

#[tokio::test]
async fn the_user_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    let checked = replay_masked(&lab, |name| name.starts_with("auth_user_"), timeless).await;
    assert_eq!(checked, 25);
}

#[tokio::test]
async fn each_change_syncs_the_user_through_configd() {
    let lab = lab_with(&[]);
    let (_, added) = call(&lab, "POST", "/api/auth/user/add", &alice()).await;
    let uuid = json(&added)["uuid"].as_str().unwrap().to_string();
    let mut changed = alice();
    changed["user"]["descr"] = json!("Alice B");
    call(
        &lab,
        "POST",
        &format!("/api/auth/user/set/{uuid}"),
        &changed,
    )
    .await;
    call(
        &lab,
        "POST",
        &format!("/api/auth/user/del/{uuid}"),
        &json!({}),
    )
    .await;
    let synced = lab
        .configd
        .sent()
        .iter()
        .filter(|event| *event == "auth sync user 'alice'")
        .count();
    assert_eq!(synced, 3);
    // Each saved revision says what happened, as setSaveAuditMessage() words it.
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    assert!(
        config.contains("<description>The user \"alice\" was successfully removed.</description>"),
        "{config}"
    );
}

#[tokio::test]
async fn a_bulk_delete_syncs_and_names_every_user() {
    // 26.7.11 (our #11256): delAction() takes a list, checks each user, syncs each removed
    // one and names them all in the revision.
    let lab = lab_with(&[]);
    let mut uuids = Vec::new();
    for name in ["alice", "bob"] {
        let mut user = alice();
        user["user"]["name"] = json!(name);
        let (_, added) = call(&lab, "POST", "/api/auth/user/add", &user).await;
        uuids.push(json(&added)["uuid"].as_str().unwrap().to_string());
    }
    let (_, answer) = call(
        &lab,
        "POST",
        &format!("/api/auth/user/del/{}", uuids.join(",")),
        &json!({}),
    )
    .await;
    assert_eq!(json(&answer), json!({"result": "deleted"}));
    let sent = lab.configd.sent();
    for name in ["alice", "bob"] {
        let synced = sent
            .iter()
            .filter(|event| **event == format!("auth sync user '{name}'"))
            .count();
        assert_eq!(synced, 2, "{name}: {sent:#?}");
    }
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    assert!(
        config.contains(
            "<description>The user \"alice\", \"bob\" was successfully removed.</description>"
        ),
        "{config}"
    );
}

#[tokio::test]
async fn a_new_password_is_stored_as_php_stores_it_and_signs_in() {
    let lab = lab_with(&[]);
    call(&lab, "POST", "/api/auth/user/add", &alice()).await;
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    let start = config.find("<name>alice</name>").unwrap();
    let rest = &config[start..];
    let hash = &rest[rest.find("<password>").unwrap() + 10..rest.find("</password>").unwrap()];
    assert!(
        hash.starts_with("$argon2id$v=19$m=65536,t=4,p=1$"),
        "{hash}"
    );
    // The membership went to the group, which keeps it.
    assert!(
        config.contains("<member>0,2003</member>") || config.contains("<member>2003</member>"),
        "{config}"
    );
    let (session, _) = sign_in(&lab.router, "alice", "Secret-pw-1").await;
    assert!(!session.is_empty());
}

/// 26.7.10's `importBase()`: an existing record that fails validation, but isn't in the
/// import, doesn't hold the import back.
#[tokio::test]
async fn an_invalid_user_left_out_of_an_import_does_not_stop_it() {
    let lab = lab_with(&[]);
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    std::fs::write(
        &lab.state.config_path,
        config.replacen(
            "</user>",
            "</user><user><name>broken</name><uid>2500</uid><scope>user</scope>\
             <email>not an address</email></user>",
            1,
        ),
    )
    .unwrap();
    let (_, answer) = call(
        &lab,
        "POST",
        "/api/auth/user/upload",
        &json!({"payload": "name;descr\ncarol;Carol\n"}),
    )
    .await;
    let answer = json(&answer);
    assert_eq!(answer["validations"], json!([]), "{answer}");
    assert_eq!(answer["inserted"], 1, "{answer}");
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    assert!(config.contains("<name>carol</name>"));
}

#[tokio::test]
async fn the_csv_download_and_upload_round_trip_as_php_does() {
    let lab = lab_with(&[]);
    let (status, csv) = call(&lab, "GET", "/api/auth/user/download", &json!({})).await;
    assert_eq!(status, 200);
    assert!(
        csv.starts_with("name;disabled;expires;shell;pwd_changed_at;"),
        "{csv}"
    );
    let payload = "name;descr;priv\ncarol;\"Carol C\";page-all\nroot;\"Super user\";\n";
    let (_, answer) = call(
        &lab,
        "POST",
        "/api/auth/user/upload",
        &json!({"payload": payload}),
    )
    .await;
    let answer = json(&answer);
    assert_eq!(answer["inserted"], 1, "{answer}");
    assert_eq!(answer["updated"], 1, "{answer}");
    assert_eq!(answer["validations"], json!([]));
    assert_eq!(answer["fieldnames"], json!(["name", "descr", "priv"]));
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    assert!(config.contains("<descr>Super user</descr>"));
    // A new user without a password gets a scrambled one.
    let carol = &config[config.find("<name>carol</name>").unwrap()..];
    assert!(carol[..carol.find("</user>").unwrap()].contains("<password>$argon2id$"));
}

#[tokio::test]
async fn api_keys_are_added_listed_and_deleted() {
    let lab = lab_with(&[]);
    let (_, added) = call(&lab, "POST", "/api/auth/user/add_api_key/root", &json!({})).await;
    let added = json(&added);
    assert_eq!(added["result"], "ok");
    assert_eq!(added["hostname"], "labgate.internal");
    let key = added["key"].as_str().unwrap().to_string();
    let secret = added["secret"].as_str().unwrap().to_string();
    // The new key signs in.
    let token = base64::engine::general_purpose::STANDARD.encode(format!("{key}:{secret}"));
    let answer = send(
        &lab.router,
        "GET",
        "/api/core/firmware/get",
        &[("authorization", format!("Basic {token}"))],
        "",
    )
    .await;
    assert_eq!(answer.status, 200);
    let (_, listed) = call(
        &lab,
        "POST",
        "/api/auth/user/search_api_key",
        &json!({"current": 1, "rowCount": -1, "sort": {}, "searchPhrase": ""}),
    )
    .await;
    let id = base64::engine::general_purpose::STANDARD.encode(&key);
    assert!(json(&listed)["rows"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["key"] == key && row["id"] == id && row["username"] == "root"));
    let (_, deleted) = call(
        &lab,
        "POST",
        &format!("/api/auth/user/del_api_key/{id}"),
        &json!({}),
    )
    .await;
    assert_eq!(json(&deleted), json!({"result": "deleted"}));
    let (_, again) = call(
        &lab,
        "POST",
        &format!("/api/auth/user/del_api_key/{id}"),
        &json!({}),
    )
    .await;
    assert_eq!(json(&again), json!({"result": "not found"}));
}

#[tokio::test]
async fn system_users_and_yourself_cannot_be_deleted() {
    let lab = lab_with(&[]);
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    let root = &config[..config.find("<name>root</name>").unwrap()];
    let uuid = &root[root.rfind("uuid=\"").unwrap() + 6..];
    let uuid = &uuid[..36];
    let (status, answer) = call(
        &lab,
        "POST",
        &format!("/api/auth/user/del/{uuid}"),
        &json!({}),
    )
    .await;
    assert_eq!(status, 500);
    assert_eq!(
        json(&answer),
        json!({"errorMessage": "Not allowed to delete system user root", "errorTitle": "Usermanager", "errorLevel": "error"})
    );
}

#[tokio::test]
async fn a_new_otp_seed_is_base32_with_its_uri() {
    let lab = lab_with(&[]);
    let (_, answer) = call(&lab, "GET", "/api/auth/user/new_otp_seed", &json!({})).await;
    let answer = json(&answer);
    let seed = answer["seed"].as_str().unwrap();
    assert_eq!(seed.len(), 32);
    assert!(seed
        .bytes()
        .all(|byte| byte.is_ascii_uppercase() || (b'2'..=b'7').contains(&byte)));
    assert_eq!(
        answer["otp_uri_template"],
        // As a session client gets it, escaped (htmlspecialchars).
        format!("otpauth://totp/|USER|@labgate.internal?secret={seed}&amp;issuer=OPNsense&amp;image=https://docs.opnsense.org/_static/favicon.png")
    );
}

/// `UserApiKeyController` over the in-memory `ApiKey` model: a key listed with its user and
/// creation time, its description set (one with a `|`, the field separator, refused), then
/// deleted.
#[tokio::test]
async fn user_api_keys_are_listed_described_and_deleted() {
    let lab = lab_with(&[]);
    let (_, added) = call(&lab, "POST", "/api/auth/user/add_api_key/root", &json!({})).await;
    let key = json(&added)["key"].as_str().unwrap().to_string();
    let id = base64::engine::general_purpose::STANDARD.encode(&key);
    let search = json!({"current": 1, "rowCount": -1, "sort": {}, "searchPhrase": ""});
    let (_, listed) = call(&lab, "POST", "/api/auth/user_api_key/search", &search).await;
    let rows = json(&listed)["rows"].as_array().unwrap().clone();
    let row = rows.iter().find(|row| row["uuid"] == id).unwrap().clone();
    assert_eq!(row["username"], "root");
    assert_eq!(row["key"], key);
    assert_eq!(row["descr"], "");
    assert!(!row["created"].as_str().unwrap().is_empty());
    let (_, got) = call(
        &lab,
        "GET",
        &format!("/api/auth/user_api_key/get/{id}"),
        &json!({}),
    )
    .await;
    assert_eq!(json(&got)["apikey"]["username"], "root");
    let path = format!("/api/auth/user_api_key/set/{id}");
    let (_, refused) = call(&lab, "POST", &path, &json!({"apikey": {"descr": "a|b"}})).await;
    assert_eq!(json(&refused)["result"], "failed", "{refused}");
    let (_, saved) = call(
        &lab,
        "POST",
        &path,
        &json!({"apikey": {"descr": "lab key"}}),
    )
    .await;
    assert_eq!(json(&saved), json!({"result": "saved"}));
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    assert!(config.contains(&format!("{key}|")), "{config}");
    assert!(
        config.contains("|lab key</apikeys>") || config.contains("|lab key\n"),
        "{config}"
    );
    let (_, deleted) = call(
        &lab,
        "POST",
        &format!("/api/auth/user_api_key/del/{id}"),
        &json!({}),
    )
    .await;
    assert_eq!(json(&deleted), json!({"result": "deleted"}));
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    assert!(!config.contains(&key));
}
