//! The `config.xml` document. It is read the way `Config::loadFromStream()` reads it
//! (`simplexml_load_string()` with `LIBXML_NOBLANKS`) and written the way
//! `Config::__toString()` writes it (a DOMDocument with `formatOutput`), so a save that
//! changes nothing leaves the file byte for byte as PHP left it.

use std::fmt::Write as _;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub root: Element,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Element(Element),
    Text(String),
    CData(String),
    Comment(String),
}

impl Document {
    pub fn parse(xml: &str) -> Result<Document, Error> {
        // XML end-of-line handling happens before parsing, so `&#13;` is the only way a
        // carriage return survives.
        let xml = xml.replace("\r\n", "\n").replace('\r', "\n");
        Parser::default().run(&xml)
    }

    /// A file as `simplexml_load_file()` reads it without `LIBXML_NOBLANKS`, as OPNsense
    /// reads form, menu and ACL XML: blank text is kept wherever it is.
    pub fn parse_keeping_blanks(xml: &str) -> Result<Document, Error> {
        let xml = xml.replace("\r\n", "\n").replace('\r', "\n");
        Parser {
            keep_blanks: true,
            ..Parser::default()
        }
        .run(&xml)
    }

    /// The file as `Config::__toString()` writes it: only the root's element children are
    /// copied, under a root named `opnsense`.
    pub fn to_xml(&self) -> String {
        let mut out = String::from("<?xml version=\"1.0\"?>\n<opnsense");
        let elements: Vec<&Element> = self.root.elements().collect();
        if elements.is_empty() {
            out.push_str("/>\n");
            return out;
        }
        out.push('>');
        for element in elements {
            out.push_str("\n  ");
            write_element(&mut out, element, 1, true);
        }
        out.push_str("\n</opnsense>\n");
        out
    }

    /// The elements a model mount selects: `/a/b` from the root, `//a/b` anywhere in the
    /// document, as `BaseModel` queries them with xpath.
    pub fn find(&self, mount: &str) -> Vec<&Element> {
        let descendant = mount.starts_with("//");
        let mut segments = mount.split('/').filter(|segment| !segment.is_empty());
        let Some(first) = segments.next() else {
            return Vec::new();
        };
        let mut found: Vec<&Element> = if descendant {
            let mut all = Vec::new();
            self.root.collect_named(first, &mut all);
            all
        } else {
            self.root.elements().filter(|e| e.name == first).collect()
        };
        for segment in segments {
            found = found
                .into_iter()
                .flat_map(|element| element.elements().filter(|e| e.name == segment))
                .collect();
        }
        found
    }

    /// The mount's element, creating each missing level under the root, the way
    /// `BaseModel::internalSerializeToConfig()` walks the mount with `addChild()`.
    pub fn find_or_create(&mut self, mount: &str) -> &mut Element {
        let mut element = &mut self.root;
        for segment in mount.split('/').filter(|segment| !segment.is_empty()) {
            element = element.child_or_append(segment);
        }
        element
    }
}

impl Element {
    pub fn new(name: impl Into<String>) -> Element {
        Element {
            name: name.into(),
            attributes: Vec::new(),
            children: Vec::new(),
        }
    }

