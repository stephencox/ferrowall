//! PHP's encodings of what the API answers, against json.php's recording on OPNsense 26.7.

use std::path::PathBuf;

use ferrowall_api::mvc::request::parse_str;
use ferrowall_api::mvc::response::{htmlspecialchars_noquotes, php_json_encode};
use serde_json::Value;

fn golden(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/goldens")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn cases_with_recording(cases: &str, key: &str) -> Vec<(Value, Value)> {
    let cases = golden(cases);
    let recorded = golden("json.php.json");
    cases
        .as_array()
        .unwrap()
        .iter()
        .cloned()
        .zip(recorded[key].as_array().unwrap().iter().cloned())
        .collect()
}

#[test]
fn json_encode_matches_php() {
    for (value, php) in cases_with_recording("json.cases.json", "json") {
        assert_eq!(php_json_encode(&value, false), php["plain"], "{value}");
        assert_eq!(
            php_json_encode(&value, true),
            php["unescaped_slashes"],
            "{value}"
        );
    }
}

#[test]
fn htmlspecialchars_matches_php() {
    for (value, php) in cases_with_recording("json.cases.json", "json") {
        let plain = php["plain"].as_str().unwrap();
        assert_eq!(htmlspecialchars_noquotes(plain), php["escaped"], "{value}");
    }
}

#[test]
fn parse_str_matches_php() {
    for (body, php) in cases_with_recording("parse_str.cases.json", "parse_str") {
        let body = body.as_str().unwrap();
        assert_eq!(php_json_encode(&parse_str(body), false), php, "{body:?}");
    }
}
