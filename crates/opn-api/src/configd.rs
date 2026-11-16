//! configd's Unix socket, as `OPNsense\Core\Backend::configdRun` uses it.
//!
//! The event is written with no added newline. The reply is everything up to
//! `\0\0\0` or EOF, with NULs removed. A body that starts with `Execute error`
//! is a failure. A missing socket is a failure and does not invent a result.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

pub async fn run(socket: &Path, event: &str) -> Result<String, String> {
    let socket = socket.to_path_buf();
    let event = event.to_string();
    tokio::task::spawn_blocking(move || run_blocking(&socket, &event))
        .await
        .map_err(|err| err.to_string())?
}

fn run_blocking(socket: &Path, event: &str) -> Result<String, String> {
    let mut stream = std::os::unix::net::UnixStream::connect(socket).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            "configd socket is not present; config.xml is updated but crontab is not regenerated"
                .to_string()
        } else {
            format!("configd socket: {err}")
        }
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    stream
        .write_all(event.as_bytes())
        .map_err(|err| format!("configd write: {err}"))?;
    let mut body = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(size) => {
                body.extend_from_slice(&chunk[..size]);
                if body.windows(3).any(|window| window == b"\0\0\0") {
                    break;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err)
                if err.kind() == std::io::ErrorKind::TimedOut
                    || err.kind() == std::io::ErrorKind::WouldBlock =>
            {
                return Err("configd timed out".into());
            }
            Err(err) => return Err(format!("configd read: {err}")),
        }
    }
    let text = String::from_utf8_lossy(&body).replace('\0', "");
    let trimmed = text.trim();
    if trimmed.starts_with("Execute error") || trimmed.starts_with("Action not allowed or missing") {
        Err(text)
    } else {
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn execute_error_is_a_failure_and_nulls_are_stripped() {
        let path = std::env::temp_dir().join(format!(
            "opn-configd-err-{}.sock",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.write_all(b"Execute error: no\0\0\0").unwrap();
        });
        let err = run_blocking(&path, "cron restart").unwrap_err();
        assert!(err.starts_with("Execute error"));
        assert!(!err.contains('\0'));
        server.join().unwrap();
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn action_not_allowed_is_a_failure() {
        let path = std::env::temp_dir().join(format!(
            "opn-configd-miss-{}.sock",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .write_all(b"Action not allowed or missing\n\0\0\0")
                .unwrap();
        });
        let err = run_blocking(&path, "plugins configure dns").unwrap_err();
        assert!(err.contains("Action not allowed or missing"), "{err}");
        server.join().unwrap();
        let _ = std::fs::remove_file(&path);
    }
}
