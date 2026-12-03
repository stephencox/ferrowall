//! Menu favourites (26.7.10): `core/menu/set_favorite` keeping the user's `menu_favorites`,
//! and the Favorites section the Core menu collector fills from them.

use base64::Engine;
use md5::Digest;
use serde_json::{json, Value};

use crate::lab::{lab_with, recording, replay_with_guests, send, sign_in, Lab, ROOT_PASSWORD};

async fn call(lab: &Lab, method: &str, path: &str, body: &Value) -> Value {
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
    serde_json::from_str(&answer.body).unwrap()
}

/// root's stored favourites as `json_encode()` wrote them.
fn stored_text(lab: &Lab) -> String {
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    let doc = ferrowall_model::Document::parse(&config).unwrap();
    let root = doc
        .root
        .child("system")
        .unwrap()
        .elements()
        .find(|node| node.name == "user" && node.child("name").unwrap().text() == "root")
        .unwrap();
    let text = root
        .child("menu_favorites")
        .map(|node| node.text())
        .unwrap_or_default();
    let json = base64::engine::general_purpose::STANDARD
        .decode(text)
        .unwrap();
    String::from_utf8(json).unwrap()
}

/// root's stored favourites, decoded.
fn stored(lab: &Lab) -> Value {
    serde_json::from_str(&stored_text(lab)).unwrap()
}

fn reference(url: &str) -> String {
    let digest = md5::Md5::digest(url.as_bytes());
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("menu_ref_{hex}")
}

const SET: &str = "/api/core/menu/set_favorite";

#[tokio::test]
async fn a_favourite_is_kept_listed_and_removed() {
    let lab = lab_with(&[]);
    let add = |url: &str, on: &str| json!({"menuUrl": url, "isFavorite": on});
    assert_eq!(
        call(&lab, "POST", SET, &add("/ui/auth/user", "1")).await,
        json!({"result": "saved"})
    );
    assert_eq!(
        call(&lab, "POST", SET, &add("/ui/cron", "1")).await,
        json!({"result": "saved"})
    );
    // Again: moved to the end, not doubled.
    assert_eq!(
        call(&lab, "POST", SET, &add("/ui/auth/user", "1")).await,
        json!({"result": "saved"})
    );
    assert_eq!(stored(&lab), json!(["/ui/cron", "/ui/auth/user"]));
    // The Favorites section: an item per favourite, carrying its page's reference class.
    let api = call(&lab, "GET", "/api/core/menu/tree", &json!({})).await;
    assert!(!api
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["Id"] == "Favorites"));
    // PHP's API tree leaves them out (no URL is accessible); the sidebar has them, as
    // base_menu_system.volt draws the Favorites section whatever the ACL says.
    let tree = call(&lab, "GET", "/ferrowall/menu", &json!({})).await;
    let favorites = tree
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["Id"] == "Favorites")
        .unwrap();
    let children: Vec<(String, String)> = favorites["Children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|child| {
            (
                child["Id"].as_str().unwrap().to_string(),
                child["LinkClass"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(children.len(), 2, "{children:?}");
    assert_eq!(children[0].0, "fav_0");
    assert!(
        children[0].1.contains(&reference("/ui/cron")),
        "{children:?}"
    );
    assert!(
        children[1].1.contains(&reference("/ui/auth/user")),
        "{children:?}"
    );
    // The shell's facts carry them, as the layout's `data-favorites`.
    let facts = call(&lab, "GET", "/ferrowall/shell", &json!({})).await;
    assert_eq!(facts["favorites"], json!(["/ui/cron", "/ui/auth/user"]));
    // "0" removes it (posted where the stock script posts, with the trailing slash).
    let slashed = format!("{SET}/");
    assert_eq!(
        call(&lab, "POST", &slashed, &add("/ui/cron", "0")).await,
        json!({"result": "saved"})
    );
    assert_eq!(stored(&lab), json!(["/ui/auth/user"]));
}

#[tokio::test]
async fn only_a_menu_url_by_post_with_both_fields_is_taken() {
    let lab = lab_with(&[]);
    let failed = json!({"result": "failed"});
    let set = |body: Value| {
        let lab = &lab;
        async move { call(lab, "POST", SET, &body).await }
    };
    assert_eq!(
        set(json!({"menuUrl": "/ui/nowhere", "isFavorite": "1"})).await,
        failed
    );
    assert_eq!(set(json!({"menuUrl": "/ui/auth/user"})).await, failed);
    assert_eq!(set(json!({"isFavorite": "1"})).await, failed);
    assert_eq!(call(&lab, "GET", SET, &json!({})).await, failed);
    let config = std::fs::read_to_string(&lab.state.config_path).unwrap();
    assert!(!config.contains("<menu_favorites>"));
}

/// `menu_favorite_`, the stock API's answers in sequence, and the favourites stored after
/// each step byte for byte as PHP stored them (`json_encode()`, slashes escaped).
#[tokio::test]
async fn set_favorite_answers_and_stores_like_php() {
    let lab = lab_with(&[]);
    let mut steps = 0;
    let checked = replay_with_guests(
        &lab,
        |name| name.starts_with("menu_favorite_"),
        |name| {
            assert_eq!(
                stored_text(&lab),
                recording(name)["body"].as_str().unwrap(),
                "{name}"
            );
            steps += 1;
        },
    )
    .await;
    assert_eq!((checked, steps), (9, 2));
}
