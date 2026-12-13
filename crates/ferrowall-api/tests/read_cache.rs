//! The request hook of the read cache: a request that only reads leaves the kept answers, and
//! every other one (an API write or action, a legacy page's POST or acting link, an upload)
//! empties them before it is routed, whatever its route answers.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use bytes::Bytes;
use ferrowall_api::backend::Configd;
use ferrowall_api::mvc::router::Endpoints;
use ferrowall_api::{router, AppState};
use http_body_util::Full;
use hyper::{Method, Request};

/// Whether an answer kept before `method uri` went through the router is still kept after.
async fn kept_after(method: Method, uri: &str) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let state = Arc::new(AppState::new(
        dir.path().join("app"),
        dir.path().join("config.xml"),
        None,
        false,
        Configd::installed(),
    ));
    let app = router(Arc::clone(&state), Endpoints::default());
    let calls = Arc::new(AtomicUsize::new(0));
    let status = {
        let calls = Arc::clone(&calls);
        move || {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok("running".to_string())
        }
    };
    state
        .reads
        .get_or_run("ipsec status", status.clone())
        .unwrap();
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Full::new(Bytes::from_static(b"x=1")))
        .unwrap();
    let remote: SocketAddr = "127.0.0.1:50000".parse().unwrap();
    app.handle(request, remote).await;
    state.reads.get_or_run("ipsec status", status).unwrap();
    calls.load(Ordering::SeqCst) == 1
}

#[tokio::test]
async fn a_read_post_leaves_the_kept_answers() {
    assert!(kept_after(Method::POST, "/api/ipsec/service/status").await);
    assert!(kept_after(Method::POST, "/api/firewall/alias/search_item").await);
}

#[tokio::test]
async fn a_get_leaves_the_kept_answers() {
    assert!(kept_after(Method::GET, "/api/ipsec/service/status").await);
    assert!(kept_after(Method::GET, "/firewall_schedule.php").await);
}

#[tokio::test]
async fn an_api_action_empties_the_cache() {
    assert!(!kept_after(Method::POST, "/api/core/service/restart/x").await);
    assert!(!kept_after(Method::POST, "/api/firewall/alias/set_item/1").await);
}

#[tokio::test]
async fn a_legacy_save_empties_the_cache() {
    assert!(!kept_after(Method::POST, "/system_general.php").await);
    assert!(!kept_after(Method::POST, "/ferrowall/www/system_general.php").await);
}

#[tokio::test]
async fn a_legacy_link_that_acts_empties_the_cache() {
    assert!(!kept_after(Method::GET, "/firewall_schedule.php?act=del&id=0").await);
    assert!(
        !kept_after(
            Method::GET,
            "/ferrowall/www/firewall_schedule.php?act=del&id=0"
        )
        .await
    );
}

#[tokio::test]
async fn an_upload_empties_the_cache() {
    assert!(!kept_after(Method::POST, "/ferrowall/www/diag_backup.php").await);
}

#[tokio::test]
async fn any_other_method_empties_the_cache() {
    assert!(!kept_after(Method::DELETE, "/api/x/y").await);
    assert!(!kept_after(Method::PUT, "/ui/core/dashboard").await);
}
