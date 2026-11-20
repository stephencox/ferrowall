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

/// The private keys (and PKCS#12 exports, which hold one) as the recorder masks them.
pub fn mask_keys(text: &str) -> String {
    let pem = regex::Regex::new(
        r"-----BEGIN (?:RSA |EC |ENCRYPTED )?PRIVATE KEY-----.*?-----END (?:RSA |EC |ENCRYPTED )?PRIVATE KEY-----(?:\\n)?",
    )
    .unwrap();
    let base64 = regex::Regex::new(
        "(?:LS0tLS1CRUdJTiBQUklWQVRFIEtFWS0tLS0t|LS0tLS1CRUdJTiBSU0EgUFJJVkFURSBLRVktLS0tL|LS0tLS1CRUdJTiBFQyBQUklWQVRFIEtFWS0tLS0t|LS0tLS1CRUdJTiBFTkNSWVBURUQgUFJJVkFURSBLRVkt)[A-Za-z0-9+/=]*",
    )
    .unwrap();
    let pkcs12 = regex::Regex::new(r#""payload_b64":"[^"]*""#).unwrap();
    let text = pem.replace_all(text, "<private key>");
    let text = base64.replace_all(&text, "<private key>");
    pkcs12
        .replace_all(&text, r#""payload_b64":"<pkcs12>""#)
        .into_owned()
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

/// A stand-in for the certificate authority the certificate sequence makes first: the
/// recordings never show its PEM, only what it parses to (`trust_cert_ca_info`).
pub const FAKE_CA: &str = "-----BEGIN CERTIFICATE-----\nFAKECA\n-----END CERTIFICATE-----\n";

fn recorded_body(name: &str) -> Value {
    serde_json::from_str(crate::lab::recording(name)["body"].as_str().unwrap()).unwrap()
}

/// The helper for the certificate sequence (`trust_cert_`): `create`, `sign` and `reissue`
/// answer the certificate PHP made for that subject, in the order PHP made them; `parse`,
/// `dump`, `verify` and `pkcs12` answer as the real helper did for those PEMs.
pub fn install_cert(lab: &Lab) -> Arc<Mutex<Vec<(String, Value)>>> {
    // The lab config's GUI certificate has its key redacted; the throwaway's has a key, which
    // the recordings mask: the stand-in key masks the same.
    let path = lab.dir.path().join("config.xml");
    let config = std::fs::read_to_string(&path).unwrap();
    use base64::Engine;
    let key = base64::engine::general_purpose::STANDARD.encode(FAKE_KEY);
    std::fs::write(
        &path,
        config.replace("<prv>REDACTED</prv>", &format!("<prv>{key}</prv>")),
    )
    .unwrap();
    let parsed = parsed();
    let csrs: serde_json::Map<String, Value> = serde_json::from_str::<Value>(
        &std::fs::read_to_string(testdata("trust/parsed_csr.json")).unwrap(),
    )
    .unwrap()
    .as_object()
    .unwrap()
    .clone();
    let pem = |name: &str, key: &str| {
        recorded_body(name)["cert"][key]
            .as_str()
            .unwrap()
            .to_string()
    };
    let server = pem("trust_cert_get_server", "crt_payload");
    let reissued = pem("trust_cert_get_server_reissued", "crt_payload");
    let csr = pem("trust_cert_get_csr", "csr_payload");
    let signed = pem("trust_cert_get_signed", "crt_payload");
    let client = recorded_body("trust_cert_search")["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["descr"] == "Lab client")
        .map(|row| row["crt_payload"].as_str().unwrap().to_string())
        .unwrap();
    // The CA as it parses: PHP's ca_info, its subject the server certificate's issuer.
    let issuer = parsed[&server]["issuer"].clone();
    let fake_ca =
        json!({"parsed": recorded_body("trust_cert_ca_info"), "subject": issuer, "issuer": issuer});
    let dumps = [
        (server.clone(), recorded_body("trust_cert_raw_dump_server")),
        (csr.clone(), recorded_body("trust_cert_raw_dump_csr")),
    ];
    let asked: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let seen = Arc::clone(&asked);
    let serials: Arc<Mutex<u64>> = Arc::default();
    lab.configd.handle(move |action| {
        let (step, path) = trust_call(action)?;
        let input: Value = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
        seen.lock().unwrap().push((step.clone(), input.clone()));
        let serial = |caref: &Value| {
            caref.as_str().filter(|caref| !caref.is_empty()).map(|_| {
                let mut next = serials.lock().unwrap();
                *next += 1;
                next.to_string()
            })
        };
        let answer = match step.as_str() {
            "parse" => {
                let list = |key: &str, each: &dyn Fn(&str) -> Value| -> Vec<Value> {
                    input[key]
                        .as_array()
                        .map(|items| items.iter().map(|item| each(item.as_str().unwrap_or_default())).collect())
                        .unwrap_or_default()
                };
                json!({
                    "x509": list("x509", &|pem| if pem == FAKE_CA { fake_ca.clone() } else { parsed.get(pem).cloned().unwrap_or(json!(false)) }),
                    "csr": list("csr", &|pem| csrs.get(pem).cloned().unwrap_or(json!(false))),
                    "key": list("key", &|pem| json!(pem.contains("PRIVATE KEY"))),
                    "pair": input["pair"].as_array().map(|pairs| pairs.iter().map(|_| json!(true)).collect::<Vec<_>>()).unwrap_or_default(),
                })
            }
            "create" => match input["dn"]["commonName"].as_str().unwrap_or_default() {
                "Cert Lab CA" => json!({"caref": "", "crt": FAKE_CA, "prv": FAKE_KEY, "serial": null}),
                "server.lab.internal" => json!({"crt": server, "prv": FAKE_KEY, "serial": serial(&input["caref"])}),
                "root" => json!({"crt": client, "prv": FAKE_KEY, "serial": serial(&input["caref"])}),
                "csr.lab.internal" => json!({"caref": false, "csr": csr, "prv": FAKE_KEY, "serial": null}),
                other => json!({"error": format!("no recording for {other}")}),
            },
            "sign" => json!({"crt": signed, "serial": serial(&input["caref"])}),
            "reissue" => json!({"crt": reissued, "serial": serial(&input["caref"])}),
            "verify" => json!({"stdout": "stdin: OK\n", "stderr": "", "exit_status": 0}),
            "dump" => {
                let wanted = input["x509"].as_str().or_else(|| input["csr"].as_str()).unwrap_or_default();
                dumps.iter().find(|(pem, _)| pem == wanted).map(|(_, dump)| dump.clone()).unwrap_or(json!([]))
            }
            "pkcs12" => json!({"payload": "UEtDUzEy"}),
            _ => return Some("Execute error".into()),
        };
        Some(answer.to_string())
    });
    asked
}

/// A stand-in certificate for the revocation sequence (its PEMs are never in an answer).
pub const FAKE_CERT: &str = "-----BEGIN CERTIFICATE-----\nFAKECERT\n-----END CERTIFICATE-----\n";

/// The helper for the revocation sequence (`trust_crl_`): `create` answers a stand-in, `crl`
/// the list PHP signed for that many revoked certificates (or the import's refusal), `ocsp`
/// and `dump` PHP's answers.
pub fn install_crl(lab: &Lab) -> Arc<Mutex<Vec<(String, Value)>>> {
    let signed = |name: &str| {
        recorded_body(name)["crl"]["text"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (one, two) = (signed("trust_crl_get_after"), signed("trust_crl_get_both"));
    let ocsp = recorded_body("trust_crl_ocsp");
    let dump = recorded_body("trust_crl_raw_dump");
    let asked: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let seen = Arc::clone(&asked);
    lab.configd.handle(move |action| {
        let (step, path) = trust_call(action)?;
        let input: Value = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
        seen.lock().unwrap().push((step.clone(), input.clone()));
        let answer = match step.as_str() {
            "create" => json!({"crt": FAKE_CERT, "prv": FAKE_KEY, "serial": "1"}),
            "parse" => json!({"x509": input["x509"].as_array().map(|items| items.iter().map(|_| json!(false)).collect::<Vec<_>>()).unwrap_or_default(), "csr": [], "key": [], "pair": []}),
            "crl" if input["crlmethod"] == "existing" => json!({"validations": {"crl.text": "Invalid CRL provided."}}),
            "crl" => {
                use base64::Engine;
                let text = if input["revoked"].as_array().map_or(0, Vec::len) > 1 { &two } else { &one };
                json!({"text": base64::engine::general_purpose::STANDARD.encode(text)})
            }
            "ocsp" => ocsp.clone(),
            "dump" => dump.clone(),
            _ => return Some("Execute error".into()),
        };
        Some(answer.to_string())
    });
    asked
}
