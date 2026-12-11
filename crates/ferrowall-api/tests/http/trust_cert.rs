//! Trust: Certificates (`Trust/Api/CertController.php`), against the stock API's sequence
//! recorded on the throwaway VM (`trust_cert_`), the Trust helper answering as the real one
//! did there (tests/http/trust_ca_fixture.rs).

use serde_json::{json, Value};

use crate::lab::{lab_with, send, sign_in, ROOT_PASSWORD};
use crate::trust_ca_fixture::{install_cert, mask_keys};

#[tokio::test]
async fn the_cert_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    let asked = install_cert(&lab);
    let checked =
        crate::lab::replay_masked(&lab, |name| name.starts_with("trust_cert_"), mask_keys).await;
    assert_eq!(checked, 40);
    let steps: Vec<String> = asked
        .lock()
        .unwrap()
        .iter()
        .map(|(step, _)| step.clone())
        .collect();
    for step in ["create", "sign", "reissue", "pkcs12", "dump"] {
        assert!(
            steps.iter().any(|asked| asked == step),
            "{step} asked: {steps:?}"
        );
    }
}

async fn post(lab: &crate::lab::Lab, path: &str, body: &Value) -> Value {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        path,
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        &body.to_string(),
    )
    .await;
    serde_json::from_str(&answer.body).unwrap_or(Value::Null)
}

fn cert(fields: Value) -> Value {
    let mut base = json!({
        "refid": "", "action": "internal", "descr": "Lab server", "caref": "", "cert_type": "server_cert",
        "key_type": "prime256v1", "digest": "sha256", "lifetime": "397", "private_key_location": "firewall",
        "country": "NL", "state": "", "city": "", "organization": "", "organizationalunit": "", "email": "",
        "commonname": "server.lab.internal", "ocsp_uri": "", "altnames_dns": "", "altnames_ip": "",
        "altnames_uri": "", "altnames_email": "", "crt_payload": "", "csr_payload": "", "prv_payload": "",
    });
    for (key, value) in fields.as_object().unwrap() {
        base[key] = value.clone();
    }
    json!({ "cert": base })
}

/// The PKCS#12 export's passphrase goes to the helper in its input file, never in its
/// arguments, and the export comes back base64 (that the file opens with that passphrase is
/// checked on the throwaway VM, with the real helper: see the ledger).
#[tokio::test]
async fn a_pkcs12_export_opens_with_its_passphrase() {
    let lab = lab_with(&[]);
    let asked = install_cert(&lab);
    let added = post(
        &lab,
        "/api/trust/cert/add",
        &cert(json!({"descr": "Lab server"})),
    )
    .await;
    let uuid = added["uuid"].as_str().unwrap().to_string();
    let answer = post(
        &lab,
        &format!("/api/trust/cert/generate_file/{uuid}/pkcs12"),
        &json!({"password": "lab-only-pass"}),
    )
    .await;
    assert_eq!(
        answer,
        json!({"status": "ok", "descr": "Lab server", "payload_b64": base64_of("UEtDUzEy")})
    );
    let pkcs12 = asked
        .lock()
        .unwrap()
        .iter()
        .find(|(step, _)| step == "pkcs12")
        .map(|(_, input)| input.clone())
        .unwrap();
    assert_eq!(pkcs12["passphrase"], "lab-only-pass");
    assert_eq!(pkcs12["friendly_name"], "Lab server");
    assert!(lab
        .configd
        .sent()
        .iter()
        .all(|sent| !sent.contains("lab-only-pass")));
}

fn base64_of(payload: &str) -> String {
    // The helper answers the export base64; the action answers it base64 of the bytes.
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .unwrap();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// A signing request made here and signed elsewhere: importing its certificate keeps the key
/// the request was made with.
#[tokio::test]
async fn a_csr_signed_later_keeps_its_key() {
    let lab = lab_with(&[]);
    install_cert(&lab);
    let added = post(
        &lab,
        "/api/trust/cert/add",
        &cert(
            json!({"action": "external", "commonname": "csr.lab.internal", "descr": "Lab request"}),
        ),
    )
    .await;
    let uuid = added["uuid"].as_str().unwrap().to_string();
    let config = |lab: &crate::lab::Lab| {
        ferrowall_model::Document::parse(
            &std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap(),
        )
        .unwrap()
    };
    let stored = |doc: &ferrowall_model::Document, key: &str| {
        doc.root
            .children_named("cert")
            .find(|found| found.attr("uuid") == Some(uuid.as_str()))
            .and_then(|found| found.child(key).map(ferrowall_model::Element::text))
            .unwrap_or_default()
    };
    let before = config(&lab);
    let prv = stored(&before, "prv");
    assert!(!prv.is_empty() && !stored(&before, "csr").is_empty());
    let signed = "-----BEGIN CERTIFICATE-----\nSIGNED\n-----END CERTIFICATE-----\n";
    let answer = post(
        &lab,
        &format!("/api/trust/cert/set/{uuid}"),
        &json!({"cert": {"action": "import_csr", "crt_payload": signed}}),
    )
    .await;
    assert_eq!(answer["result"], "saved", "{answer}");
    let after = config(&lab);
    assert_eq!(stored(&after, "prv"), prv, "the key stays");
    assert!(!stored(&after, "crt").is_empty(), "the certificate is in");
}

/// 26.7.10's `CertificateContainerField::extns()`: an OCSP URI becomes the certificate's
/// `authorityInfoAccess`, beside its alternative names.
#[tokio::test]
async fn an_ocsp_uri_is_the_certificates_authority_info_access() {
    let lab = lab_with(&[]);
    let asked = install_cert(&lab);
    post(
        &lab,
        "/api/trust/cert/add",
        &cert(json!({
            "ocsp_uri": "http://ocsp.lab.internal/",
            "altnames_dns": "server.lab.internal",
        })),
    )
    .await;
    let create = asked
        .lock()
        .unwrap()
        .iter()
        .find(|(step, _)| step == "create")
        .map(|(_, input)| input.clone())
        .unwrap();
    assert_eq!(
        create["extns"],
        json!({
            "subjectAltName": "DNS:server.lab.internal",
            "authorityInfoAccess": "OCSP;URI:http://ocsp.lab.internal/",
        })
    );
}
