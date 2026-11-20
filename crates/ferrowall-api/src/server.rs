//! Listening, with TLS from the web GUI's own certificate (`system/webgui/ssl-certref`), as
//! the stock GUI's lighttpd serves it.

use std::convert::Infallible;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use ferrowall_model::{Document, Element};
use http_body_util::{BodyExt, Full, Limited};

use crate::mvc::stream::AnyBody;
use hyper::service::service_fn;
use hyper::{Response, StatusCode};
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use hyper_util::server::conn::auto::Builder;
use rustls::ServerConfig;
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

use crate::mvc::response::{response, HTML};
use crate::{Connection, Router};

/// How long a client may take, and how many connections are served at once. Requests are
/// read before anyone has signed in, so these bound what an anonymous client can hold.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Reading a request's headers, and waiting for the next request on a kept-alive connection.
    pub header_read: Duration,
    /// Completing the TLS handshake.
    pub handshake: Duration,
    /// Reading a request's body once its headers are in.
    pub body: Duration,
    /// Connections served at once; others wait to be accepted.
    pub max_connections: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            header_read: Duration::from_secs(30),
            handshake: Duration::from_secs(10),
            body: Duration::from_secs(60),
            max_connections: 256,
        }
    }
}

/// A TLS configuration with the certificate and key the web GUI uses: the `<cert>` whose
/// `refid` is `system/webgui/ssl-certref`, its `crt` and `prv` base64-encoded PEM.
pub fn tls_config(doc: &Document) -> io::Result<Arc<ServerConfig>> {
    let fail = |what: &str| io::Error::other(format!("web GUI certificate: {what}"));
    let refid = doc
        .root
        .child("system")
        .and_then(|system| system.child("webgui"))
        .and_then(|webgui| webgui.child("ssl-certref"))
        .map(Element::text)
        .filter(|refid| !refid.is_empty())
        .ok_or_else(|| fail("system/webgui/ssl-certref is not set"))?;
    let cert = doc
        .root
        .elements()
        .find(|element| {
            element.name == "cert"
                && element.child("refid").map(Element::text).as_deref() == Some(refid.as_str())
        })
        .ok_or_else(|| fail("no cert with that refid"))?;
    let pem = |name: &str| {
        let text = cert.child(name).map(Element::text).unwrap_or_default();
        base64::engine::general_purpose::STANDARD
            .decode(text.trim())
            .map_err(|_| fail(&format!("{name} is not base64")))
    };
    let chain = CertificateDer::pem_slice_iter(&pem("crt")?)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| fail("crt is not a PEM certificate"))?;
    let key =
        PrivateKeyDer::from_pem_slice(&pem("prv")?).map_err(|_| fail("prv is not a PEM key"))?;
    let mut config =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|err| fail(&err.to_string()))?
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .map_err(|err| fail(&err.to_string()))?;
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

/// Answers every connection on `listener`, over TLS when `tls` is given, until the listener
/// fails, within the default [`Limits`].
pub async fn serve(
    router: Router,
    listener: TcpListener,
    tls: Option<Arc<ServerConfig>>,
) -> io::Result<()> {
    serve_with(router, listener, tls, Limits::default()).await
}

/// [`serve`] within `limits`.
pub async fn serve_with(
    router: Router,
    listener: TcpListener,
    tls: Option<Arc<ServerConfig>>,
    limits: Limits,
) -> io::Result<()> {
    let acceptor = tls.map(TlsAcceptor::from);
    let places = Arc::new(Semaphore::new(limits.max_connections));
    let mut builder = Builder::new(TokioExecutor::new());
    builder
        .http1()
        .timer(TokioTimer::new())
        .header_read_timeout(limits.header_read);
    builder
        .http2()
        .timer(TokioTimer::new())
        .keep_alive_interval(limits.header_read)
        .keep_alive_timeout(limits.header_read);
    let builder = Arc::new(builder);
    loop {
        let Ok(place) = Arc::clone(&places).acquire_owned().await else {
            return Ok(());
        };
        let (tcp, remote) = match listener.accept().await {
            Ok(accepted) => accepted,
            // Running out of descriptors or a reset during accept affects one connection;
            // pausing lets descriptors free up instead of retrying at full speed.
            Err(err) if err.kind() != io::ErrorKind::InvalidInput => {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
            Err(err) => return Err(err),
        };
        let router = router.clone();
        let acceptor = acceptor.clone();
        let builder = Arc::clone(&builder);
        let connection = tcp.local_addr().ok().map(|local| Connection { local });
        tokio::spawn(async move {
            let _place = place;
            let service = service_fn(move |request: hyper::Request<hyper::body::Incoming>| {
                let router = router.clone();
                async move {
                    Ok::<_, Infallible>(
                        answer(router, request, connection, remote, limits.body).await,
                    )
                }
            });
            // A connection that fails mid-way concerns only that client.
            let _ = match acceptor {
                Some(acceptor) => {
                    match tokio::time::timeout(limits.handshake, acceptor.accept(tcp)).await {
                        Ok(Ok(stream)) => {
                            builder
                                .serve_connection(TokioIo::new(stream), service)
                                .await
                        }
                        _ => return,
                    }
                }
                None => builder.serve_connection(TokioIo::new(tcp), service).await,
            };
        });
    }
}

/// One request: its body read within `body_time` and its limit ([`crate::body_limit`]), then
/// routed.
async fn answer(
    router: Router,
    request: hyper::Request<hyper::body::Incoming>,
    connection: Option<Connection>,
    remote: std::net::SocketAddr,
    body_time: Duration,
) -> Response<AnyBody> {
    let (mut parts, body) = request.into_parts();
    if let Some(connection) = connection {
        parts.extensions.insert(connection);
    }
    let limit = crate::body_limit(&parts.method, parts.uri.path());
    let body = match tokio::time::timeout(body_time, Limited::new(body, limit).collect()).await {
        Ok(Ok(body)) => body.to_bytes(),
        Ok(Err(_)) => return response(StatusCode::PAYLOAD_TOO_LARGE, HTML, "").map(AnyBody::from),
        Err(_) => {
            let mut timed_out = response(StatusCode::REQUEST_TIMEOUT, HTML, "");
            timed_out.headers_mut().insert(
                hyper::header::CONNECTION,
                hyper::header::HeaderValue::from_static("close"),
            );
            return timed_out.map(AnyBody::from);
        }
    };
    router
        .handle(hyper::Request::from_parts(parts, Full::new(body)), remote)
        .await
}
