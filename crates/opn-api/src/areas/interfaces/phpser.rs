//! PHP `serialize()` / `unserialize()` for the arrays `interfaces.php`
//! keeps in `/tmp/.interfaces.apply`, and `Config::toArray()` of a config
//! element, so this API and the PHP pages share the same pending-apply file.

use opn_model::Element;

/// A PHP value as `unserialize()` returns it (arrays keep their key order).
#[derive(Debug, Clone, PartialEq)]
pub enum Php {
    Null,
    Bool(bool),
    Int(i64),
    Float(String),
    Str(String),
    Arr(Vec<(Key, Php)>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    Int(i64),
    Str(String),
}

impl Key {
    fn matches(&self, name: &str) -> bool {
        match self {
            Key::Str(text) => text == name,
            Key::Int(number) => number.to_string() == name,
        }
    }
}

impl Php {
    pub fn get(&self, name: &str) -> Option<&Php> {
        match self {
            Php::Arr(pairs) => pairs.iter().find(|(key, _)| key.matches(name)).map(|(_, value)| value),
            _ => None,
        }
    }

    /// PHP `empty()`.
    pub fn is_empty(&self) -> bool {
        match self {
            Php::Null => true,
            Php::Bool(flag) => !flag,
            Php::Int(number) => *number == 0,
            Php::Float(text) => text.parse::<f64>().map(|value| value == 0.0).unwrap_or(false),
            Php::Str(text) => text.is_empty() || text == "0",
            Php::Arr(pairs) => pairs.is_empty(),
        }
    }

