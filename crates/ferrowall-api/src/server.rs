//! Listening, with TLS from the web GUI's own certificate (`system/webgui/ssl-certref`), as
//! the stock GUI's lighttpd serves it.

use std::convert::Infallible;
use std::io;
use std::sync::Arc;

use base64::Engine;
use ferrowall_model::{Document, Element};
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder;
use rustls::ServerConfig;
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use crate::{Connection, Router};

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
/// fails.
pub async fn serve(
    router: Router,
    listener: TcpListener,
    tls: Option<Arc<ServerConfig>>,
) -> io::Result<()> {
    let acceptor = tls.map(TlsAcceptor::from);
    loop {
        let (tcp, remote) = match listener.accept().await {
            Ok(accepted) => accepted,
            // Running out of descriptors or a reset during accept affects one connection.
            Err(err) if err.kind() != io::ErrorKind::InvalidInput => continue,
            Err(err) => return Err(err),
        };
        let router = router.clone();
        let acceptor = acceptor.clone();
        let connection = tcp.local_addr().ok().map(|local| Connection { local });
        tokio::spawn(async move {
            let service = service_fn(move |mut request: hyper::Request<hyper::body::Incoming>| {
                let router = router.clone();
                if let Some(connection) = connection {
                    request.extensions_mut().insert(connection);
                }
                async move { Ok::<_, Infallible>(router.handle(request, remote).await) }
            });
            let builder = Builder::new(TokioExecutor::new());
            // A connection that fails mid-way concerns only that client.
            let _ = match acceptor {
                Some(acceptor) => match acceptor.accept(tcp).await {
                    Ok(stream) => {
                        builder
                            .serve_connection(TokioIo::new(stream), service)
                            .await
                    }
                    Err(_) => return,
                },
                None => builder.serve_connection(TokioIo::new(tcp), service).await,
            };
        });
    }
}
