//! Lobby › Dashboard: `Core/Api/DashboardController.php` against the stock answers recorded
//! on the throwaway VM (`core_dashboard_`, golden): the widgets by the user's ACL (`limited`
//! and `deutsch` given Lobby: Dashboard by a guest step), the layout saved (JSON and form
//! posts, a read-only user), a stored layout naming a widget the box lacks, the default
//! restored, and the picture (a PNG, an SVG, a truncated PNG). The feed (`firmware feed`
//! reaches opnsense.org) and the size limit (a 1 MB body) are checked here only.

use base64::Engine;
use ferrowall_model::{Document, Element};
use serde_json::{json, Value};

use crate::lab::{lab_with, recording, replay_with_guests, send, sign_in, Lab, ROOT_PASSWORD};

fn config(lab: &Lab) -> Document {
    Document::parse(&std::fs::read_to_string(&lab.state.config_path).unwrap()).unwrap()
}

fn save(lab: &Lab, doc: &Document) {
    std::fs::write(&lab.state.config_path, doc.to_xml()).unwrap();
}

fn user_mut<'a>(doc: &'a mut Document, name: &str) -> &'a mut Element {
    doc.root
        .child_mut("system")
        .unwrap()
        .elements_mut()
        .find(|node| {
            node.name == "user" && node.child("name").map(Element::text).as_deref() == Some(name)
        })
        .unwrap()
}

/// `name`'s stored layout, decoded (as `b64decode -r` prints it).
fn stored(lab: &Lab, name: &str) -> String {
    let mut doc = config(lab);
    let text = user_mut(&mut doc, name)
        .child("dashboard")
        .map(Element::text)
        .unwrap_or_default();
    String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(text)
            .unwrap(),
    )
    .unwrap()
}

/// The guest's own steps, made in the lab's config.
fn guest_step(lab: &Lab, name: &str) {
    let mut doc = config(lab);
    match name {
        "core_dashboard_user_dashboard" => {
            for (user, privs) in [
                ("limited", "page-diagnostics-backup-restore"),
                (
                    "deutsch",
                    "page-diagnostics-backup-restore,page-system-cron",
                ),
            ] {
                let node = user_mut(&mut doc, user);
                let priv_node = node.child_mut("priv").unwrap();
                assert_eq!(priv_node.text(), privs);
                priv_node.set_text(&format!("{privs},page-system-login-logout"));
            }
        }
        "core_dashboard_limited_layout" => {
            let layout =
                r#"{"widgets":[{"id":"memory"},{"id":"nosuch"},{"type":"disk","id":"disk-2"}]}"#;
            let value = base64::engine::general_purpose::STANDARD.encode(layout);
            let node = user_mut(&mut doc, "limited");
            match node.child_mut("dashboard") {
                Some(field) => field.set_text(&value),
                None => node.append_element("dashboard").set_text(&value),
            }
        }
        "core_dashboard_picture_png"
        | "core_dashboard_picture_svg_set"
        | "core_dashboard_picture_truncated_set" => {
            let guest = crate::lab::case(name)["guest"]
                .as_str()
                .unwrap()
                .to_string();
            // `$s->picture = "<data>"; $s->picture_filename = "<name>";`
            let quoted = |field: &str| {
                let start = guest.find(&format!("$s->{field} = \"")).unwrap()
                    + format!("$s->{field} = \"").len();
                guest[start..start + guest[start..].find('"').unwrap()].to_string()
            };
            let system = doc.root.child_mut("system").unwrap();
            for field in ["picture", "picture_filename"] {
                let value = quoted(field);
                match system.child_mut(field) {
                    Some(node) => node.set_text(&value),
                    None => system.append_element(field).set_text(&value),
                }
            }
        }
        other => panic!("unknown guest step {other}"),
    }
    save(lab, &doc);
}

