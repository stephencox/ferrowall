//! An answer streamed as configd writes it (`ApiControllerBase::configdStream()`, sent by
//! `Mvc\Response::send()` from the socket), beside the buffered answers every other action
//! gives.

use std::convert::Infallible;
use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::Bytes;
use http_body_util::Full;
use hyper::body::{Body, Frame, SizeHint};
use tokio::sync::mpsc;

/// A response body: buffered, or chunks as they come.
#[derive(Debug)]
pub enum AnyBody {
    Full(Full<Bytes>),
    Stream(mpsc::Receiver<Bytes>),
}

impl From<Full<Bytes>> for AnyBody {
    fn from(body: Full<Bytes>) -> AnyBody {
        AnyBody::Full(body)
    }
}

impl Body for AnyBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        match self.get_mut() {
            AnyBody::Full(body) => Pin::new(body).poll_frame(cx),
            AnyBody::Stream(chunks) => chunks
                .poll_recv(cx)
                .map(|chunk| chunk.map(|bytes| Ok(Frame::data(bytes)))),
        }
    }

    fn is_end_stream(&self) -> bool {
        match self {
            AnyBody::Full(body) => body.is_end_stream(),
            AnyBody::Stream(_) => false,
        }
    }

    fn size_hint(&self) -> SizeHint {
        match self {
            AnyBody::Full(body) => body.size_hint(),
            AnyBody::Stream(_) => SizeHint::default(),
        }
    }
}

/// A streamed answer: its headers, then configd's output as it is read.
#[derive(Debug)]
pub struct Streamed {
    pub headers: Vec<(&'static str, String)>,
    pub chunks: mpsc::Receiver<Bytes>,
}

/// `ApiControllerBase::configdStream()`: configd's output for `event` streamed with
/// `headers` and `X-Accel-Buffering: no` (so a reverse proxy passes it on at once); or, with
/// every slot taken, the text saying so.
pub fn configd_stream(
    call: &crate::mvc::router::Call,
    event: &str,
    poll_timeout: std::time::Duration,
    escape: bool,
    mut headers: Vec<(&'static str, String)>,
) -> crate::mvc::router::Reply {
    use crate::mvc::router::Reply;
    match call.state.configd.stream(event, poll_timeout, escape) {
        Some(chunks) => {
            headers.push(("x-accel-buffering", "no".into()));
            Reply::Stream(Streamed { headers, chunks })
        }
        None => Reply::Text(
            hyper::StatusCode::OK,
            ferrowall_model::sprintf(
                call.catalog
                    .gettext("Unable to open stream, max slots (%d) used"),
                &[&crate::backend::MAX_STREAMS.to_string()],
            ),
        ),
    }
}
