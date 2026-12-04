//! Signing in, legacy pages and MVC pages, replaying the stock GUI's recorded answers
//! (tools/goldens/http.sh). ferrowall's pages are its own, so pages are compared by status,
//! redirect and cookie, and empty answers by their bodies too.

use crate::lab::{
    case, lab_with, login_form, recording, send, sign_in, Lab, LIMITED_PASSWORD, ROOT_PASSWORD,
};
use serde_json::{json, Value};

async fn assert_answers_like_php(lab: &Lab, name: &str) {
    let case = case(name);
    let php = recording(name);
    let mut headers: Vec<(&str, String)> = Vec::new();
    let mut body = String::new();
    if let Some(client @ ("root" | "limited" | "fresh_root")) = case["client"].as_str() {
        let (user, password) = if client == "limited" {
            ("limited", LIMITED_PASSWORD)
        } else {
            ("root", ROOT_PASSWORD)
        };
        let (session, token) = sign_in(&lab.router, user, password).await;
        headers.push(("cookie", format!("ferrowall_session={session}")));
        headers.push(("x-csrftoken", token));
    }
    if let Some(form) = case["form"].as_object() {
        let (field, token, session) = login_form(&lab.router).await;
        headers.push(("cookie", format!("ferrowall_session={session}")));
        headers.push(("content-type", "application/x-www-form-urlencoded".into()));
        let mut fields: Vec<String> = form
            .iter()
            .map(|(name, value)| {
                let value = if value == "<root>" {
                    ROOT_PASSWORD
                } else {
                    value.as_str().unwrap()
                };
                format!("{name}={value}")
            })
            .collect();
        if case["csrf"] != json!(false) {
            fields.push(format!("{field}={token}"));
        }
        body = fields.join("&");
    }
    let ours = send(
        &lab.router,
        case["method"].as_str().unwrap(),
        case["path"].as_str().unwrap(),
        &headers,
        &body,
    )
    .await;
    assert_eq!(
        Value::from(ours.status),
        php["status"],
        "{name}: status ({ours:?})"
    );
    assert_eq!(
        ours.location.as_deref(),
        php["location"].as_str(),
        "{name}: location"
    );
    assert_eq!(
        ours.content_type.as_deref(),
        php["content_type"].as_str(),
        "{name}: content type"
    );
    if php["body"] == json!("") {
        assert_eq!(ours.body, "", "{name}: body");
    }
}

macro_rules! answers_like_php {
    ($($test:ident => $case:literal,)*) => {
        $(
            #[tokio::test]
            async fn $test() {
                assert_answers_like_php(&lab_with(&[]), $case).await;
            }
        )*
    };
}

answers_like_php! {
    login_wrong_answers_like_php => "login_wrong",
    login_right_answers_like_php => "login_right",
    login_url_answers_like_php => "login_url",
    login_url_external_answers_like_php => "login_url_external",
    login_no_csrf_answers_like_php => "login_no_csrf",
    login_limited_answers_like_php => "login_limited",
    logout_answers_like_php => "logout",
    index_signed_in_answers_like_php => "index_signed_in",
    index_signed_out_answers_like_php => "index_signed_out",
    legacy_denied_answers_like_php => "legacy_denied",
    legacy_allowed_answers_like_php => "legacy_allowed",
    ui_denied_answers_like_php => "ui_denied",
    ui_signed_out_answers_like_php => "ui_known_page_signed_out",
    ui_put_answers_like_php => "ui_put_page",
    ui_delete_answers_like_php => "ui_delete_page",
    ui_patch_answers_like_php => "ui_patch_page",
    ui_options_answers_like_php => "ui_options_page",
    ui_post_without_csrf_answers_like_php => "ui_post_page_no_csrf",
    ui_post_answers_like_php => "ui_post_page",
}

#[tokio::test]
async fn a_wrong_password_shows_the_login_page_again() {
    let lab = lab_with(&[]);
    let (field, token, session) = login_form(&lab.router).await;
    let answer = send(
        &lab.router,
        "POST",
        "/",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("content-type", "application/x-www-form-urlencoded".into()),
        ],
        &format!("usernamefld=root&passwordfld=wrong&login=1&{field}={token}"),
    )
    .await;
    assert!(
        answer.body.contains("Wrong username or password."),
        "{}",
        answer.body
    );
    assert!(answer.body.contains("id=\"usernamefld\"") && answer.body.contains("name=\"login\""));
}

