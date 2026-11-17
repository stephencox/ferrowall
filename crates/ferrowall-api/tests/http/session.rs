//! Sessions: their cookie, their files, their timeout, and a new id at login.

use std::os::unix::fs::PermissionsExt;

use crate::lab::{answer, lab_with, send, sign_in, ROOT_PASSWORD};
use ferrowall_api::mvc::session::{valid_id, SessionStore};

#[tokio::test]
async fn the_session_cookie_never_touches_phpsessid() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    for (uri, cookie) in [
        ("/", format!("ferrowall_session={session}")),
        ("/index.php?logout", format!("ferrowall_session={session}")),
    ] {
        let answer = send(&lab.router, "GET", uri, &[("cookie", cookie)], "").await;
        assert!(
            answer
                .cookies
                .iter()
                .all(|cookie| !cookie.contains("PHPSESSID")),
            "{uri}: {:?}",
            answer.cookies
        );
    }
    // A PHP GUI session is not a ferrowall session.
    let php_only = send(
        &lab.router,
        "GET",
        "/ui/core/firmware",
        &[("cookie", format!("PHPSESSID={session}"))],
        "",
    )
    .await;
    assert_eq!(php_only.status, 302);
    assert_eq!(
        php_only.location.as_deref(),
        Some("/?url=/ui/core/firmware")
    );
}

#[tokio::test]
async fn a_session_id_outside_its_alphabet_is_no_session() {
    let lab = lab_with(&[]);
    std::fs::write(lab.dir.path().join("x"), "{\"Username\":\"root\"}").unwrap();
    for id in [
        "../x".to_string(),
        String::new(),
        "a".repeat(2048),
        format!("{}/", "a".repeat(42)),
    ] {
        assert!(!valid_id(&id));
        assert!(lab.state.sessions.find(&id).is_none());
        let answer = send(
            &lab.router,
            "GET",
            "/ui/core/firmware",
            &[("cookie", format!("ferrowall_session={id}"))],
            "",
        )
        .await;
        assert_eq!(answer.status, 302, "{id}");
    }
}

#[tokio::test]
async fn sessions_survive_a_restart() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let again = SessionStore::new(lab.state.sessions.dir());
    assert_eq!(again.find(&session).unwrap().username(), Some("root"));
}

#[tokio::test]
async fn session_files_are_private() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let dir = lab.state.sessions.dir();
    let mode =
        |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(dir), 0o700);
    assert_eq!(mode(&dir.join(&session)), 0o600);
}

#[tokio::test]
async fn an_idle_session_times_out() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let mut stored = lab.state.sessions.find(&session).unwrap();
    stored.set("last_access", 1000);
    lab.state.sessions.save(&stored).unwrap();
    let answer = send(
        &lab.router,
        "GET",
        "/ui/core/firmware",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    assert_eq!(answer.status, 302);
    assert_eq!(answer.location.as_deref(), Some("/?url=/ui/core/firmware"));
    assert_eq!(lab.state.sessions.find(&session).unwrap().username(), None);
}

#[tokio::test]
async fn login_replaces_the_session_id() {
    let lab = lab_with(&[]);
    let (_, _, before) = crate::lab::login_form(&lab.router).await;
    let (after, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    assert_ne!(before, after);
    assert!(valid_id(&after));
}

#[tokio::test]
async fn http2_requests_take_their_host_from_the_authority() {
    // Over HTTP/2 a browser sends `:authority`, which hyper puts in the URI, and no `Host`.
    let lab = lab_with(&[]);
    let request = hyper::Request::builder()
        .method("GET")
        .uri("https://192.0.2.1/")
        .version(hyper::Version::HTTP_2)
        .body(http_body_util::Full::new(hyper::body::Bytes::new()))
        .unwrap();
    let page = answer(&lab.router, request, "192.0.2.50:50000".parse().unwrap()).await;
    assert_eq!(page.status, 200);
    assert!(page.body.contains("usernamefld"), "{}", page.body);
}

#[tokio::test]
async fn a_session_cookie_in_its_own_cookie_field_is_found() {
    // Over HTTP/2 browsers send each cookie in its own field, the PHP GUI's first.
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let mut request = hyper::Request::builder()
        .method("GET")
        .uri("/ui/core/license")
        .header("host", "localhost")
        .header("cookie", "PHPSESSID=abc")
        .header("cookie", "cookie_test=1")
        .header("cookie", format!("ferrowall_session={session}"));
    request = request.version(hyper::Version::HTTP_2);
    let request = request
        .body(http_body_util::Full::new(hyper::body::Bytes::new()))
        .unwrap();
    let page = answer(&lab.router, request, "127.0.0.1:50000".parse().unwrap()).await;
    assert_eq!(page.status, 200, "{page:?}");
    assert!(page.body.contains("csrf-token"), "{}", page.body);
}

#[test]
fn a_logout_is_not_undone_by_a_request_already_running() {
    let dir = tempfile::tempdir().unwrap();
    let store = SessionStore::new(dir.path().join("sessions"));
    let mut session = store.start();
    session.set("Username", "root");
    store.save(&session).unwrap();
    // An API request loads the session, the logout destroys it, then the request saves.
    let mut running = store.find(&session.id).unwrap();
    store.destroy(&session.id);
    running.set("last_access", 1);
    store.save(&running).unwrap();
    assert!(store.find(&session.id).is_none());
}

#[test]
fn concurrent_saves_of_one_session_never_leave_it_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    let store = SessionStore::new(dir.path().join("sessions"));
    let mut session = store.start();
    session.set("padding", "x".repeat(256 * 1024));
    store.save(&session).unwrap();
    session.is_new = false;
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writers: Vec<_> = (0..4)
        .map(|_| {
            let (store, session) = (store.clone(), session.clone());
            std::thread::spawn(move || {
                for _ in 0..100 {
                    store.save(&session).unwrap();
                }
            })
        })
        .collect();
    let reader = {
        let (store, id, done) = (
            store.clone(),
            session.id.clone(),
            std::sync::Arc::clone(&done),
        );
        std::thread::spawn(move || {
            let mut misses = 0;
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                if store.find(&id).is_none() {
                    misses += 1;
                }
            }
            misses
        })
    };
    for writer in writers {
        writer.join().unwrap();
    }
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(
        reader.join().unwrap(),
        0,
        "a reader found the session unreadable"
    );
}
