//! What the golden tests share: the test data, configd's recorded answers and the lab config.

use std::path::PathBuf;

use ferrowall_model::{Backend, Document, Element, Error, Node};
use serde_json::Value;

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
        // The Trust helper's input path differs on every call: its step names the recording.
        let action = match action.strip_prefix("ferrowall trust '") {
            Some(rest) => format!(
                "ferrowall trust {}",
                rest.split('\'').next().unwrap_or_default()
            ),
            None => action.to_string(),
        };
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