#[tokio::test]
async fn a_ui_page_carries_the_sessions_csrf_token() {
    let lab = lab_with(&[]);
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let page = send(
        &lab.router,
        "GET",
        "/ui/core/firmware",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    assert_eq!(page.status, 200);
    assert!(
        page.body
            .contains(&format!("<meta name=\"csrf-token\" content=\"{token}\"")),
        "{}",
        page.body
    );
}

#[tokio::test]
async fn a_control_character_hidden_by_encoding_cannot_redirect_off_site() {
    // Browsers drop tabs and newlines from a URL, so "/\t/evil.example" is "//evil.example".
    // The query decodes `url` once and filter_local_uri() decodes it again, after its control
    // characters are stripped; a refused target gets PHP's empty page, with no redirect.
    let lab = lab_with(&[]);
    for target in [
        "/%09/evil.example",
        "/%2509/evil.example",
        "/%250a/evil.example",
        "/%250D/evil.example",
    ] {
        let (field, token, session) = login_form(&lab.router).await;
        let body = format!("usernamefld=root&passwordfld={ROOT_PASSWORD}&login=1&{field}={token}");
        let answer = send(
            &lab.router,
            "POST",
            &format!("/?url={target}"),
            &[
                ("cookie", format!("ferrowall_session={session}")),
                ("content-type", "application/x-www-form-urlencoded".into()),
            ],
            &body,
        )
        .await;
        assert!(matches!(answer.status, 200 | 302), "{target}: {answer:?}");
        let location = answer.location.unwrap_or_default();
        assert!(
            !location.contains("evil"),
            "{target} redirected to {location:?}"
        );
    }
}

/// Sets `system/language` in the lab's config.
fn set_system_language(lab: &Lab, language: &str) {
    let path = lab.dir.path().join("config.xml");
    let config = std::fs::read_to_string(&path).unwrap();
    let at = config.find("<system>").unwrap() + "<system>".len();
    std::fs::write(
        &path,
        format!(
            "{}<language>{language}</language>{}",
            &config[..at],
            &config[at..]
        ),
    )
    .unwrap();
}

#[tokio::test]
async fn the_login_page_keeps_the_stock_field_names() {
    let lab = lab_with(&[]);
    let page = send(&lab.router, "GET", "/", &[], "").await.body;
    for wanted in [
        r#"<input id="usernamefld" type="text" name="usernamefld""#,
        r#"<input id="passwordfld" type="password" name="passwordfld""#,
        r#"<button type="submit" name="login" value="1""#,
        r#"<label for="usernamefld">"#,
        r#"<label for="passwordfld">"#,
    ] {
        assert!(page.contains(wanted), "{wanted} in {page}");
    }
    let (field, token, _) = login_form(&lab.router).await;
    assert!(!field.is_empty() && !token.is_empty());
    // Styled in the page itself, light and dark, with nothing fetched from elsewhere.
    assert!(page.contains("<style>"));
    assert!(page.contains("prefers-color-scheme: dark"));
    assert!(!page.contains("<link") && !page.contains("<script"));
}

#[tokio::test]
async fn the_login_page_is_in_the_system_language() {
    let lab = lab_with(&[]);
    let english = send(&lab.router, "GET", "/", &[], "").await.body;
    assert!(english.contains(">Username:</label>"), "{english}");
    assert!(english.contains(">Password:</label>"));
    assert!(english.contains(">Login</button>"));
    assert!(english.contains("<html lang=\"en-US\""));
    set_system_language(&lab, "de_DE");
    let german = send(&lab.router, "GET", "/", &[], "").await.body;
    assert!(german.contains(">Benutzername:</label>"), "{german}");
    assert!(german.contains(">Passwort:</label>"));
    assert!(german.contains(">Anmelden</button>"));
    assert!(german.contains("<html lang=\"de-DE\""));
}

#[tokio::test]
async fn the_login_page_title_names_the_host() {
    let lab = lab_with(&[]);
    let page = send(&lab.router, "GET", "/", &[], "").await.body;
    assert!(
        page.contains("<title>Login | labgate.internal</title>"),
        "{page}"
    );
    assert!(!page.contains("OPNsense"));
}

#[tokio::test]
async fn a_failed_login_shows_the_translated_error() {
    let lab = lab_with(&[]);
    set_system_language(&lab, "de_DE");
    let (field, token, session) = login_form(&lab.router).await;
    let answer = send(
        &lab.router,
        "POST",
        "/",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("content-type", "application/x-www-form-urlencoded".into()),
        ],
        &format!("usernamefld=root&passwordfld=wrong&login=1&{field}={token}"),
    )
    .await;
    assert_eq!(answer.status, 200);
    assert!(
        answer.body.contains("Benutzername oder Passwort falsch."),
        "{}",
        answer.body
    );
}

#[tokio::test]
async fn an_error_page_is_in_the_system_language() {
    let lab = lab_with(&[]);
    set_system_language(&lab, "de_DE");
    // A DNS-rebind check failure: a Host that is neither this system nor an address.
    let request = hyper::Request::get("/")
        .header("host", "evil.example")
        .body(http_body_util::Full::new(bytes::Bytes::new()))
        .unwrap();
    let answer = crate::lab::answer(&lab.router, request, "127.0.0.1:50000".parse().unwrap()).await;
    assert!(answer.body.contains("Ein möglicher <a href=\"http://en.wikipedia.org/wiki/DNS_rebinding\">DNS-Rebind-Angriff</a> wurde erkannt.<br />"), "{}", answer.body);
    assert!(answer
        .body
        .contains("<title>Fehler | labgate.internal</title>"));
}

/// A `/ui/` POST may carry its token in a multipart form, as PHP's `$_POST` reads that too
/// (`ControllerBase::beforeExecuteRoute()` checks `$this->security->checkToken()`).
#[tokio::test]
async fn a_ui_post_reads_its_token_from_a_multipart_form() {
    let lab = lab_with(&[]);
    let (field, token, session) = login_form(&lab.router).await;
    let signed_in = send(
        &lab.router,
        "POST",
        "/",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("content-type", "application/x-www-form-urlencoded".into()),
        ],
        &format!("usernamefld=root&passwordfld={ROOT_PASSWORD}&login=1&{field}={token}"),
    )
    .await;
    let session = signed_in
        .session_cookie()
        .expect("a new session id at login");
    let post = |value: &str| {
        format!(
            "--XyZ\r\nContent-Disposition: form-data; name=\"other\"\r\n\r\nx\r\n\
             --XyZ\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{value}\r\n--XyZ--\r\n"
        )
    };
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("content-type", "multipart/form-data; boundary=XyZ".into()),
    ];
    let page = send(
        &lab.router,
        "POST",
        "/ui/core/firmware",
        &headers,
        &post(&token),
    )
    .await;
    assert_eq!(page.status, 200, "{page:?}");
    let refused = send(
        &lab.router,
        "POST",
        "/ui/core/firmware",
        &headers,
        &post("wrong"),
    )
    .await;
    assert_eq!(refused.status, 403);
}