    /// `SimpleXMLElement::asXML()` of this element: unformatted.
    pub fn as_xml(&self) -> String {
        let mut out = String::new();
        write_element(&mut out, self, 0, false);
        out
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    pub fn set_attr(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        match self.attributes.iter_mut().find(|(name, _)| name == key) {
            Some(entry) => entry.1 = value,
            None => self.attributes.push((key.to_string(), value)),
        }
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            _ => None,
        })
    }

    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.children.iter_mut().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            _ => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|element| element.name == name)
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut Element> {
        self.elements_mut().find(|element| element.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> {
        self.elements().filter(move |element| element.name == name)
    }

    /// The text content as SimpleXML's `(string)` cast gives it: the element's own text
    /// and CDATA, not its descendants'.
    pub fn text(&self) -> String {
        self.children
            .iter()
            .filter_map(|node| match node {
                Node::Text(text) | Node::CData(text) => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    /// Replaces the content with `value`, as assigning to a SimpleXML node does.
    pub fn set_text(&mut self, value: &str) {
        self.children.clear();
        if !value.is_empty() {
            self.children.push(Node::Text(value.to_string()));
        }
    }

    pub fn append_element(&mut self, name: &str) -> &mut Element {
        self.children.push(Node::Element(Element::new(name)));
        match self.children.last_mut() {
            Some(Node::Element(element)) => element,
            _ => unreachable!("an element was just pushed"),
        }
    }

    fn child_or_append(&mut self, name: &str) -> &mut Element {
        let index = self
            .children
            .iter()
            .position(|node| matches!(node, Node::Element(element) if element.name == name));
        match index {
            Some(index) => match &mut self.children[index] {
                Node::Element(element) => element,
                _ => unreachable!("position() matched an element"),
            },
            None => self.append_element(name),
        }
    }

    fn collect_named<'a>(&'a self, name: &str, out: &mut Vec<&'a Element>) {
        if self.name == name {
            out.push(self);
        }
        for element in self.elements() {
            element.collect_named(name, out);
        }
    }
}

/// libxml2's output with `formatOutput`: children go on their own indented lines unless the
/// element holds text, and then nothing below it is indented.
fn write_element(out: &mut String, element: &Element, depth: usize, format: bool) {
    out.push('<');
    out.push_str(&element.name);
    for (key, value) in &element.attributes {
        let _ = write!(out, " {key}=\"{}\"", escape(value, true));
    }
    if element.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    let format = format
        && !element
            .children
            .iter()
            .any(|node| matches!(node, Node::Text(_) | Node::CData(_)));
    for node in &element.children {
        if format {
            out.push('\n');
            out.push_str(&"  ".repeat(depth + 1));
        }
        match node {
            Node::Element(child) => write_element(out, child, depth + 1, format),
            Node::Text(text) => out.push_str(&escape(text, false)),
            Node::CData(text) => {
                let _ = write!(out, "<![CDATA[{text}]]>");
            }
            Node::Comment(text) => {
                let _ = write!(out, "<!--{text}-->");
            }
        }
    }
    if format {
        out.push('\n');
        out.push_str(&"  ".repeat(depth));
    }
    let _ = write!(out, "</{}>", element.name);
}

/// The document has no encoding, so libxml2 writes every non-ASCII character as a
/// character reference.
fn escape(value: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            '"' if attribute => out.push_str("&quot;"),
            '\n' if attribute => out.push_str("&#10;"),
            '\t' if attribute => out.push_str("&#9;"),
            // Characters XML 1.0 forbids (the C0 controls and U+FFFE, U+FFFF); libxml2 writes
            // the replacement character.
            '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {
                out.push_str("&#xFFFD;");
            }
            c if c.is_ascii() => out.push(c),
            c => {
                let _ = write!(out, "&#x{:X};", u32::from(c));
            }
        }
    }
    out
}

#[derive(Default)]
struct Parser {
    open: Vec<Element>,
    root: Option<Element>,
    /// Blank text that is kept only if the element closes straight after it.
    pending_blank: Option<String>,
    /// Keep all blank text, as libxml2 does without `XML_PARSE_NOBLANKS`.
    keep_blanks: bool,
}

impl Parser {
    fn run(mut self, xml: &str) -> Result<Document, Error> {
        let mut reader = Reader::from_str(xml);
        reader.config_mut().check_end_names = true;
        // libxml2: the declaration only at the very start, and no text outside the root.
        let declared_first = xml.trim_start_matches('\u{feff}').starts_with("<?xml");
        let mut first = true;
        // The reader splits text at each reference (`&amp;`, `&#10;`): a text run is gathered
        // raw, then read as one text node when anything else follows.
        let mut raw_text = String::new();
        loop {
            let event = reader.read_event().map_err(|err| {
                Error::Xml(format!("{err} at offset {}", reader.error_position()))
            })?;
            match &event {
                Event::Text(text) => {
                    raw_text.push_str(&text.decode().map_err(|err| Error::Xml(err.to_string()))?);
                    continue;
                }
                Event::GeneralRef(reference) => {
                    let name = reference
                        .decode()
                        .map_err(|err| Error::Xml(err.to_string()))?;
                    raw_text.push('&');
                    raw_text.push_str(&name);
                    raw_text.push(';');
                    continue;
                }
                _ => {}
            }
            if !raw_text.is_empty() {
                let raw = std::mem::take(&mut raw_text);
                first = false;
                self.pending_blank = None;
                self.raw_text(&raw)?;
            }
            let ends_element = matches!(event, Event::End(_));
            let was_first = std::mem::replace(&mut first, false);
            if let Some(blank) = self.pending_blank.take() {
                if ends_element {
                    self.push(Node::Text(blank));
                }
            }
            match event {
                Event::Start(start) => self.open.push(element_from(&start)?),
                Event::Empty(start) => self.close(element_from(&start)?)?,
                Event::End(_) => {
                    let element = self
                        .open
                        .pop()
                        .ok_or_else(|| xml_error("unexpected end tag"))?;
                    self.close(element)?;
                }
                Event::Text(_) | Event::GeneralRef(_) => unreachable!("gathered above"),
                Event::CData(text) => self.push(Node::CData(utf8(&text)?)),
                Event::Comment(text) => self.push(Node::Comment(utf8(&text)?)),
                Event::PI(_) => return Err(xml_error("processing instructions are not supported")),
                Event::Decl(_) if !(was_first && declared_first) => {
                    return Err(xml_error(
                        "XML declaration allowed only at the start of the document",
                    ));
                }
                Event::Decl(_) | Event::DocType(_) => {}
                Event::Eof => break,
            }
        }
        match (self.root, self.open.is_empty()) {
            (Some(root), true) => Ok(Document { root }),
            _ => Err(xml_error("no complete root element")),
        }
    }

