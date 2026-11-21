//! `exportCsv()` and `importCsv()`'s CSV, as PHP's `fputcsv()` writes it and `fgetcsv()`
//! reads it: `"` encloses, `\` escapes, and a field is enclosed when it holds the separator,
//! a quote, a backslash, a space, a tab or a line break.

/// One field as `fputcsv()` writes it.
fn field(text: &str, separator: char) -> String {
    let enclose = text.contains([separator, '"', '\\', '\n', '\r', '\t', ' ']);
    if !enclose {
        return text.to_string();
    }
    let mut out = String::from('"');
    let mut escaped = false;
    for c in text.chars() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            out.push('"');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// `fputcsv()` of each row, each ending in a newline.
pub fn write(rows: &[Vec<String>], separator: char) -> String {
    let mut out = String::new();
    for row in rows {
        let fields: Vec<String> = row.iter().map(|text| field(text, separator)).collect();
        out.push_str(&fields.join(&separator.to_string()));
        out.push('\n');
    }
    out
}

/// `exportCsv($records)`: the first record's keys as the heading, then each record.
pub fn export(records: &[Vec<(String, String)>]) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    if let Some(first) = records.first() {
        rows.push(first.iter().map(|(key, _)| key.clone()).collect());
    }
    rows.extend(
        records
            .iter()
            .map(|record| record.iter().map(|(_, value)| value.clone()).collect()),
    );
    write(&rows, ';')
}

/// `exportCsv()`'s answer: the CSV with its download headers.
pub async fn reply(text: String) -> crate::mvc::router::Reply {
    let (sender, chunks) = tokio::sync::mpsc::channel(1);
    let _ = sender.send(bytes::Bytes::from(text)).await;
    crate::mvc::router::Reply::Stream(crate::mvc::stream::Streamed {
        headers: vec![
            ("content-type", "text/csv;charset=UTF-8".into()),
            ("content-transfer-encoding", "binary".into()),
            ("pragma", "no-cache".into()),
            ("expires", "0".into()),
        ],
        chunks,
    })
}

/// `fgetcsv()` over the whole payload: each line's fields; a blank line is `None` (PHP's
/// `[null]`).
pub fn read(payload: &str, separator: char) -> Vec<Option<Vec<String>>> {
    let mut lines = Vec::new();
    let mut chars = payload.chars().peekable();
    while chars.peek().is_some() {
        let mut fields = Vec::new();
        let mut current = String::new();
        let mut blank = true;
        loop {
            let Some(c) = chars.next() else {
                fields.push(std::mem::take(&mut current));
                break;
            };
            if c == '"' && current.is_empty() {
                blank = false;
                // An enclosed field: "" is a quote, \ keeps the next character.
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => {
                            current.push(c);
                            if let Some(next) = chars.next() {
                                current.push(next);
                            }
                        }
                        '"' if chars.peek() == Some(&'"') => {
                            chars.next();
                            current.push('"');
                        }
                        '"' => break,
                        other => current.push(other),
                    }
                }
                continue;
            }
            if c == '\n' || c == '\r' {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                fields.push(std::mem::take(&mut current));
                break;
            }
            blank = false;
            if c == separator {
                fields.push(std::mem::take(&mut current));
            } else {
                current.push(c);
            }
        }
        lines.push((!(blank && fields.len() == 1 && fields[0].is_empty())).then_some(fields));
    }
    lines
}

/// `importCsv()`'s parse: the separator (`,` or `;`, whichever comes first), the heading,
/// and each later non-blank line as a record of heading to field.
pub fn records(payload: &str) -> (Vec<String>, Vec<Vec<(String, String)>>) {
    let comma = payload.find(',').unwrap_or(9999);
    let semicolon = payload.find(';').unwrap_or(9999);
    let separator = if comma < semicolon { ',' } else { ';' };
    let mut heading: Vec<String> = Vec::new();
    let mut records = Vec::new();
    for line in read(payload, separator) {
        if heading.is_empty() {
            heading = line.unwrap_or_default();
            continue;
        }
        let Some(line) = line else {
            continue;
        };
        records.push(
            line.into_iter()
                .enumerate()
                .filter_map(|(index, text)| Some((heading.get(index)?.clone(), text)))
                .collect(),
        );
    }
    (heading, records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_enclosed_as_fputcsv_encloses_them() {
        let rows = vec![vec![
            "root".to_string(),
            "System Administrator".into(),
            "a\"b".into(),
            "x;y".into(),
            String::new(),
        ]];
        assert_eq!(
            write(&rows, ';'),
            "root;\"System Administrator\";\"a\"\"b\";\"x;y\";\n"
        );
    }

    #[test]
    fn a_payload_reads_back_with_its_heading() {
        let (heading, records) = records("name;descr\nalice;\"Alice B\"\n\nbob;\"x\"\"y\"\n");
        assert_eq!(heading, ["name", "descr"]);
        assert_eq!(
            records,
            vec![
                vec![
                    ("name".into(), "alice".into()),
                    ("descr".into(), "Alice B".into())
                ],
                vec![
                    ("name".into(), "bob".into()),
                    ("descr".into(), "x\"y".into())
                ],
            ]
        );
    }
}
