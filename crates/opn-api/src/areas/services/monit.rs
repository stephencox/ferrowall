//! `OPNsense\Monit\Api`: SettingsController, StatusController (Monit's
//! `_status` page over its unix socket), and ServiceController (`check`,
//! `reconfigure`).

use std::io::{Read, Write};

use serde_json::{json, Value};

use super::ctl::{self, GridDef};
use super::mvc::{Ctx, Session};
use super::service::{self, run};
use super::service_action;
use crate::areas::Request;
use crate::App;

pub const MODEL: &str = "OPNsense/Monit/Monit.xml";
const SOCKET: &str = "/var/run/monit.sock";

const GRIDS: &[GridDef] = &[
    GridDef { noun: "alert", key: "alert", path: "alert", fields: Some(&["enabled", "recipient", "noton", "events", "description"]), sort: Some("description") },
    GridDef { noun: "service", key: "service", path: "service", fields: Some(&["enabled", "name", "type", "description"]), sort: Some("name") },
    GridDef { noun: "test", key: "test", path: "test", fields: Some(&["name", "condition", "action"]), sort: Some("name") },
];

pub async fn answer(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    match request.controller {
        "settings" => match action {
            "get_general" => Some(get_general(app).await),
            // SettingsController has no toggleTest action.
            "toggle_test" => None,
            _ => ctl::standard(app, request, action, MODEL, Some("monit"), GRIDS).await,
        },
        "status" if action == "get" => Some(status(app, request.arg(0).unwrap_or("xml"))),
        "service" => match action {
            "check" => Some(check(app, request).await),
            "reconfigure" => Some(reconfigure(app, request).await),
            _ => service_action(app, request, action).await,
        },
        _ => None,
    }
}

async fn get_general(app: &App) -> Value {
    let Ok(session) = Session::open(app, MODEL) else { return json!({"result": "failed"}) };
    let mut ctx = Ctx::new(&session.doc);
    ctx.prefetch(app, &session.mvc).await;
    json!({"monit": session.nodes_at(&ctx, "general"), "result": "ok"})
}

async fn check(app: &App, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!({"status": "failed"});
    }
    let template = run(app, "template reload OPNsense/Monit").await.trim().to_string();
    if template != "OK" {
        return json!({"status": "ok", "function": "check", "template": template, "result": format!("Template error: {template}")});
    }
    let result = run(app, "monit check").await.trim().to_string();
    json!({"status": "ok", "function": "check", "template": template, "result": result})
}

async fn reconfigure(app: &App, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!({"status": "failed"});
    }
    let Some(monit) = service::service("monit") else { return json!({"status": "failed"}) };
    let status = monit.status(app).await;
    let mut result = check(app, request).await;
    let running = status["status"] == "running";
    if monit.enabled(app) {
        let syntax_ok = result["result"].as_str().is_some_and(|text| text == "Control file syntax OK");
        if result["template"] == "OK" && syntax_ok {
            let verb = if running { "monit reload" } else { "monit start" };
            result["status"] = json!(run(app, verb).await.trim());
        } else {
            return result;
        }
    } else if running {
        result["status"] = json!(run(app, "monit stop").await.trim());
    }
    result
}

/// `StatusController::getAction($format)`.
fn status(app: &App, format: &str) -> Value {
    let format = if format == "html" { "text" } else { format };
    let meta = std::fs::metadata(SOCKET);
    let is_socket = meta.as_ref().is_ok_and(|meta| {
        use std::os::unix::fs::FileTypeExt;
        meta.file_type().is_socket()
    });
    if !is_socket {
        let msg = format!("\nEither the file {SOCKET} does not exists or it is not a unix socket.\nPlease check if the Monit service is running.\n\nIf you have started Monit recently, wait for StartDelay seconds and refresh this page.");
        let status = if format == "text" { format!("<div class=\"alert\"><pre>{msg}</pre></div>") } else { msg };
        return json!({"result": "failed", "status": status});
    }
    let (user, pass) = Session::open(app, MODEL)
        .map(|session| (session.value("general.httpdUsername"), session.value("general.httpdPassword")))
        .unwrap_or_default();
    let mut request = format!("GET /_status?format={format} HTTP/1.0\r\nHost: 127.0.0.1\r\n");
    if !user.trim().is_empty() && !pass.trim().is_empty() {
        request.push_str(&format!("Authorization: Basic {}\r\n", base64(&format!("{user}:{pass}"))));
    }
    request.push_str("\r\n");
    let response = (|| -> std::io::Result<Vec<u8>> {
        let mut stream = std::os::unix::net::UnixStream::connect(SOCKET)?;
        stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
        stream.write_all(request.as_bytes())?;
        let mut body = Vec::new();
        stream.read_to_end(&mut body)?;
        Ok(body)
    })();
    let raw = match response {
        Ok(raw) => String::from_utf8_lossy(&raw).into_owned(),
        Err(err) => return json!({"result": "failed", "status": err.to_string()}),
    };
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let code = head.split_whitespace().nth(1).unwrap_or("0");
    if code != "200" {
        return json!({"result": "failed", "status": format!("Monit returns with code {code}")});
    }
    if format == "text" {
        return json!({"result": "ok", "status": format!("<div class=\"alert\"><pre>{}</pre></div>", color_to_css(&strip_tags(body)))});
    }
    json!({"result": "ok", "status": body})
}

fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for ch in text.chars() {
        match ch {
            '<' => inside = true,
            '>' if inside => inside = false,
            ch if !inside => out.push(ch),
            _ => {}
        }
    }
    out
}

/// `bashColorToCSS()`.
fn color_to_css(text: &str) -> String {
    let class = |code: &str| match code {
        "31" | "35" | "91" | "95" => "text-danger",
        "32" | "92" => "text-success",
        "33" | "93" => "text-warning",
        "36" | "96" => "text-primary",
        _ => "text-info",
    };
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("\x1b[") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 2..];
        let Some(m) = tail.find('m') else {
            rest = tail;
            continue;
        };
        let code = &tail[..m];
        let after = &tail[m + 1..];
        let Some(end) = after.find("\x1b[0m") else {
            rest = after;
            continue;
        };
        let inner = &after[..end];
        let (weight, color) = code.split_once(';').unwrap_or(("0", code));
        let tag = if weight == "1" { "strong" } else { "span" };
        if color == "39" {
            out.push_str(&format!("<span>{inner}</span>"));
        } else {
            out.push_str(&format!("<{tag} class=\"{}\">{inner}</{tag}>", class(color)));
        }
        rest = &after[end + 4..];
    }
    out.push_str(rest);
    out
}

fn base64(text: &str) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = text.as_bytes();
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(TABLE[((n >> (18 - 6 * index)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monit_text_helpers_match_php() {
        assert_eq!(base64("ada:pw"), "YWRhOnB3");
        assert_eq!(strip_tags("a<b>c</b>"), "ac");
        assert_eq!(color_to_css("x\x1b[0;32mOK\x1b[0m y"), "x<span class=\"text-success\">OK</span> y");
        assert_eq!(color_to_css("\x1b[1;31mbad\x1b[0m"), "<strong class=\"text-danger\">bad</strong>");
    }
}
