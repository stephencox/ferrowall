//! `Core/Backend.php`: actions sent to configd over its Unix socket.
//!
//! The request is the action text with no newline (`&` in front to detach). configd answers
//! with the output and `\0\0\0`; a detached action answers with its job id. Where PHP gives an
//! empty string on failure, this gives an error: an answer is never made up (Model core,
//! configd failures).

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use bytes::Bytes;
use ferrowall_model::syslog::{self, Facility, Severity};
use ferrowall_model::{Backend, Error};
use tokio::sync::mpsc::Receiver;

use crate::read_cache::ReadCache;

const SOCKET: &str = "/var/run/configd.socket";
const END_OF_STREAM: &str = "\0\0\0";
const LOG_SOCKET: &str = "/var/run/log";

/// configd, with `configdRun()`'s limits: 10 s to connect, retried once a second; 2 s per
/// read; 120 s for the whole answer.
#[derive(Debug, Clone)]
pub struct Configd {
    socket: PathBuf,
    connect_timeout: Duration,
    poll_timeout: Duration,
    timeout: Duration,
    log: PathBuf,
    /// The streams open now (`configdStream()`'s slot lock files), shared by every clone.
    streams: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

/// `ApiControllerBase::$max_configd_streams`.
pub const MAX_STREAMS: usize = 15;

/// One of the [`MAX_STREAMS`] slots, given back when the stream ends.
struct Slot(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Configd {
    pub fn new(socket: impl AsRef<Path>) -> Configd {
        Configd {
            socket: socket.as_ref().to_path_buf(),
            connect_timeout: Duration::from_secs(10),
            poll_timeout: Duration::from_secs(2),
            timeout: Duration::from_secs(120),
            log: PathBuf::from(LOG_SOCKET),
            streams: std::sync::Arc::default(),
        }
    }

    /// The system's configd, at `/var/run/configd.socket`.
    pub fn installed() -> Configd {
        Configd::new(SOCKET)
    }

    /// The limit on a whole answer, 120 s unless changed (for tests).
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Configd {
        self.timeout = timeout;
        self
    }

    /// Where log lines go, `/var/run/log` unless changed (for tests).
    #[must_use]
    pub fn with_log(mut self, socket: impl AsRef<Path>) -> Configd {
        self.log = socket.as_ref().to_path_buf();
        self
    }

    /// `configdRun($event)` as PHP returns it: the answer, `Execute error…` as configd said
    /// it, nothing for any other failure (a timeout, configd not there).
    pub fn php_answer(&self, event: &str) -> String {
        php_answer(self, event)
    }

    /// `configdRun($action, true)`: starts the action and returns its job id line.
    pub fn run_detached(&self, action: &str) -> Result<String, Error> {
        self.run(action, true)
    }

    /// One step of `ferrowall-configure.php`, the port's helper for the PHP configure
    /// functions with no configd action or plugin hook (see PORT.md). configd fills an
    /// action's parameters exactly, so each step is its own call.
    pub fn configure(&self, step: &str) -> Result<String, Error> {
        self.configd_run(&configdp("ferrowall configure", &[step]))
    }

    /// `configd_run()` from async code: the blocking socket I/O runs on tokio's blocking
    /// pool, so a slow configd holds no worker.
    pub async fn run_async(&self, action: &str) -> Result<String, Error> {
        let configd = self.clone();
        let owned = action.to_string();
        tokio::task::spawn_blocking(move || configd.configd_run(&owned))
            .await
            .map_err(|_| Error::Model(format!("configd call {action} did not finish")))?
    }

    fn error(&self, message: &str) -> Error {
        // Syslog('configd.py', null, LOG_LOCAL2): LOG_ODELAY | LOG_PID.
        syslog::log_to(
            &self.log,
            Facility::Local2,
            Severity::Error,
            "configd.py",
            message,
        );
        Error::Model(message.to_string())
    }

    /// `configdStream()`: connects, retrying once a second while the socket is missing or
    /// refuses, until `connect_timeout`.
    fn connect(&self, event: &str) -> Result<UnixStream, Error> {
        let mut waited = Duration::ZERO;
        loop {
            let attempt = UnixStream::connect(&self.socket);
            match attempt {
                Ok(stream) => return Ok(stream),
                Err(err) => {
                    thread::sleep(Duration::from_secs(1));
                    waited += Duration::from_secs(1);
                    if waited >= self.connect_timeout {
                        return Err(if self.socket.exists() {
                            self.error(&format!(
                                "Failed to connect to configd socket: {} while executing {event}",
                                strerror(&err)
                            ))
                        } else {
                            self.error("failed waiting for configd (doesn't seem to be running)")
                        });
                    }
                }
            }
        }
    }

    /// `configdpStream()` as `Mvc\Response::send()` passes it on: `event` sent, then what
    /// configd writes, read until it closes or a read waits `poll_timeout`. `escape` sends it
    /// line by line, each with `htmlspecialchars($line, ENT_NOQUOTES)`; otherwise as read
    /// (`fpassthru()`). Nothing comes when configd can't be reached, as PHP sends no body.
    /// `None` when [`MAX_STREAMS`] streams are open already; a stream holds its slot until
    /// it ends.
    pub fn stream(
        &self,
        event: &str,
        poll_timeout: Duration,
        escape: bool,
    ) -> Option<Receiver<Bytes>> {
        use std::sync::atomic::Ordering;
        self.streams
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |open| {
                (open < MAX_STREAMS).then_some(open + 1)
            })
            .ok()?;
        let slot = Slot(std::sync::Arc::clone(&self.streams));
        let (sender, receiver) = tokio::sync::mpsc::channel(16);
        let configd = self.clone();
        let event = event.to_string();
        thread::spawn(move || {
            let _slot = slot;
            let Ok(mut stream) = configd.connect(&event) else {
                return;
            };
            if stream.set_read_timeout(Some(poll_timeout)).is_err()
                || stream.write_all(event.as_bytes()).is_err()
            {
                return;
            }
            let mut pending: Vec<u8> = Vec::new();
            let mut buffer = [0u8; 65536];
            let send = |bytes: Vec<u8>| sender.blocking_send(Bytes::from(bytes)).is_ok();
            loop {
                let length = match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(length) => length,
                };
                if !escape {
                    if !send(buffer[..length].to_vec()) {
                        return;
                    }
                    continue;
                }
                pending.extend_from_slice(&buffer[..length]);
                while let Some(at) = pending.iter().position(|byte| *byte == b'\n') {
                    let line: Vec<u8> = pending.drain(..=at).collect();
                    if !send(escape_noquotes(&line)) {
                        return;
                    }
                }
            }
            if !pending.is_empty() {
                send(escape_noquotes(&pending));
            }
        });
        Some(receiver)
    }