#[tokio::test]
async fn dashboard_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    let mut stores = 0;
    let checked = replay_with_guests(
        &lab,
        |name| name.starts_with("core_dashboard_"),
        |name| {
            let user = match name {
                "core_dashboard_stored_readonly" => Some("readonly"),
                _ if name.starts_with("core_dashboard_stored") => Some("root"),
                _ => None,
            };
            match user {
                Some(user) => {
                    assert_eq!(
                        stored(&lab, user),
                        recording(name)["body"].as_str().unwrap(),
                        "{name}"
                    );
                    stores += 1;
                }
                None => guest_step(&lab, name),
            }
        },
    )
    .await;
    assert_eq!((checked, stores), (20, 4));
}

async fn post(lab: &Lab, path: &str, body: &str) -> crate::lab::Answer {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    send(
        &lab.router,
        "POST",
        path,
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        body,
    )
    .await
}

/// `JsonField::serialize()` refuses JSON past `$maxsize` (1 MiB): stock's UserException,
/// nothing saved. Just under the limit is kept.
#[tokio::test]
async fn the_size_limit_answers_like_php() {
    let lab = lab_with(&[]);
    let before = std::fs::read_to_string(&lab.state.config_path).unwrap();
    // `{"widgets":[],"options":{"pad":"<pad>"}}`: 35 bytes around the pad.
    let body = |pad: usize| {
        format!(
            r#"{{"widgets": [], "options": {{"pad": "{}"}}}}"#,
            "x".repeat(pad)
        )
    };
    let answer = post(
        &lab,
        "/api/core/dashboard/save_widgets",
        &body(1024 * 1024 - 34),
    )
    .await;
    assert_eq!(answer.status, 500);
    assert_eq!(
        serde_json::from_str::<Value>(&answer.body).unwrap(),
        json!({"errorMessage": "Dashboard size limit reached", "errorTitle": "", "errorLevel": "error"})
    );
    assert_eq!(
        std::fs::read_to_string(&lab.state.config_path).unwrap(),
        before
    );
    let answer = post(
        &lab,
        "/api/core/dashboard/save_widgets",
        &body(1024 * 1024 - 35),
    )
    .await;
    assert_eq!(answer.body, r#"{"result":"saved"}"#);
    assert_eq!(stored(&lab, "root").len(), 1024 * 1024);
}

async fn feed(lab: &Lab, session: &str) -> Value {
    let answer = send(
        &lab.router,
        "GET",
        "/api/core/dashboard/product_info_feed",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    serde_json::from_str(&answer.body).unwrap()
}

/// `productInfoFeedAction()` over a canned answer: never run against a box, as configd
/// fetches opnsense.org's news for it.
#[tokio::test]
async fn the_feed_reads_rss_items_as_php() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let session = &session;
    lab.configd.answer(
        "firmware feed",
        r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom">
  <channel>
    <title>Lab news</title>
    <atom:link href="https://example.com/feed" rel="self"/>
    <item>
      <title>First &amp; foremost</title>
      <description><![CDATA[<p>One</p>]]></description>
      <link>https://example.com/1</link>
      <pubDate>Mon, 01 Jun 2026 10:00:00 +0000</pubDate>
      <guid>https://example.com/?p=1</guid>
    </item>
    <item>
      <title>Second</title>
      <link>https://example.com/2</link>
      <guid>https://example.com/?p=2</guid>
      <description>Two</description>
      <pubDate>Tue, 02 Jun 2026 10:00:00 +0000</pubDate>
    </item>
  </channel>
</rss>
"#,
    );
    assert_eq!(
        feed(&lab, session).await,
        json!({"items": [
            {"title": "First &amp; foremost", "description": "&lt;p&gt;One&lt;/p&gt;", "link": "https://example.com/1",
             "pubDate": "Mon, 01 Jun 2026 10:00:00 +0000", "guid": "https://example.com/?p=1"},
            {"title": "Second", "description": "Two", "link": "https://example.com/2",
             "pubDate": "Tue, 02 Jun 2026 10:00:00 +0000", "guid": "https://example.com/?p=2"},
        ]})
    );
    // Each answer read once the one before is 5 s old, past the read cache.
    lab.configd.answer("firmware feed", "not xml");
    lab.advance(5000);
    assert_eq!(feed(&lab, session).await, json!({"items": []}));
    lab.configd.answer("firmware feed", "");
    lab.advance(5000);
    assert_eq!(feed(&lab, session).await, json!({"items": []}));
}
