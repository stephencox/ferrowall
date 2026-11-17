//! The placeholders the recorders put in for values that differ on every run (generated
//! uuids, `uniqid()` values and save times), and PHP's XML put in our format to compare.

use std::sync::LazyLock;

use ferrowall_model::Document;
use regex::Regex;
use serde_json::Value;

static UUID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}").unwrap()
});
static UNIQID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9a-f]{14}\.[0-9]{8}").unwrap());

static PERSISTED_AT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"persisted_at="[0-9.]+""#).unwrap());

/// Generated uuids, `uniqid()` values and save times, as the recorders mask them.
pub fn mask(text: &str) -> String {
    let text = UUID.replace_all(text, "<uuid>");
    let text = UNIQID.replace_all(&text, "<uniqid>");
    PERSISTED_AT
        .replace_all(&text, r#"persisted_at="<now>""#)
        .into_owned()
}

pub fn masked(value: &Value) -> Value {
    serde_json::from_str(&mask(&value.to_string())).unwrap()
}

/// XML that PHP wrote with `asXML()`, formatted by our writer so the two compare. The
/// recorders put their placeholders in before the XML was read, where `<uuid>` would be a
/// tag, so they are swapped for plain tokens while it is formatted.
pub fn canonical(xml: &str) -> String {
    let tokens = xml
        .replace("<uuid>", "__uuid__")
        .replace("<uniqid>", "__uniqid__")
        .replace("\"<now>\"", "\"__now__\"");
    Document::parse(&tokens)
        .unwrap()
        .to_xml()
        .replace("__uuid__", "<uuid>")
        .replace("__uniqid__", "<uniqid>")
        .replace("\"__now__\"", "\"<now>\"")
}