    fn run(&self, event: &str, detach: bool) -> Result<String, Error> {
        let mut stream = self.connect(event)?;
        stream.set_read_timeout(Some(self.poll_timeout))?;
        let request = if detach {
            format!("&{event}")
        } else {
            event.to_string()
        };
        stream.write_all(request.as_bytes())?;
        let started = Instant::now();
        let mut answer = Vec::new();
        let mut buffer = [0u8; 65536];
        loop {
            let eof = match stream.read(&mut buffer) {
                Ok(0) => true,
                Ok(length) => {
                    answer.extend_from_slice(&buffer[..length]);
                    false
                }
                Err(err)
                    if matches!(
                        err.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) =>
                {
                    false
                }
                Err(err) => return Err(err.into()),
            };
            let text = String::from_utf8_lossy(&answer);
            if text.contains(END_OF_STREAM) {
                break;
            }
            if started.elapsed() > self.timeout {
                return Err(self.error(&format!(
                    "Timeout ({}) executing : {event}",
                    self.timeout.as_secs()
                )));
            }
            if eof {
                return Err(self.error(&format!("Configd disconnected while executing : {event}")));
            }
        }
        let text = String::from_utf8_lossy(&answer).into_owned();
        if text.starts_with("Execute error") {
            return Err(Error::Model(format!(
                "configd: {event}: {}",
                text.trim_end_matches('\0').trim()
            )));
        }
        Ok(text.replace(END_OF_STREAM, ""))
    }
}

impl Backend for Configd {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        self.run(action, false)
    }
}

/// `configdRun($event)` as PHP returns it, from `backend`.
fn php_answer(backend: &dyn Backend, event: &str) -> String {
    match backend.configd_run(event) {
        Ok(answer) => answer,
        Err(Error::Model(message)) => message
            .strip_prefix(&format!("configd: {event}: "))
            .filter(|text| text.starts_with("Execute error"))
            .map(String::from)
            .unwrap_or_default(),
        Err(_) => String::new(),
    }
}

/// `htmlspecialchars($text, ENT_NOQUOTES)`: `&`, `<` and `>`, on bytes.
fn escape_noquotes(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for byte in text {
        match byte {
            b'&' => out.extend_from_slice(b"&amp;"),
            b'<' => out.extend_from_slice(b"&lt;"),
            b'>' => out.extend_from_slice(b"&gt;"),
            other => out.push(*other),
        }
    }
    out
}

