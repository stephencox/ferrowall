use std::fs;
use std::path::PathBuf;

use ferrowall_model::Document;

fn testdata(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/xml")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

fn assert_formats_like_php(name: &str) {
    let input = testdata(&format!("{name}.in.xml"));
    let expected = testdata(&format!("{name}.php.xml"));
    let written = Document::parse(&input).unwrap().to_xml();
    assert_eq!(written, expected, "{name}");
}

#[test]
fn formats_like_config_tostring_for_the_lab_config() {
    assert_formats_like_php("lab");
}

#[test]
fn formats_like_config_tostring_for_the_factory_config() {
    assert_formats_like_php("factory");
}

#[test]
fn formats_like_config_tostring_for_edge_cases() {
    assert_formats_like_php("edge");
}

#[test]
fn formatting_is_stable() {
    for name in ["lab", "factory", "edge"] {
        let written = testdata(&format!("{name}.php.xml"));
        assert_eq!(
            Document::parse(&written).unwrap().to_xml(),
            written,
            "{name}"
        );
    }
}

#[test]
fn find_matches_rooted_and_descendant_mounts() {
    let document = Document::parse(&testdata("lab.in.xml")).unwrap();

    let firmware = document.find("/system/firmware");
    assert_eq!(firmware.len(), 1);
    assert_eq!(firmware[0].name, "firmware");

    let cron = document.find("//OPNsense/cron");
    assert_eq!(cron.len(), 1);
    assert_eq!(cron[0].name, "cron");

    assert!(document.find("/system/no_such_section").is_empty());
}

#[test]
fn find_or_create_builds_missing_sections_from_the_root() {
    let mut document = Document::parse("<opnsense><system/></opnsense>").unwrap();
    document.find_or_create("//OPNsense/cron").set_text("x");
    assert_eq!(
        document.to_xml(),
        "<?xml version=\"1.0\"?>\n<opnsense>\n  <system/>\n  <OPNsense>\n    <cron>x</cron>\n  </OPNsense>\n</opnsense>\n"
    );
}

#[test]
fn broken_xml_is_an_error() {
    assert!(Document::parse("<opnsense><system></opnsense>").is_err());
    assert!(Document::parse("").is_err());
}

#[test]
fn characters_xml_does_not_allow_become_replacement_characters() {
    // Recorded from Config::__toString()'s steps on OPNsense 26.7: libxml2 writes U+FFFD
    // for control characters XML 1.0 forbids, and leaves DEL as it is.
    let mut document = Document::parse("<opnsense><a/><b/></opnsense>").unwrap();
    document
        .root
        .child_mut("a")
        .unwrap()
        .set_text("a\u{b}b\u{1}c\u{7f}d");
    document
        .root
        .child_mut("b")
        .unwrap()
        .set_attr("t", "q\u{b}r");
    document.root.child_mut("b").unwrap().set_text("y");
    assert_eq!(
        document.to_xml(),
        "<?xml version=\"1.0\"?>\n<opnsense>\n  <a>a&#xFFFD;b&#xFFFD;c\u{7f}d</a>\n  <b t=\"q&#xFFFD;r\">y</b>\n</opnsense>\n"
    );
}

#[test]
fn noncharacters_xml_does_not_allow_become_replacement_characters() {
    // Recorded on OPNsense 26.7 (record.sh xml): U+FFFE and U+FFFF set through SimpleXML in
    // a text and an attribute of the factory config, then Config::__toString().
    let mut document = Document::parse(&testdata("factory.in.xml")).unwrap();
    let node = document.root.append_element("nonchars");
    node.set_text("a\u{fffe}b\u{ffff}c");
    node.set_attr("value", "x\u{ffff}y");
    assert_eq!(document.to_xml(), testdata("nonchars.php.xml"));
}

#[test]
fn simplexml_loading_keeps_blank_text() {
    // simplexml_load_file() without LIBXML_NOBLANKS, as ControllerBase reads form XML: the
    // indentation around a CDATA section is part of the element's text.
    let document =
        Document::parse_keeping_blanks("<form><help>\n  <![CDATA[a<b>]]>\n</help></form>").unwrap();
    assert_eq!(document.root.child("help").unwrap().text(), "\n  a<b>\n");
    let document = Document::parse("<form><help>\n  <![CDATA[a<b>]]>\n</help></form>").unwrap();
    assert_eq!(document.root.child("help").unwrap().text(), "a<b>");
}

/// libxml2 refuses text outside the root element and an XML declaration anywhere but the
/// very start, so `simplexml_load_string()` (and a restore) fails on such a file.
#[test]
fn text_outside_the_root_and_a_late_declaration_are_refused() {
    use ferrowall_model::Document;
    assert!(Document::parse("not xml <?xml version=\"1.0\"?><opnsense/>").is_err());
    assert!(Document::parse("junk<opnsense/>").is_err());
    assert!(Document::parse("<opnsense/>trailing").is_err());
    assert!(Document::parse(" <?xml version=\"1.0\"?><opnsense/>").is_err());
    assert!(Document::parse("<?xml version=\"1.0\"?>\n<opnsense/>\n").is_ok());
    assert!(Document::parse("\n  <opnsense/>  \n").is_ok());
}
