//! Connections that hold the server without finishing a request: unfinished headers, a body
//! that never arrives, an idle keep-alive, and more connections than the server takes at once.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ferrowall_api::backend::Configd;
use ferrowall_api::mvc::router::Endpoints;
use ferrowall_api::server::{self, Limits};
use ferrowall_api::{router, AppState};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const SHORT: Limits = Limits {
    header_read: Duration::from_secs(1),
    handshake: Duration::from_secs(1),
    body: Duration::from_secs(1),
    max_connections: 2,
};

async fn server(limits: Limits) -> (std::net::SocketAddr, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let app = router(
        Arc::new(AppState::new(
            dir.path().join("app"),
            dir.path().join("config.xml"),
            None,
            false,
            Configd::installed(),
        )),
        Endpoints::default(),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(server::serve_with(app, listener, None, limits));
    (address, dir)
}

/// Reads until the server closes the connection: what it sent, and how long that took.
async fn until_closed(stream: &mut TcpStream) -> (String, Duration) {
    let started = Instant::now();
    let mut text = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut text)).await;
    assert!(read.is_ok(), "the server kept the connection open");
    (
        String::from_utf8_lossy(&text).into_owned(),
        started.elapsed(),
    )
}

#[tokio::test]
async fn unfinished_headers_are_dropped() {
    let (address, _dir) = server(SHORT).await;
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n")
        .await
        .unwrap();
    let (_, waited) = until_closed(&mut stream).await;
    assert!(waited < Duration::from_secs(5), "{waited:?}");
}

#[tokio::test]
async fn a_body_that_never_arrives_is_dropped() {
    let (address, _dir) = server(SHORT).await;
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream
        .write_all(b"POST /api/core/menu/tree HTTP/1.1\r\nHost: x\r\nContent-Length: 100\r\n\r\n{")
        .await
        .unwrap();
    let (text, waited) = until_closed(&mut stream).await;
    assert!(waited < Duration::from_secs(5), "{waited:?}");
    assert!(
        text.is_empty() || text.starts_with("HTTP/1.1 408"),
        "{text}"
    );
}

#[tokio::test]
async fn an_idle_keep_alive_connection_is_closed() {
    let (address, _dir) = server(SHORT).await;
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream
        .write_all(b"GET /nothing HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    let (text, waited) = until_closed(&mut stream).await;
    assert!(text.starts_with("HTTP/1.1 404"), "{text}");
    assert!(waited < Duration::from_secs(5), "{waited:?}");
}

#[tokio::test]
async fn connections_beyond_the_limit_wait_their_turn() {
    let (address, _dir) = server(Limits {
        header_read: Duration::from_secs(30),
        ..SHORT
    })
    .await;
    // Two connections that send nothing hold both places.
    let first = TcpStream::connect(address).await.unwrap();
    let _second = TcpStream::connect(address).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut third = TcpStream::connect(address).await.unwrap();
    third
        .write_all(b"GET /nothing HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut byte = [0u8; 1];
    let early = tokio::time::timeout(Duration::from_millis(700), third.read(&mut byte)).await;
    assert!(early.is_err(), "answered beyond the limit");
    drop(first);
    let (text, _) = until_closed(&mut third).await;
    assert!(
        format!("{}{text}", byte[0] as char).contains("404"),
        "{text}"
    );
}
