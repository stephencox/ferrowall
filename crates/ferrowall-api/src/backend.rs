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

use ferrowall_model::syslog::{self, Facility, Severity};
use ferrowall_model::{Backend, Error};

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
}

impl Configd {
    pub fn new(socket: impl AsRef<Path>) -> Configd {
        Configd {
            socket: socket.as_ref().to_path_buf(),
            connect_timeout: Duration::from_secs(10),
            poll_timeout: Duration::from_secs(2),
            timeout: Duration::from_secs(120),
            log: PathBuf::from(LOG_SOCKET),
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

/// A backend that asks configd at most once per action within one request; the model's list
/// fields may ask the same action for every item.
pub struct PerRequest<'a> {
    configd: &'a dyn Backend,
    answers: Mutex<HashMap<String, String>>,
}

impl<'a> PerRequest<'a> {
    pub fn new(configd: &'a dyn Backend) -> PerRequest<'a> {
        PerRequest {
            configd,
            answers: Mutex::new(HashMap::new()),
        }
    }
}

impl std::fmt::Debug for PerRequest<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PerRequest").finish_non_exhaustive()
    }
}

impl Backend for PerRequest<'_> {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        let answers = || {
            self.answers
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        if let Some(answer) = answers().get(action) {
            return Ok(answer.clone());
        }
        let answer = self.configd.configd_run(action)?;
        answers().insert(action.to_string(), answer.clone());
        Ok(answer)
    }
}
