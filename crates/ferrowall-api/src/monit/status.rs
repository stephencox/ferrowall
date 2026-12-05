//! `Monit/Api/StatusController.php`: Monit's own status page through configd's
//! `monit fetch` (scripts/monit/status.php: Monit's httpd over its unix socket with the
//! configured user), as XML (converted as PHP's SimpleXML converts it) or as the text page
//! (`html`: its tags stripped, its terminal colours as Bootstrap's classes, escaped by the
//! API's own output). Any other format is refused; a failed fetch, Monit's own error or an
//! HTTP code other than 200 answers `"result": "failed"` with why.

use hyper::StatusCode;
use serde_json::{json, Map, Value};

use super::param;
use crate::backend::configdp;
use crate::mvc::router::{Call, Endpoints, Reply};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("monit", "status", "get", |call| Box::pin(get(call)));
}

async fn get(call: Call) -> Reply {
    let format = param(&call, 0).unwrap_or_else(|| "xml".into());
    let format = if format == "html" {
        "text".to_string()
    } else {
        format
    };
    let mut result = Map::new();
    result.insert("result".into(), json!("failed"));
    if format != "xml" && format != "text" {
        result.insert(
            "status".into(),
            json!(call.catalog.gettext("Unsupported Monit status format.")),
        );
        return Reply::Json(StatusCode::OK, Value::Object(result));
    }
    let answer = call
        .state
        .configd
        .run_async(&configdp("monit fetch", &[&format]))
        .await
        .unwrap_or_default();
    let response: Option<Map<String, Value>> = match serde_json::from_str(&answer) {
        Ok(Value::Object(response)) => Some(response),
        // json_decode()'s array: a JSON list is one too.
        Ok(Value::Array(items)) => Some(
            items
                .into_iter()
                .enumerate()
                .map(|(at, item)| (at.to_string(), item))
                .collect(),
        ),
        _ => None,
    };
    let status = match response {
        None => json!(call.catalog.gettext("Failed to fetch Monit status.")),
        Some(response) if !crate::php::empty(response.get("error")) => response["error"].clone(),
        Some(response)
            if !crate::php::loose_eq(
                &crate::php::string(response.get("http_code").unwrap_or(&json!(0))),
                "200",
            ) =>
        {
            json!(format!(
                "Monit returns with code {}",
                crate::php::string(response.get("http_code").unwrap_or(&json!(0)))
            ))
        }
        Some(response) => {
            result.insert("result".into(), json!("ok"));
            let page = crate::php::string(response.get("response").unwrap_or(&Value::Null));
            if format == "xml" {
                crate::php::simplexml_json(&page)
            } else {
                json!(format!(
                    "<div class=\"alert\"><pre>{}</pre></div>",
                    bash_color_to_css(&strip_tags(&page))
                ))
            }
        }
    };
    result.insert("status".into(), status);
    Reply::Json(StatusCode::OK, Value::Object(result))
}

/// `strip_tags()`: everything from a `<` to its `>` taken out (Monit's text page has none
/// but what an output might hold).
fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = false;
    for c in text.chars() {
        match (depth, c) {
            (false, '<') => depth = true,
            (true, '>') => depth = false,
            (false, _) => out.push(c),
            (true, _) => {}
        }
    }
    out
}

/// `bashColorToCSS()`: each colour code's span (up to the next reset) as its element, in
/// PHP's order; `0;30` maps twice in PHP's array, the second (text-info) winning.
fn bash_color_to_css(text: &str) -> String {
    const COLORS: [(&str, &str, &str); 25] = [
        ("0;30", "span", " class=\"text-info\""),
        ("0;31", "span", " class=\"text-danger\""),
        ("0;32", "span", " class=\"text-success\""),
        ("0;33", "span", " class=\"text-warning\""),
        ("0;34", "span", " class=\"text-info\""),
        ("0;35", "span", " class=\"text-danger\""),
        ("0;36", "span", " class=\"text-primary\""),
        ("0;37", "span", " class=\"text-info\""),
        ("0;39", "span", ""),
        ("1;30", "strong", " class=\"text-info\""),
        ("1;31", "strong", " class=\"text-danger\""),
        ("1;32", "strong", " class=\"text-success\""),
        ("1;33", "strong", " class=\"text-warning\""),
        ("1;34", "strong", " class=\"text-info\""),
        ("1;35", "strong", " class=\"text-danger\""),
        ("1;36", "strong", " class=\"text-primary\""),
        ("1;37", "strong", " class=\"text-info\""),
        ("0;90", "span", " class=\"text-info\""),
        ("0;91", "span", " class=\"text-danger\""),
        ("0;92", "span", " class=\"text-success\""),
        ("0;93", "span", " class=\"text-warning\""),
        ("0;94", "span", " class=\"text-info\""),
        ("0;95", "span", " class=\"text-danger\""),
        ("0;96", "span", " class=\"text-primary\""),
        ("0;97", "span", " class=\"text-info\""),
    ];
    let mut text = text.to_string();
    for (code, tag, attributes) in COLORS {
        let open = format!("\x1b[{code}m");
        let mut out = String::with_capacity(text.len());
        let mut rest = text.as_str();
        // preg_replace('/\x1b\[<code>m(.*?)\x1b\[0m/s'): each opening to the nearest reset.
        while let Some(at) = rest.find(&open) {
            let after = &rest[at + open.len()..];
            let Some(end) = after.find("\x1b[0m") else {
                break;
            };
            out.push_str(&rest[..at]);
            out.push_str(&format!("<{tag}{attributes}>{}</{tag}>", &after[..end]));
            rest = &after[end + "\x1b[0m".len()..];
        }
        out.push_str(rest);
        text = out;
    }
    text
}
