//! PHP's `gettext()` over OPNsense's catalogs: a GNU `.mo` file, as
//! `/usr/local/share/locale/<language>/LC_MESSAGES/OPNsense.mo` installs it.
//!
//! A msgid without a translation is its own translation, as gettext answers it. A plural
//! entry is found by its singular msgid and gives its first form, which is what `gettext()`
//! (not `ngettext()`) returns for it.

use std::collections::BTreeMap;
use std::path::Path;

/// The two words a GNU catalog starts with, by byte order.
const MAGIC_LITTLE: [u8; 4] = [0xde, 0x12, 0x04, 0x95];
const MAGIC_BIG: [u8; 4] = [0x95, 0x04, 0x12, 0xde];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("malformed catalog: {0}")]
    Malformed(&'static str),
}

/// One language's translations, msgid to msgstr.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    entries: BTreeMap<String, String>,
}

static ENGLISH: Catalog = Catalog {
    entries: BTreeMap::new(),
};

impl Catalog {
    /// Reads a GNU catalog in either byte order. Every offset and length is checked against
    /// the file, so a file that lies about its contents is refused rather than misread.
    pub fn load(path: &Path) -> Result<Catalog, Error> {
        parse(&std::fs::read(path)?)
    }

    /// No translations: OPNsense's own language, `en_US`.
    pub fn english() -> &'static Catalog {
        &ENGLISH
    }

    pub fn gettext<'a>(&'a self, msgid: &'a str) -> &'a str {
        self.entries.get(msgid).map_or(msgid, String::as_str)
    }

    /// Every translated msgid with its translation, in msgid order.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|(msgid, msgstr)| (msgid.as_str(), msgstr.as_str()))
    }
}

/// The file's 32-bit words, in its own byte order.
struct Words<'a> {
    bytes: &'a [u8],
    big_endian: bool,
}

impl Words<'_> {
    fn at(&self, offset: usize) -> Result<usize, Error> {
        let word: [u8; 4] = offset
            .checked_add(4)
            .and_then(|end| self.bytes.get(offset..end))
            .and_then(|word| word.try_into().ok())
            .ok_or(Error::Malformed("a table runs past the end of the file"))?;
        let value = if self.big_endian {
            u32::from_be_bytes(word)
        } else {
            u32::from_le_bytes(word)
        };
        usize::try_from(value).map_err(|_| Error::Malformed("an offset does not fit"))
    }

    /// The `index`th string of the table at `table`: its length and offset, then its bytes.
    fn string(&self, table: usize, index: usize) -> Result<&[u8], Error> {
        let row = index
            .checked_mul(8)
            .and_then(|row| row.checked_add(table))
            .ok_or(Error::Malformed("a table runs past the end of the file"))?;
        let (length, offset) = (self.at(row)?, self.at(row + 4)?);
        offset
            .checked_add(length)
            .and_then(|end| self.bytes.get(offset..end))
            .ok_or(Error::Malformed("a string runs past the end of the file"))
    }
}

fn parse(bytes: &[u8]) -> Result<Catalog, Error> {
    let big_endian = match bytes.get(0..4) {
        Some(magic) if magic == MAGIC_LITTLE => false,
        Some(magic) if magic == MAGIC_BIG => true,
        _ => return Err(Error::Malformed("not a GNU catalog")),
    };
    let words = Words { bytes, big_endian };
    let (count, originals, translations) = (words.at(8)?, words.at(12)?, words.at(16)?);
    if count > bytes.len() / 16 {
        return Err(Error::Malformed("more strings than the file can hold"));
    }
    let mut entries = BTreeMap::new();
    for index in 0..count {
        let msgid = singular(words.string(originals, index)?);
        let msgstr = singular(words.string(translations, index)?);
        if msgid.is_empty() || msgstr.is_empty() {
            continue;
        }
        let text = |bytes: &[u8]| {
            std::str::from_utf8(bytes)
                .map(str::to_string)
                .map_err(|_| Error::Malformed("a string is not UTF-8"))
        };
        entries.insert(text(msgid)?, text(msgstr)?);
    }
    Ok(Catalog { entries })
}

/// The first of a plural entry's NUL-separated forms, or the whole string.
fn singular(text: &[u8]) -> &[u8] {
    text.split(|byte| *byte == 0).next().unwrap_or(text)
}
