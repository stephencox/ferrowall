//! Log lines in the form FreeBSD's `syslog(3)` sends them for PHP's `openlog()` and
//! `syslog()`: an RFC 5424 datagram on `/var/run/log`. configd's syshooks and the audit log
//! read these lines, so they must be filed exactly as PHP's are.

use std::cell::RefCell;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};

const SOCKET: &str = "/var/run/log";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facility {
    /// The legacy pages' own messages (`openlog("opnsense", ..., LOG_USER)`).
    User = 1,
    Auth = 4,
    /// configd and the config model's validation errors (`LOG_LOCAL2`).
    Local2 = 18,
    /// The API's own messages (`LOG_LOCAL4`).
    Local4 = 20,
    Local5 = 21,
}

#[derive(Debug, Clone, Copy)]
pub enum Severity {
    Error = 3,
    Warning = 4,
    Notice = 5,
    Info = 6,
    Debug = 7,
}

thread_local! {
    /// Where this thread's lines go instead of `/var/run/log`, for a test reading them.
    static REDIRECT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Sends this thread's lines to `socket` instead of `/var/run/log` (`None` to stop), so a
/// test can read what a call logs.
pub fn send_this_thread_to(socket: Option<PathBuf>) {
    REDIRECT.with(|redirect| *redirect.borrow_mut() = socket);
}

/// Sends one line. Like PHP's `syslog()`, a missing or full log socket is not an error.
pub fn log(facility: Facility, severity: Severity, ident: &str, message: &str) {
    match REDIRECT.with(|redirect| redirect.borrow().clone()) {
        Some(socket) => log_to(&socket, facility, severity, ident, message),
        None => log_to(Path::new(SOCKET), facility, severity, ident, message),
    }
}

/// `log()` to another socket than `/var/run/log`, for tests that read what was sent.
pub fn log_to(socket: &Path, facility: Facility, severity: Severity, ident: &str, message: &str) {
    let Ok(sender) = UnixDatagram::unbound() else {
        return;
    };
    let line = datagram(facility, severity, ident, message);
    let _ = sender.send_to(line.as_bytes(), socket);
}

/// `<PRI>1 TIMESTAMP HOSTNAME APP-NAME PROCID - - MSG`, with the local time and offset that
/// libc writes.
fn datagram(facility: Facility, severity: Severity, ident: &str, message: &str) -> String {
    let priority = (facility as u8) * 8 + severity as u8;
    let timestamp = jiff::Zoned::now().strftime("%Y-%m-%dT%H:%M:%S%.6f%:z");
    let uname = rustix::system::uname();
    let host = uname.nodename().to_string_lossy();
    let pid = std::process::id();
    format!("<{priority}>1 {timestamp} {host} {ident} {pid} - - {message}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_have_the_form_freebsd_libc_sends() {
        let line = datagram(
            Facility::Local5,
            Severity::Info,
            "config",
            "config-event: x",
        );
        let (head, message) = line.split_once(" - - ").unwrap();
        assert_eq!(message, "config-event: x");
        let fields: Vec<&str> = head.split(' ').collect();
        assert_eq!(fields[0], "<174>1");
        assert_eq!(fields.len(), 5, "{line}");
        assert_eq!(fields[3], "config");
        assert_eq!(fields[4], std::process::id().to_string());
        // 2026-11-16T20:30:30.860449+00:00
        assert_eq!(fields[1].len(), 32, "{line}");
    }

    #[test]
    fn configd_errors_are_local2_error() {
        let line = datagram(Facility::Local2, Severity::Error, "configd.py", "x");
        assert!(line.starts_with("<147>1 "), "{line}");
    }

    #[test]
    fn audit_lines_are_auth_notice() {
        let line = datagram(Facility::Auth, Severity::Notice, "audit", "user x");
        assert!(line.starts_with("<37>1 "), "{line}");
    }

    #[test]
    fn lines_reach_the_socket() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log");
        let receiver = UnixDatagram::bind(&path).unwrap();
        log_to(&path, Facility::Auth, Severity::Notice, "audit", "user x");
        let mut buffer = [0u8; 512];
        let length = receiver.recv(&mut buffer).unwrap();
        let line = std::str::from_utf8(&buffer[..length]).unwrap();
        assert!(line.starts_with("<37>1 "), "{line}");
        assert!(line.ends_with(" - - user x"), "{line}");
    }
}
