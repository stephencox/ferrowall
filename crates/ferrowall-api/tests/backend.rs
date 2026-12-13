//! The configd client against a fake configd on a Unix socket, answering the way
//! service/modules/processhandler.py does: `<result>\n\n` then `\0\0\0`, or a job id for a
//! detached action.

use std::io::{Read, Write};
use std::net::SocketAddr;
use std::os::unix::net::{UnixDatagram, UnixListener};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use bytes::Bytes;
use ferrowall_api::backend::{configdp, Configd, PerRequest};
use ferrowall_api::mvc::router::{Call, Endpoints, Reply};
use ferrowall_api::{router, AppState};
use ferrowall_model::Backend;
use http_body_util::Full;
use hyper::{Request, StatusCode};
use serde_json::json;

/// A fake configd: for each connection, the request it read is sent on the channel and
/// `reply` is written (None: never answer, keep the connection open).
fn fake_configd(socket: &Path, reply: Option<&'static [u8]>) -> mpsc::Receiver<String> {
    let listener = UnixListener::bind(socket).unwrap();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buffer = [0u8; 4096];
            let length = stream.read(&mut buffer).unwrap();
            let _ = sender.send(String::from_utf8_lossy(&buffer[..length]).into_owned());
            match reply {
                Some(reply) => {
                    stream.write_all(reply).unwrap();
                }
                None => {
                    thread::sleep(Duration::from_secs(30));
                }
            }
        }
    });
    receiver
}

/// Log lines sent to a datagram socket in place of /var/run/log.
fn log_socket(dir: &Path) -> (PathBuf, UnixDatagram) {
    let path = dir.join("log");
    let receiver = UnixDatagram::bind(&path).unwrap();
    receiver
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    (path, receiver)
}

fn next_line(receiver: &UnixDatagram) -> String {
    let mut buffer = [0u8; 2048];
    let length = receiver.recv(&mut buffer).unwrap();
    String::from_utf8_lossy(&buffer[..length]).into_owned()
}

#[test]
fn a_reply_is_read_up_to_the_end_marker() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("configd.socket");
    let requests = fake_configd(&socket, Some(b"{\"a\":1}\n\n\0\0\0"));
    let answer = Configd::new(&socket)
        .configd_run("interface list ifconfig")
        .unwrap();
    assert_eq!(answer, "{\"a\":1}\n\n");
    assert_eq!(requests.recv().unwrap(), "interface list ifconfig");
}

#[test]
fn detached_actions_return_the_job_id() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("configd.socket");
    let requests = fake_configd(
        &socket,
        Some(b"b3b4c2a0-0000-4000-8000-000000000001\n\0\0\0"),
    );
    let answer = Configd::new(&socket)
        .run_detached("firmware update")
        .unwrap();
    assert_eq!(answer, "b3b4c2a0-0000-4000-8000-000000000001\n");
    assert_eq!(requests.recv().unwrap(), "&firmware update");
}

#[test]
fn execute_error_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("configd.socket");
    let _requests = fake_configd(&socket, Some(b"Execute error\n\0\0\0"));
    assert!(Configd::new(&socket).configd_run("system reboot").is_err());
}

#[test]
fn a_disconnect_before_the_marker_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("configd.socket");
    let (log, lines) = log_socket(dir.path());
    let _requests = fake_configd(&socket, Some(b"partial"));
    let configd = Configd::new(&socket).with_log(&log);
    assert!(configd.configd_run("system status").is_err());
    let line = next_line(&lines);
    assert!(line.starts_with("<147>1 "), "{line}");
    assert!(line.contains(" configd.py "), "{line}");
    assert!(
        line.ends_with(" - - Configd disconnected while executing : system status"),
        "{line}"
    );
}

#[test]
fn connecting_retries_for_ten_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("configd.socket");
    let (log, lines) = log_socket(dir.path());
    let late = socket.clone();
    let server = thread::spawn(move || {
        thread::sleep(Duration::from_secs(3));
        fake_configd(&late, Some(b"ok\n\n\0\0\0"))
    });
    let started = Instant::now();
    assert_eq!(
        Configd::new(&socket).configd_run("system status").unwrap(),
        "ok\n\n"
    );
    assert!(started.elapsed() >= Duration::from_secs(3));
    drop(server);

    let missing = dir.path().join("missing.socket");
    let started = Instant::now();
    assert!(Configd::new(&missing)
        .with_log(&log)
        .configd_run("system status")
        .is_err());
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_secs(10) && waited < Duration::from_secs(12),
        "{waited:?}"
    );
    assert!(
        next_line(&lines).ends_with(" - - failed waiting for configd (doesn't seem to be running)")
    );
}

