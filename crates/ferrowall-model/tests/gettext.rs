//! gettext(), against `tools/goldens/gettext.php`'s recording of PHP's own `gettext()` in
//! German for every msgid the ported code translates, read from OPNsense's German catalog.

use std::path::PathBuf;

use ferrowall_model::gettext::{Catalog, Error};
use serde_json::Value;

fn testdata(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

/// OPNsense 26.7's German catalog, cut down to the msgids `gettext.php` recorded.
fn german() -> Catalog {
    Catalog::load(&testdata("locale/de_DE/LC_MESSAGES/OPNsense.mo")).unwrap()
}

/// A little-endian GNU catalog holding `entries`, sorted as `msgfmt` writes them.
fn catalog_file(entries: &[(&[u8], &[u8])]) -> Vec<u8> {
    let mut entries = entries.to_vec();
    entries.sort();
    let count = u32::try_from(entries.len()).unwrap();
    let (originals, translations) = (28, 28 + 8 * count);
    let mut strings = Vec::new();
    let mut table = |texts: &mut dyn Iterator<Item = &[u8]>| {
        let mut rows = Vec::new();
        for text in texts {
            let start = 28 + 16 * count + u32::try_from(strings.len()).unwrap();
            rows.extend(u32::try_from(text.len()).unwrap().to_le_bytes());
            rows.extend(start.to_le_bytes());
            strings.extend_from_slice(text);
            strings.push(0);
        }
        rows
    };
    let original_rows = table(&mut entries.iter().map(|(msgid, _)| *msgid));
    let translation_rows = table(&mut entries.iter().map(|(_, msgstr)| *msgstr));
    let mut file = Vec::new();
    for word in [0x9504_12de_u32, 0, count, originals, translations, 0, 0] {
        file.extend(word.to_le_bytes());
    }
    file.extend(original_rows);
    file.extend(translation_rows);
    file.extend(strings);
    file
}

/// The same catalog with its header and tables in big-endian order.
fn big_endian(file: &[u8]) -> Vec<u8> {
    let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
    let count = word(8) as usize;
    let mut words: Vec<usize> = (0..7).map(|index| index * 4).collect();
    for table in [word(12) as usize, word(16) as usize] {
        words.extend((0..count * 2).map(|index| table + index * 4));
    }
    let mut swapped = file.to_vec();
    for at in words {
        swapped[at..at + 4].copy_from_slice(&word(at).to_be_bytes());
    }
    swapped
}

fn load(bytes: &[u8]) -> Result<Catalog, Error> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("OPNsense.mo");
    std::fs::write(&path, bytes).unwrap();
    Catalog::load(&path)
}

#[test]
fn every_recorded_msgid_translates_like_php() {
    let catalog = german();
    let text = std::fs::read_to_string(testdata("goldens/gettext.php.json")).unwrap();
    let recorded: Value = serde_json::from_str(&text).unwrap();
    let recorded = recorded.as_object().unwrap();
    for (msgid, php) in recorded {
        assert_eq!(catalog.gettext(msgid), php.as_str().unwrap(), "{msgid:?}");
    }
    assert!(recorded.len() > 2000, "{} msgids", recorded.len());
}

#[test]
fn both_byte_orders_load() {
    let file = std::fs::read(testdata("locale/de_DE/LC_MESSAGES/OPNsense.mo")).unwrap();
    let little = load(&file).unwrap();
    let big = load(&big_endian(&file)).unwrap();
    assert_eq!(
        big.gettext("A value is required."),
        "Ein Wert ist erforderlich."
    );
    assert!(little.entries().eq(big.entries()));
}

#[test]
fn an_untranslated_msgid_is_itself() {
    let catalog = german();
    assert_eq!(catalog.gettext("no such msgid"), "no such msgid");
    assert_eq!(catalog.gettext(""), "");
    assert_eq!(Catalog::english().gettext("System"), "System");
}

#[test]
fn the_header_and_empty_translations_are_not_entries() {
    let catalog = load(&catalog_file(&[
        (b"", b"Content-Type: text/plain; charset=UTF-8\n"),
        (b"Kept", b""),
        (b"Save", b"Speichern"),
    ]))
    .unwrap();
    assert_eq!(catalog.gettext("Kept"), "Kept");
    assert_eq!(
        catalog.entries().collect::<Vec<_>>(),
        vec![("Save", "Speichern")]
    );
}

#[test]
fn a_plural_entry_keys_on_its_singular() {
    let catalog = load(&catalog_file(&[(
        b"%s rule\0%s rules",
        b"%s Regel\0%s Regeln",
    )]))
    .unwrap();
    assert_eq!(catalog.gettext("%s rule"), "%s Regel");
}

#[test]
fn a_catalog_that_lies_about_its_size_is_refused() {
    let file = catalog_file(&[(b"Save", b"Speichern")]);
    assert!(matches!(
        load(&file[..file.len() - 3]),
        Err(Error::Malformed(_))
    ));
    assert!(matches!(load(&file[..20]), Err(Error::Malformed(_))));
    let mut huge = file.clone();
    huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(load(&huge), Err(Error::Malformed(_))));
    let mut wrong = file;
    wrong[0..4].copy_from_slice(b"PNG\0");
    assert!(matches!(load(&wrong), Err(Error::Malformed(_))));
}

#[test]
fn a_missing_catalog_is_an_error() {
    assert!(matches!(
        Catalog::load(&testdata("locale/xx_XX/LC_MESSAGES/OPNsense.mo")),
        Err(Error::Io(_))
    ));
}
