//! Owned XML tree. Whitespace-only text between elements is dropped so
//! pretty-printing a document does not invent field values.

use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};

use crate::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub root: Element,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Element(Element),
    Text(String),
    Comment(String),
}

impl Document {
    pub fn parse(xml: &str) -> Result<Self, Error> {
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(false);
        let mut stack: Vec<Element> = vec![Element::new("")];

        loop {
            match reader.read_event() {
                Ok(Event::Start(event)) => stack.push(element_from_start(&event)?),
                Ok(Event::Empty(event)) => {
                    let element = element_from_start(&event)?;
                    stack
                        .last_mut()
                        .expect("xml stack")
                        .children
                        .push(Node::Element(element));
                }
                Ok(Event::End(_)) => {
                    let finished = stack
                        .pop()
                        .ok_or_else(|| Error::Xml("unbalanced end tag".into()))?;
                    if stack.is_empty() {
                        return Err(Error::Xml("unbalanced end tag".into()));
                    }
                    stack
                        .last_mut()
                        .expect("xml stack")
                        .children
                        .push(Node::Element(finished));
                }
                Ok(Event::Text(text)) => {
                    let value = text
                        .unescape()
                        .map_err(|err| Error::Xml(err.to_string()))?
                        .into_owned();
                    if !value.trim().is_empty() {
                        stack
                            .last_mut()
                            .expect("xml stack")
                            .children
                            .push(Node::Text(value));
                    }
                }
                Ok(Event::CData(text)) => {
                    let value = String::from_utf8_lossy(&text).into_owned();
                    stack
                        .last_mut()
                        .expect("xml stack")
                        .children
                        .push(Node::Text(value));
                }
                Ok(Event::Comment(comment)) => {
                    let value = String::from_utf8_lossy(&comment).into_owned();
                    stack
                        .last_mut()
                        .expect("xml stack")
                        .children
                        .push(Node::Comment(value));
                }
                Ok(Event::Eof) => break,
                Ok(_) => {}
                Err(err) => return Err(Error::Xml(err.to_string())),
            }
        }

        if stack.len() != 1 {
            return Err(Error::Xml("unclosed element".into()));
        }
        let wrapper = stack.pop().expect("wrapper");
        let root = wrapper
            .children
            .into_iter()
            .find_map(|node| match node {
                Node::Element(element) => Some(element),
                _ => None,
            })
            .ok_or_else(|| Error::Xml("document has no root element".into()))?;
        Ok(Document { root })
    }

    pub fn to_xml(&self) -> Result<String, Error> {
        let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
        writer
            .write_event(Event::Decl(BytesDecl::new("1.0", None, None)))
            .map_err(|err| Error::Xml(err.to_string()))?;
        write_element(&mut writer, &self.root)?;
        let bytes = writer.into_inner();
        let mut text = String::from_utf8(bytes).map_err(|err| Error::Xml(err.to_string()))?;
        if !text.ends_with('\n') {
            text.push('\n');
        }
        Ok(text)
    }
}

impl Element {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    pub fn set_attr(&mut self, key: &str, value: impl Into<String>) {
        if let Some(existing) = self.attrs.iter_mut().find(|(name, _)| name == key) {
            existing.1 = value.into();
        } else {
            self.attrs.push((key.to_string(), value.into()));
        }
    }

    pub fn set_text(&mut self, value: &str) {
        self.children.retain(|node| !matches!(node, Node::Text(_)));
        self.children.push(Node::Text(value.to_string()));
    }

    pub fn child_where_mut<F>(&mut self, name: &str, mut pred: F) -> Option<&mut Element>
    where
        F: FnMut(&Element) -> bool,
    {
        let index = self
            .children
            .iter()
            .position(|node| matches!(node, Node::Element(element) if element.name == name && pred(element)))?;
        match &mut self.children[index] {
            Node::Element(element) => Some(element),
            _ => None,
        }
    }

    /// The text content as PHP's `(string)$node` gives it: not trimmed.
    pub fn raw_text(&self) -> String {
        self.children
            .iter()
            .filter_map(|node| match node {
                Node::Text(value) => Some(value.as_str()),
                _ => None,
            })
            .collect()
    }

    pub fn text(&self) -> String {
        self.children
            .iter()
            .filter_map(|node| match node {
                Node::Text(value) => Some(value.as_str()),
                _ => None,
            })
            .collect::<String>()
            .trim()
            .to_string()
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find_map(|node| match node {
            Node::Element(element) if element.name == name => Some(element),
            _ => None,
        })
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter_map(move |node| match node {
            Node::Element(element) if element.name == name => Some(element),
            _ => None,
        })
    }

    pub fn has_element_child(&self) -> bool {
        self.children
            .iter()
            .any(|node| matches!(node, Node::Element(_)))
    }

    pub fn child_count(&self) -> usize {
        self.children.len()
    }

    /// Keep element children for which `pred` is true. Text and comments stay.
    pub fn retain_elements<F>(&mut self, mut pred: F)
    where
        F: FnMut(&Element) -> bool,
    {
        self.children.retain(|node| match node {
            Node::Element(element) => pred(element),
            _ => true,
        });
    }

    /// Append a new element and return it.
    pub fn append_element(&mut self, name: &str) -> &mut Element {
        self.children.push(Node::Element(Element::new(name)));
        match self.children.last_mut() {
            Some(Node::Element(element)) => element,
            _ => unreachable!("just pushed an element"),
        }
    }

