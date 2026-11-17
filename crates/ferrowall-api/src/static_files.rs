//! The UI's own files, served from `--ui`. A path is resolved segment by segment, each one
//! URL-decoded; a segment that is `.`, `..` or holds a separator ends the lookup, and the
//! result must still lie inside the UI directory once links are followed.

use std::path::{Path, PathBuf};

use bytes::Bytes;
use http_body_util::Full;
use hyper::{Response, StatusCode};

use crate::mvc::response::{response, HTML};

/// The file for a request path, when there is one inside `ui_dir`.
pub(crate) fn file(ui_dir: &Path, request_path: &str) -> Option<Response<Full<Bytes>>> {
    let mut path = PathBuf::from(ui_dir);
    for segment in request_path
        .split('/')
        .filter(|segment| !segment.is_empty())
    {
        let segment = percent_decode(segment)?;
        if segment == "." || segment == ".." || segment.contains(['/', '\\', '\0']) {
            return None;
        }
        path.push(segment);
    }
    let path = path.canonicalize().ok()?;
    if !path.starts_with(ui_dir.canonicalize().ok()?) || !path.is_file() {
        return None;
    }
    let body = std::fs::read(&path).ok()?;
    Some(response(StatusCode::OK, content_type(&path), body))
}

/// The UI's `index.html`, which every UI page loads.
pub(crate) fn index(ui_dir: &Path) -> Option<Response<Full<Bytes>>> {
    let body = std::fs::read(ui_dir.join("index.html")).ok()?;
    Some(response(StatusCode::OK, HTML, body))
}

/// The page for a UI route that doesn't exist, as `IndexController` answers it: 404.
pub(crate) fn not_found() -> Response<Full<Bytes>> {
    response(
        StatusCode::NOT_FOUND,
        HTML,
        "<!doctype html>\n<title>Page not found</title>\n<p>Page not found</p>\n",
    )
}

fn percent_decode(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = segment.get(at + 1..at + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => HTML,
        Some("js" | "mjs") => "text/javascript",
        Some("css") => "text/css",
        Some("json" | "map") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("txt") => "text/plain; charset=UTF-8",
        _ => "application/octet-stream",
    }
}