/// The text of an OS error as PHP's stream functions give it, without Rust's
/// ` (os error N)`.
fn strerror(err: &std::io::Error) -> String {
    let text = err.to_string();
    match text.find(" (os error") {
        Some(at) => text[..at].to_string(),
        None => text,
    }
}

/// `escapeshellarg()`: in single quotes, each `'` written as `'\''`.
pub fn escapeshellarg(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// `configdpRun()`'s action text: each parameter appended quoted.
pub fn configdp(action: &str, params: &[&str]) -> String {
    let mut event = action.to_string();
    for param in params {
        event.push(' ');
        event.push_str(&escapeshellarg(param));
    }
    event
}

/// The read-only actions whose answers a read request may take from the read cache: each
/// one exactly, or followed by its arguments. A detached firmware or IDS job changes its
/// actions' answers after the request that started it emptied the cache, and the UI reads
/// them again the moment the job ends, so none of theirs is here (`firmware feed` is the
/// forum's news).
const CACHED_ACTIONS: &[&str] = &[
    "service list",
    "interface list ifconfig",
    "interface list macdb",
    "interface list assign-opts",
    "interface list stats",
    "interface routes list -n json",
    "interface address",
    "interface gateways list",
    "interface gateways status",
    "interface show top",
    "filter list diverts",
    "filter list rule_ids",
    "filter list states",
    "filter list non_mvc_rules",
    "filter diag top",
    // Without a digest only: see `is_live_log_poll`.
    "filter read log",
    "system list locales",
    "system list timezones",
    "system sysctl gather",
    "system sysctl defaults",
    "system sysctl values",
    "system show mbuf",
    "system show vmstat_mem",
    "system sensors",
    "system diag activity json",
    "system diag log",
    "system openssl version",
    "health list",
    "health fetch",
    "unbound qstats rolling",
    "unbound qstats clients",
    "unbound qstats totals",
    "unbound qstats query",
    "unbound qstats details",
    "ipsec list spd",
    "ipsec list sad",
    "kea list leases4",
    "kea list leases6",
    "dnsmasq list leases",
    "firmware feed",
];

/// Whether `action` is the live log's poll: `filter read log` with a digest, the entries after
/// the newest one shown (`'<limit>' '<digest>'`, as `logAction()` sends it). Only the log
/// without one (the live log's seed, `'<limit>' ''`, and the statistics' `'<limit>'`) may be
/// cached: a quiet log keeps its digest, and a kept empty answer would hold the next entries
/// back for seconds. Any other spelling counts as a poll.
fn is_live_log_poll(action: &str) -> bool {
    let Some(args) = action.strip_prefix("filter read log ") else {
        return false;
    };
    let args = args.strip_suffix(" ''").unwrap_or(args);
    let plain_limit = args
        .strip_prefix('\'')
        .and_then(|args| args.strip_suffix('\''))
        .is_some_and(|limit| !limit.contains('\''));
    !plain_limit
}

/// Whether a read request may take `action`'s answer from the read cache: one of
/// [`CACHED_ACTIONS`] (the live log's polls aside), or a service's status as
/// `ApiMutableServiceControllerBase` asks it (`'<service>' status`).
pub fn is_cached_action(action: &str) -> bool {
    if is_live_log_poll(action) {
        return false;
    }
    let service_status = action
        .strip_suffix(" status")
        .and_then(|service| service.strip_prefix('\''))
        .and_then(|service| service.strip_suffix('\''))
        .is_some_and(|service| !service.is_empty() && !service.contains(['\'', ' ']));
    service_status
        || CACHED_ACTIONS.iter().any(|cached| {
            action
                .strip_prefix(cached)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
}

/// configd as one request reaches it: in a read request ([`crate::read_cache::is_read_request`])
/// the answers to [`CACHED_ACTIONS`] come from the read cache, keyed by the action's text, as
/// configd gave them (translation happens after, in the caller). Any other request asks
/// configd every time: it empties the cache as it starts, so an answer it kept would be
/// served again later in that same request, a status read after its own stop included.
#[derive(Debug, Clone)]
pub struct RequestConfigd {
    configd: Configd,
    reads: Option<ReadCache>,
}

impl RequestConfigd {
    /// configd for a request: `reads` is the read cache for a read request, `None` otherwise.
    pub fn new(configd: &Configd, reads: Option<&ReadCache>) -> RequestConfigd {
        RequestConfigd {
            configd: configd.clone(),
            reads: reads.cloned(),
        }
    }

    /// `configd_run()` from async code, on tokio's blocking pool as [`Configd::run_async`].
    pub async fn run_async(&self, action: &str) -> Result<String, Error> {
        let configd = self.clone();
        let owned = action.to_string();
        tokio::task::spawn_blocking(move || configd.configd_run(&owned))
            .await
            .map_err(|_| Error::Model(format!("configd call {action} did not finish")))?
    }

    /// [`Configd::php_answer`], the answer taken from the read cache where it may be.
    pub fn php_answer(&self, event: &str) -> String {
        php_answer(self, event)
    }
}

impl Backend for RequestConfigd {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        match &self.reads {
            Some(reads) if is_cached_action(action) => {
                let configd = self.configd.clone();
                let owned = action.to_string();
                reads.get_or_run(action, move || configd.configd_run(&owned))
            }
            _ => self.configd.configd_run(action),
        }
    }
}

/// `actions` asked of `backend` together, each on its own thread; their answers in the
/// same order. Each thread runs in the caller's tokio runtime, if any, so the read cache
/// can refresh what it serves in the background as it does for the caller.
fn run_together(backend: &dyn Backend, actions: &[&str]) -> Vec<Result<String, Error>> {
    let runtime = tokio::runtime::Handle::try_current().ok();
    let runtime = runtime.as_ref();
    thread::scope(|scope| {
        let running: Vec<_> = actions
            .iter()
            .map(|action| {
                let thread = scope.spawn(move || {
                    let _entered = runtime.map(tokio::runtime::Handle::enter);
                    backend.configd_run(action)
                });
                (action, thread)
            })
            .collect();
        running
            .into_iter()
            .map(|(action, thread)| {
                thread.join().unwrap_or_else(|_| {
                    Err(Error::Model(format!(
                        "configd call {action} did not finish"
                    )))
                })
            })
            .collect()
    })
}

/// A backend that asks configd at most once per action within one request; the model's list
/// fields may ask the same action for every item.
pub struct PerRequest<'a> {
    configd: &'a dyn Backend,
    answers: Mutex<HashMap<String, String>>,
    /// Prefetched actions that failed, each handed to the first ask as asking it would have.
    failed: Mutex<HashMap<String, Error>>,
}

impl<'a> PerRequest<'a> {
    pub fn new(configd: &'a dyn Backend) -> PerRequest<'a> {
        PerRequest {
            configd,
            answers: Mutex::new(HashMap::new()),
            failed: Mutex::new(HashMap::new()),
        }
    }

    fn answers(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.answers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn failed(&self) -> std::sync::MutexGuard<'_, HashMap<String, Error>> {
        self.failed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl std::fmt::Debug for PerRequest<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PerRequest").finish_non_exhaustive()
    }
}

impl Backend for PerRequest<'_> {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        if let Some(answer) = self.answers().get(action) {
            return Ok(answer.clone());
        }
        if let Some(error) = self.failed().remove(action) {
            return Err(error);
        }
        let answer = self.configd.configd_run(action)?;
        self.answers().insert(action.to_string(), answer.clone());
        Ok(answer)
    }

    /// The actions not answered yet, asked together when there are two or more.
    fn prefetch(&self, actions: &[&str]) {
        let wanted: Vec<&str> = {
            let (answers, failed) = (self.answers(), self.failed());
            let mut wanted: Vec<&str> = Vec::new();
            for action in actions {
                if !answers.contains_key(*action)
                    && !failed.contains_key(*action)
                    && !wanted.contains(action)
                {
                    wanted.push(action);
                }
            }
            wanted
        };
        if wanted.len() < 2 {
            return;
        }
        for (action, answer) in wanted.iter().zip(run_together(self.configd, &wanted)) {
            match answer {
                Ok(answer) => {
                    self.answers().insert((*action).to_string(), answer);
                }
                Err(error) => {
                    self.failed().insert((*action).to_string(), error);
                }
            }
        }
    }
}

#[cfg(test)]
mod stream_slots {
    use std::time::Duration;

    use super::{Configd, MAX_STREAMS};

    /// `configdStream()`'s slots: fifteen streams at once, the sixteenth refused.
    #[test]
    fn at_most_fifteen_streams_are_open_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("configd.socket");
        // configd taking each connection and saying nothing, so every stream stays open.
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for stream in listener.incoming().flatten() {
                held.push(stream);
            }
        });
        let configd = Configd::new(&socket);
        let open: Vec<_> = (0..MAX_STREAMS)
            .map(|_| configd.stream("slow event", Duration::from_secs(30), false))
            .collect();
        assert!(open.iter().all(Option::is_some));
        assert!(configd
            .stream("one too many", Duration::from_secs(30), false)
            .is_none());
    }
}
