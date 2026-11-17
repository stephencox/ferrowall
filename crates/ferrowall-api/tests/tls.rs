//! The web GUI's certificate, served over TLS. The certificate is made with openssl in a temp
//! directory, so no key is ever kept in the repository.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use base64::Engine;
use ferrowall_api::backend::Configd;
use ferrowall_api::mvc::router::Endpoints;
use ferrowall_api::{router, server, AppState};
use ferrowall_model::Document;
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, ServerName};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A self-signed certificate for `localhost`: its PEM and its key's PEM.
fn certificate(dir: &Path) -> (String, String) {
    let status = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=localhost",
        ])
        .args([
            "-addext",
            "subjectAltName=DNS:localhost",
            "-addext",
            "basicConstraints=critical,CA:FALSE",
            "-keyout",
        ])
        .arg(dir.join("key.pem"))
        .arg("-out")
        .arg(dir.join("cert.pem"))
        .output()
        .expect("openssl");
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    (
        std::fs::read_to_string(dir.join("cert.pem")).unwrap(),
        std::fs::read_to_string(dir.join("key.pem")).unwrap(),
    )
}

#[tokio::test]
async fn tls_serves_the_webgui_certificate() {
    let dir = tempfile::tempdir().unwrap();
    let (cert, key) = certificate(dir.path());
    let b64 = |pem: &str| base64::engine::general_purpose::STANDARD.encode(pem);
    let config = format!(
        "<opnsense><system><webgui><protocol>https</protocol><ssl-certref>c1</ssl-certref></webgui></system>\
         <cert><refid>c1</refid><descr>Web GUI TLS certificate</descr><crt>{}</crt><prv>{}</prv></cert></opnsense>",
        b64(&cert),
        b64(&key)
    );
    let tls = server::tls_config(&Document::parse(&config).unwrap()).unwrap();
    let app = router(
        Arc::new(AppState::new(
            dir.path().join("app"),
            dir.path().join("config.xml"),
            None,
            true,
            Configd::installed(),
        )),
        Endpoints::default(),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(server::serve(app, listener, Some(tls)));

    // A client that trusts only the test certificate: the handshake succeeds only if that is
    // the certificate served.
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_slice(cert.as_bytes()).unwrap())
        .unwrap();
    let client = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    let connector = tokio_rustls::TlsConnector::from(Arc::new(client));
    let tcp = tokio::net::TcpStream::connect(address).await.unwrap();
    let mut stream = connector
        .connect(ServerName::try_from("localhost").unwrap(), tcp)
        .await
        .unwrap();
    stream
        .write_all(b"GET /api/foo/bar/baz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
    assert!(
        answer.ends_with("{\"errorMessage\":\"Endpoint not found\"}"),
        "{answer}"
    );
}

#[tokio::test]
async fn a_tls_handshake_that_never_starts_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let (cert, key) = certificate(dir.path());
    let b64 = |pem: &str| base64::engine::general_purpose::STANDARD.encode(pem);
    let config = format!(
        "<opnsense><system><webgui><ssl-certref>c1</ssl-certref></webgui></system>\
         <cert><refid>c1</refid><crt>{}</crt><prv>{}</prv></cert></opnsense>",
        b64(&cert),
        b64(&key)
    );
    let tls = server::tls_config(&Document::parse(&config).unwrap()).unwrap();
    let app = router(
        Arc::new(AppState::new(
            dir.path().join("app"),
            dir.path().join("config.xml"),
            None,
            true,
            Configd::installed(),
        )),
        Endpoints::default(),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let limits = server::Limits {
        handshake: std::time::Duration::from_secs(1),
        ..server::Limits::default()
    };
    tokio::spawn(server::serve_with(app, listener, Some(tls), limits));
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let mut rest = Vec::new();
    let closed = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        stream.read_to_end(&mut rest),
    )
    .await;
    assert!(
        closed.is_ok(),
        "the server waited for a handshake that never came"
    );
}