#[test]
fn a_reply_slower_than_120_seconds_times_out() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("configd.socket");
    let (log, lines) = log_socket(dir.path());
    let _requests = fake_configd(&socket, None);
    let configd = Configd::new(&socket)
        .with_timeout(Duration::from_secs(1))
        .with_log(&log);
    assert!(configd.configd_run("firmware probe").is_err());
    assert!(next_line(&lines).ends_with(" - - Timeout (1) executing : firmware probe"));
}

#[test]
fn configdp_quotes_like_escapeshellarg() {
    assert_eq!(
        configdp("filter diag", &["a'b", "", "c d"]),
        "filter diag 'a'\\''b' '' 'c d'"
    );
}

#[test]
fn configure_escapes_each_step() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("configd.socket");
    let received = fake_configd(&socket, Some(b"OK\n\n\0\0\0"));
    let configd = Configd::new(&socket);
    // Untrimmed, as configdRun() returns it.
    assert_eq!(configd.configure("time'zone").unwrap(), "OK\n\n");
    assert_eq!(
        received.recv().unwrap(),
        "ferrowall configure 'time'\\''zone'"
    );
}

#[test]
fn per_request_asks_once() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("configd.socket");
    let requests = fake_configd(&socket, Some(b"x\n\n\0\0\0"));
    let configd = Configd::new(&socket);
    let per_request = PerRequest::new(&configd);
    assert_eq!(per_request.configd_run("a b").unwrap(), "x\n\n");
    assert_eq!(per_request.configd_run("a b").unwrap(), "x\n\n");
    assert_eq!(requests.recv().unwrap(), "a b");
    assert!(requests.recv_timeout(Duration::from_millis(300)).is_err());
}

/// Prefetched answers serve the asks that follow; a failed one is handed to the first ask
/// alone, so the next asks configd again, as without the prefetch.
#[test]
fn a_prefetch_answers_as_asking_would() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("configd.socket");
    let requests = fake_configd(&socket, Some(b"x\n\n\0\0\0"));
    let configd = Configd::new(&socket);
    let per_request = PerRequest::new(&configd);
    per_request.prefetch(&["a b", "c d", "a b"]);
    let mut asked = vec![requests.recv().unwrap(), requests.recv().unwrap()];
    asked.sort();
    assert_eq!(asked, ["a b", "c d"]);
    assert_eq!(per_request.configd_run("a b").unwrap(), "x\n\n");
    assert_eq!(per_request.configd_run("c d").unwrap(), "x\n\n");
    assert!(requests.recv_timeout(Duration::from_millis(300)).is_err());

    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("configd.socket");
    let requests = fake_configd(&socket, Some(b"Execute error\n\n\0\0\0"));
    let configd = Configd::new(&socket);
    let per_request = PerRequest::new(&configd);
    per_request.prefetch(&["a b", "c d"]);
    requests.recv().unwrap();
    requests.recv().unwrap();
    assert!(per_request.configd_run("a b").is_err());
    assert!(requests.recv_timeout(Duration::from_millis(300)).is_err());
    assert!(per_request.configd_run("a b").is_err());
    assert_eq!(requests.recv().unwrap(), "a b");
}

fn slow_action(call: Call) -> std::pin::Pin<Box<dyn std::future::Future<Output = Reply> + Send>> {
    Box::pin(async move {
        let _ = call.state.configd.run_async("firmware probe").await;
        Reply::Json(StatusCode::OK, json!([]))
    })
}

#[tokio::test(flavor = "current_thread")]
async fn a_hung_configd_does_not_stall_other_requests() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("configd.socket");
    let _requests = fake_configd(&socket, None);
    let mut api = Endpoints::default();
    api.route("core", "firmware", "probe", slow_action);
    let app = router(
        Arc::new(AppState::new(
            dir.path().join("app"),
            dir.path().join("config.xml"),
            None,
            false,
            // Short, so the call held open ends soon after the test.
            Configd::new(&socket).with_timeout(Duration::from_secs(1)),
        )),
        api,
    );
    let remote: SocketAddr = "127.0.0.1:50000".parse().unwrap();
    let request = |uri: &str| {
        Request::builder()
            .uri(uri)
            .body(Full::new(Bytes::new()))
            .unwrap()
    };
    let hung = app.clone();
    let in_flight = tokio::spawn(async move {
        hung.handle(request("/api/core/firmware/probe"), remote)
            .await
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let started = Instant::now();
    let other = app.handle(request("/api/foo/bar/baz"), remote).await;
    assert_eq!(other.status(), StatusCode::NOT_FOUND);
    assert!(
        started.elapsed() < Duration::from_millis(100),
        "{:?}",
        started.elapsed()
    );
    in_flight.abort();
}
