//! The Trust helper for the tests: the fake configd answers `ferrowall trust <step> <path>`
//! from what the stock GUI made on the throwaway VM: `create` with the certificate PHP
//! created for that subject (and a stand-in key), `parse` with the real helper's answer for
//! each certificate (testdata/trust/parsed.json), `dump` with PHP's recorded dump.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::lab::Lab;

/// A stand-in for a private key: not a key, shaped like one so the recorder's mask covers it.
pub const FAKE_KEY: &str = "-----BEGIN PRIVATE KEY-----\nFAKE\n-----END PRIVATE KEY-----\n";

fn testdata(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

pub fn parsed() -> serde_json::Map<String, Value> {
    serde_json::from_str::<Value>(&std::fs::read_to_string(testdata("trust/parsed.json")).unwrap())
        .unwrap()
        .as_object()
        .unwrap()
        .clone()
}

/// `ferrowall trust '<step>' '<path>'`.
pub fn trust_call(action: &str) -> Option<(String, String)> {
    let rest = action.strip_prefix("ferrowall trust '")?;
    let (step, rest) = rest.split_once("' '")?;
    Some((step.to_string(), rest.strip_suffix('\'')?.to_string()))
}

/// The private keys as the recorder masks them, in a JSON body.
pub fn mask_keys(text: &str) -> String {
    let pem = regex::Regex::new(
        r"-----BEGIN (?:RSA |EC |ENCRYPTED )?PRIVATE KEY-----.*?-----END (?:RSA |EC |ENCRYPTED )?PRIVATE KEY-----(?:\\n)?",
    )
    .unwrap();
    let base64 = regex::Regex::new(
        "(?:LS0tLS1CRUdJTiBQUklWQVRFIEtFWS0tLS0t|LS0tLS1CRUdJTiBSU0EgUFJJVkFURSBLRVktLS0tL|LS0tLS1CRUdJTiBFQyBQUklWQVRFIEtFWS0tLS0t|LS0tLS1CRUdJTiBFTkNSWVBURUQgUFJJVkFURSBLRVkt)[A-Za-z0-9+/=]*",
    )
    .unwrap();
    let text = pem.replace_all(text, "<private key>");
    base64.replace_all(&text, "<private key>").into_owned()
}

/// Installs the helper on `lab`'s configd; every step asked is recorded, with its input.
pub fn install(lab: &Lab) -> Arc<Mutex<Vec<(String, Value)>>> {
    let parsed = parsed();
    let dump: Value = serde_json::from_str(
        crate::lab::recording("trust_ca_raw_dump")["body"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let asked: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let seen = Arc::clone(&asked);
    let serials: Arc<Mutex<HashMap<String, u64>>> = Arc::default();
    lab.configd.handle(move |action| {
        let (step, path) = trust_call(action)?;
        let input: Value = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
        seen.lock().unwrap().push((step.clone(), input.clone()));
        let answer = match step.as_str() {
            "parse" => {
                let list = |key: &str, each: &dyn Fn(&Value) -> Value| -> Vec<Value> {
                    input[key].as_array().map(|items| items.iter().map(each).collect()).unwrap_or_default()
                };
                json!({
                    "x509": list("x509", &|pem| parsed.get(pem.as_str().unwrap_or_default()).cloned().unwrap_or(json!(false))),
                    "csr": list("csr", &|_| json!(false)),
                    "key": list("key", &|pem| json!(pem.as_str().is_some_and(|pem| pem.contains("PRIVATE KEY")))),
                })
            }
            "create" => {
                let name = input["dn"]["commonName"].as_str().unwrap_or_default();
                let crt = parsed
                    .iter()
                    .find(|(_, found)| found["parsed"]["commonname"] == name)
                    .map(|(pem, _)| pem.clone());
                let caref = input["caref"].as_str().unwrap_or_default().to_string();
                let serial = (!caref.is_empty()).then(|| {
                    let mut serials = serials.lock().unwrap();
                    let next = serials.entry(caref.clone()).or_insert(0);
                    *next += 1;
                    next.to_string()
                });
                match crt {
                    Some(crt) => json!({"caref": caref, "crt": crt, "prv": FAKE_KEY, "serial": serial}),
                    None => json!({"error": "no such subject in the recordings"}),
                }
            }
            "dump" => dump.clone(),
            _ => return Some("Execute error".into()),
        };
        Some(answer.to_string())
    });
    asked
}
