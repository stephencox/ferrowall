//! What the golden tests share: the test data, configd's recorded answers, the lab config
//! and the placeholders for values that differ on every run.

use std::path::PathBuf;
use std::sync::LazyLock;

use ferrowall_model::{Backend, Document, Element, Error, Node};
use regex::Regex;
use serde_json::Value;

static UUID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}").unwrap()
});
static UNIQID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9a-f]{14}\.[0-9]{8}").unwrap());

pub fn testdata(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

pub fn golden(name: &str) -> Value {
    let path = testdata("goldens").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// configd's answers as the throwaway VM gave them (`record.sh configd`); any other action
/// fails, as configd would for an unknown one.
#[derive(Debug)]
pub struct RecordedConfigd;

impl Backend for RecordedConfigd {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        let file = testdata("configd").join(format!("{}.json", action.replace(' ', "_")));
        std::fs::read_to_string(&file)
            .map_err(|_| Error::Model(format!("configd: unknown action {action}")))
    }
}

/// The lab config with the case's root sections swapped in, as `install_document()` does.
pub fn lab_with(sections: Option<&Value>) -> Document {
    let mut lab =
        Document::parse(&std::fs::read_to_string(testdata("xml/lab.in.xml")).unwrap()).unwrap();
    let sections: Vec<Element> = sections
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|xml| Document::parse(xml.as_str().unwrap()).unwrap().root)
                .collect()
        })
        .unwrap_or_default();
    lab.root.children.retain(
        |node| !matches!(node, Node::Element(e) if sections.iter().any(|s| s.name == e.name)),
    );
    lab.root
        .children
        .extend(sections.into_iter().map(Node::Element));
    lab
}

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