    /// `$array[$name] = $value` (replace in place or append).
    pub fn set(&mut self, name: &str, value: Php) {
        if !matches!(self, Php::Arr(_)) {
            *self = Php::Arr(Vec::new());
        }
        if let Php::Arr(pairs) = self {
            match pairs.iter_mut().find(|(key, _)| key.matches(name)) {
                Some(slot) => slot.1 = value,
                None => pairs.push((Key::Str(name.to_string()), value)),
            }
        }
    }
}

fn write_str(out: &mut String, text: &str) {
    out.push_str(&format!("s:{}:\"{}\";", text.len(), text));
}

/// `serialize()`.
pub fn serialize(value: &Php) -> String {
    let mut out = String::new();
    write(&mut out, value);
    out
}

fn write(out: &mut String, value: &Php) {
    match value {
        Php::Null => out.push_str("N;"),
        Php::Bool(flag) => out.push_str(if *flag { "b:1;" } else { "b:0;" }),
        Php::Int(number) => out.push_str(&format!("i:{number};")),
        Php::Float(text) => out.push_str(&format!("d:{text};")),
        Php::Str(text) => write_str(out, text),
        Php::Arr(pairs) => {
            out.push_str(&format!("a:{}:{{", pairs.len()));
            for (key, item) in pairs {
                match key {
                    Key::Int(number) => out.push_str(&format!("i:{number};")),
                    Key::Str(text) => write_str(out, text),
                }
                write(out, item);
            }
            out.push('}');
        }
    }
}

/// `unserialize($text, ['allowed_classes' => false])` for scalars and arrays.
pub fn unserialize(text: &str) -> Option<Php> {
    let bytes = text.as_bytes();
    let mut at = 0;
    let value = read(bytes, &mut at)?;
    Some(value)
}

fn read_until(bytes: &[u8], at: &mut usize, stop: u8) -> Option<String> {
    let start = *at;
    while *at < bytes.len() && bytes[*at] != stop {
        *at += 1;
    }
    let out = String::from_utf8(bytes.get(start..*at)?.to_vec()).ok()?;
    *at += 1;
    Some(out)
}

fn expect(bytes: &[u8], at: &mut usize, byte: u8) -> Option<()> {
    (bytes.get(*at) == Some(&byte)).then(|| *at += 1)
}

fn read(bytes: &[u8], at: &mut usize) -> Option<Php> {
    let tag = *bytes.get(*at)?;
    *at += 1;
    if tag == b'N' {
        expect(bytes, at, b';')?;
        return Some(Php::Null);
    }
    expect(bytes, at, b':')?;
    match tag {
        b'b' => Some(Php::Bool(read_until(bytes, at, b';')? == "1")),
        b'i' => read_until(bytes, at, b';')?.parse().ok().map(Php::Int),
        b'd' => Some(Php::Float(read_until(bytes, at, b';')?)),
        b's' => {
            let len: usize = read_until(bytes, at, b':')?.parse().ok()?;
            expect(bytes, at, b'"')?;
            let text = String::from_utf8(bytes.get(*at..*at + len)?.to_vec()).ok()?;
            *at += len;
            expect(bytes, at, b'"')?;
            expect(bytes, at, b';')?;
            Some(Php::Str(text))
        }
        b'a' => {
            let count: usize = read_until(bytes, at, b':')?.parse().ok()?;
            expect(bytes, at, b'{')?;
            let mut pairs = Vec::with_capacity(count);
            for _ in 0..count {
                let key = match read(bytes, at)? {
                    Php::Int(number) => Key::Int(number),
                    Php::Str(text) => Key::Str(text),
                    _ => return None,
                };
                pairs.push((key, read(bytes, at)?));
            }
            expect(bytes, at, b'}')?;
            Some(Php::Arr(pairs))
        }
        _ => None,
    }
}

/// `Config::toArray()` of one element: text for a leaf, an array of the
/// children otherwise; a repeated tag becomes a list.
pub fn from_element(element: &Element) -> Php {
    let children: Vec<&Element> = element.element_children().collect();
    if children.is_empty() {
        return Php::Str(element.text());
    }
    let mut pairs: Vec<(Key, Php)> = Vec::new();
    for child in &children {
        let count = children.iter().filter(|other| other.name == child.name).count();
        let value = from_element(child);
        if count > 1 {
            match pairs.iter_mut().find(|(key, _)| key.matches(&child.name)) {
                Some((_, Php::Arr(list))) => {
                    let index = list.len() as i64;
                    list.push((Key::Int(index), value));
                }
                _ => pairs.push((Key::Str(child.name.clone()), Php::Arr(vec![(Key::Int(0), value)]))),
            }
        } else {
            pairs.push((Key::Str(child.name.clone()), value));
        }
    }
    Php::Arr(pairs)
}

/// A list of elements as `config_read_array()` returns a repeated section.
pub fn list(elements: &[Element]) -> Php {
    Php::Arr(elements.iter().enumerate().map(|(index, element)| (Key::Int(index as i64), from_element(element))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use opn_model::Document;

    #[test]
    fn round_trips_what_php_writes() {
        // serialize(['opt1' => ['ifcfg' => ['if' => 'lo1', 'enable' => '1', 'devices' => ['lo1']], 'ppps' => []]]) in PHP 8.
        let text = r#"a:1:{s:4:"opt1";a:2:{s:5:"ifcfg";a:3:{s:2:"if";s:3:"lo1";s:6:"enable";s:1:"1";s:7:"devices";a:1:{i:0;s:3:"lo1";}}s:4:"ppps";a:0:{}}}"#;
        let value = unserialize(text).unwrap();
        assert_eq!(serialize(&value), text);
        assert_eq!(value.get("opt1").and_then(|entry| entry.get("ifcfg")).and_then(|cfg| cfg.get("if")), Some(&Php::Str("lo1".into())));
        assert!(value.get("opt1").unwrap().get("ppps").unwrap().is_empty());
        assert_eq!(unserialize("b:0;"), Some(Php::Bool(false)));
        assert_eq!(unserialize(r#"s:5:"a"b;c";"#), Some(Php::Str("a\"b;c".into())));
    }

    #[test]
    fn config_elements_become_arrays() {
        let document = Document::parse("<x><opt1><if>lo1</if><descr/><wireless><wep><key><value>a</value></key><key><value>b</value></key></wep></wireless></opt1></x>").unwrap();
        let value = from_element(document.root.child("opt1").unwrap());
        assert_eq!(
            serialize(&value),
            r#"a:3:{s:2:"if";s:3:"lo1";s:5:"descr";s:0:"";s:8:"wireless";a:1:{s:3:"wep";a:1:{s:3:"key";a:2:{i:0;a:1:{s:5:"value";s:1:"a";}i:1;a:1:{s:5:"value";s:1:"b";}}}}}"#
        );
    }
}