    /// Direct child, created when it is missing.
    pub fn child_mut(&mut self, name: &str) -> &mut Element {
        if let Some(index) = self.child_index(name) {
            return match &mut self.children[index] {
                Node::Element(element) => element,
                _ => unreachable!("child index points at an element"),
            };
        }
        self.children.push(Node::Element(Element::new(name)));
        match self.children.last_mut() {
            Some(Node::Element(element)) => element,
            _ => unreachable!("just pushed an element"),
        }
    }

    fn child_index(&self, name: &str) -> Option<usize> {
        self.children.iter().position(|node| match node {
            Node::Element(element) => element.name == name,
            _ => false,
        })
    }
}

/// `//OPNsense/cron` is a descendant search for the first segment, then a chain of direct children.
pub fn ensure_mount<'a>(root: &'a mut Element, mount: &str) -> &'a mut Element {
    let segments = mount_segments(mount);
    if segments.is_empty() {
        return root;
    }
    let first = &segments[0];
    if deep_child_index(root, first).is_none() {
        let mut cursor = root;
        for segment in &segments {
            cursor = cursor.child_mut(segment);
        }
        return cursor;
    }
    let mut cursor = root;
    if let Some(path) = deep_child_path(cursor, first) {
        for index in path {
            cursor = match &mut cursor.children[index] {
                Node::Element(element) => element,
                _ => unreachable!("path points at an element"),
            };
        }
    }
    for segment in segments.iter().skip(1) {
        cursor = cursor.child_mut(segment);
    }
    cursor
}

pub fn mount_segments(mount: &str) -> Vec<String> {
    let trimmed = mount.trim().trim_end_matches('+');
    if trimmed == ":memory:" {
        return Vec::new();
    }
    trimmed
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(str::to_string)
        .collect()
}

fn deep_child_path(element: &Element, name: &str) -> Option<Vec<usize>> {
    for (index, node) in element.children.iter().enumerate() {
        let Node::Element(child) = node else {
            continue;
        };
        if child.name == name {
            return Some(vec![index]);
        }
        if let Some(mut rest) = deep_child_path(child, name) {
            rest.insert(0, index);
            return Some(rest);
        }
    }
    None
}

fn deep_child_index(element: &Element, name: &str) -> Option<Vec<usize>> {
    deep_child_path(element, name)
}

fn element_from_start(event: &BytesStart<'_>) -> Result<Element, Error> {
    let name = String::from_utf8(event.name().as_ref().to_vec())
        .map_err(|err| Error::Xml(err.to_string()))?;
    let mut attrs = Vec::new();
    for attr in event.attributes() {
        let attr = attr.map_err(|err| Error::Xml(err.to_string()))?;
        let key = String::from_utf8(attr.key.as_ref().to_vec())
            .map_err(|err| Error::Xml(err.to_string()))?;
        let value = attr
            .unescape_value()
            .map_err(|err| Error::Xml(err.to_string()))?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(Element {
        name,
        attrs,
        children: Vec::new(),
    })
}

fn write_element(writer: &mut Writer<Vec<u8>>, element: &Element) -> Result<(), Error> {
    let mut start = BytesStart::new(&element.name);
    for (key, value) in &element.attrs {
        start.push_attribute((key.as_str(), value.as_str()));
    }
    if element.children.is_empty() {
        writer
            .write_event(Event::Empty(start))
            .map_err(|err| Error::Xml(err.to_string()))?;
        return Ok(());
    }
    writer
        .write_event(Event::Start(start))
        .map_err(|err| Error::Xml(err.to_string()))?;
    for child in &element.children {
        match child {
            Node::Element(child) => write_element(writer, child)?,
            Node::Text(value) => {
                writer
                    .write_event(Event::Text(BytesText::new(value)))
                    .map_err(|err| Error::Xml(err.to_string()))?;
            }
            Node::Comment(value) => {
                writer
                    .write_event(Event::Comment(BytesText::new(value)))
                    .map_err(|err| Error::Xml(err.to_string()))?;
            }
        }
    }
    writer
        .write_event(Event::End(BytesEnd::new(&element.name)))
        .map_err(|err| Error::Xml(err.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_siblings_and_repeated_tags() {
        let xml = r#"<?xml version="1.0"?>
<opnsense>
  <system><hostname>OPNsense</hostname></system>
  <OPNsense>
    <cron version="1.0.4">
      <jobs>
        <job uuid="abc"><description>one</description></job>
        <job uuid="def"><description>two</description></job>
      </jobs>
    </cron>
  </OPNsense>
</opnsense>
"#;
        let document = Document::parse(xml).unwrap();
        let again = Document::parse(&document.to_xml().unwrap()).unwrap();
        assert_eq!(
            again
                .root
                .child("system")
                .unwrap()
                .child("hostname")
                .unwrap()
                .text(),
            "OPNsense"
        );
        let jobs = again
            .root
            .child("OPNsense")
            .unwrap()
            .child("cron")
            .unwrap()
            .child("jobs")
            .unwrap();
        let descriptions: Vec<_> = jobs
            .children_named("job")
            .map(|job| job.child("description").unwrap().text())
            .collect();
        assert_eq!(descriptions, ["one", "two"]);
    }
}