    /// A text run as the document has it, references and all.
    fn raw_text(&mut self, raw: &str) -> Result<(), Error> {
        let text = quick_xml::escape::unescape(raw).map_err(|err| Error::Xml(err.to_string()))?;
        if self.open.is_empty() && !text.trim().is_empty() {
            return Err(xml_error("content outside the root element"));
        }
        self.text(&text);
        Ok(())
    }

    /// libxml2's `areBlanks()` without a DTD: blank text is dropped unless the element
    /// already holds text, or it is the element's only content.
    fn text(&mut self, text: &str) {
        let Some(element) = self.open.last_mut() else {
            return;
        };
        let blank = text.chars().all(|c| matches!(c, ' ' | '\t' | '\n'));
        if !blank || self.keep_blanks {
            self.push(Node::Text(text.to_string()));
            return;
        }
        let first_or_last_is_text = matches!(element.children.first(), Some(Node::Text(_)))
            || matches!(element.children.last(), Some(Node::Text(_)));
        if first_or_last_is_text {
            self.push(Node::Text(text.to_string()));
        } else if element.children.is_empty() {
            self.pending_blank = Some(text.to_string());
        }
    }

    /// Appends to the open element, joining adjacent text as libxml2 does.
    fn push(&mut self, node: Node) {
        let Some(element) = self.open.last_mut() else {
            return;
        };
        match (element.children.last_mut(), node) {
            (Some(Node::Text(last)), Node::Text(text)) => last.push_str(&text),
            (_, node) => element.children.push(node),
        }
    }

    fn close(&mut self, element: Element) -> Result<(), Error> {
        match self.open.last_mut() {
            Some(parent) => parent.children.push(Node::Element(element)),
            None if self.root.is_none() => self.root = Some(element),
            None => return Err(xml_error("more than one root element")),
        }
        Ok(())
    }
}

/// Attribute values are normalised (a literal tab or newline becomes a space) before
/// character references are expanded, as the XML spec and libxml2 require.
fn element_from(start: &BytesStart) -> Result<Element, Error> {
    let mut element = Element::new(utf8(start.name().as_ref())?);
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|err| Error::Xml(err.to_string()))?;
        let raw = utf8(&attribute.value)?.replace(['\t', '\n'], " ");
        let value = quick_xml::escape::unescape(&raw).map_err(|err| Error::Xml(err.to_string()))?;
        element
            .attributes
            .push((utf8(attribute.key.as_ref())?, value.into_owned()));
    }
    Ok(element)
}

fn utf8(bytes: &[u8]) -> Result<String, Error> {
    String::from_utf8(bytes.to_vec()).map_err(|err| Error::Xml(err.to_string()))
}

fn xml_error(message: &str) -> Error {
    Error::Xml(message.to_string())
}

#[cfg(test)]
mod tests {
    //! Text with character and entity references reads as libxml2 reads it, whatever events
    //! the XML reader splits it into.
    use super::{Document, Node};

    fn text_of(xml: &str) -> Vec<Node> {
        Document::parse(xml).expect("parses").root.children
    }

    #[test]
    fn references_inside_text_join_one_text_node() {
        assert_eq!(
            text_of("<a>x &amp; y &lt;z&gt; &#65;&#x42; &quot;q&apos;</a>"),
            vec![Node::Text("x & y <z> AB \"q'".to_string())]
        );
    }

    #[test]
    fn a_reference_alone_is_the_whole_text() {
        assert_eq!(text_of("<a>&amp;</a>"), vec![Node::Text("&".to_string())]);
    }

    #[test]
    fn blank_text_made_by_a_reference_is_blank_text() {
        // libxml2 keeps an element's only blank text, and drops blank text between elements.
        assert_eq!(text_of("<a>&#32;</a>"), vec![Node::Text(" ".to_string())]);
        let children = text_of("<a><b/>&#10;<c/></a>");
        assert!(children.iter().all(|node| matches!(node, Node::Element(_))));
    }

    #[test]
    fn references_around_an_element_stay_in_their_own_text() {
        let children = text_of("<a>1 &amp; <b/> &lt; 2</a>");
        assert_eq!(children.len(), 3);
        assert_eq!(children[0], Node::Text("1 & ".to_string()));
        assert_eq!(children[2], Node::Text(" < 2".to_string()));
    }

    #[test]
    fn a_carriage_return_survives_only_as_a_reference() {
        assert_eq!(
            text_of("<a>x&#13;y</a>"),
            vec![Node::Text("x\ry".to_string())]
        );
    }

    #[test]
    fn an_undefined_entity_is_an_error() {
        assert!(Document::parse("<a>&nbsp;</a>").is_err());
    }

    #[test]
    fn a_reference_outside_the_root_is_an_error() {
        assert!(Document::parse("<a/>&amp;").is_err());
    }
}
