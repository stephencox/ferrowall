//! Trust: Revocation (`Trust/Api/CrlController.php`), against the stock API's sequence
//! recorded on the throwaway VM (`trust_crl_`), the Trust helper answering as the real one did
//! there (tests/http/trust_ca_fixture.rs).

use crate::lab::lab_with;
use crate::trust_ca_fixture::{install_crl, mask_keys, FAKE_CERT};

#[tokio::test]
async fn the_crl_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    install_crl(&lab);
    let checked =
        crate::lab::replay_masked(&lab, |name| name.starts_with("trust_crl_"), mask_keys).await;
    assert_eq!(checked, 20);
    let crl_runs = lab
        .configd
        .sent()
        .iter()
        .filter(|sent| sent.contains("system trust crl"))
        .count();
    assert_eq!(crl_runs, 3, "after each save and the delete");
}

/// The certificate revoked goes to the helper's signing with its reason, and the list keeps
/// it as the controller does: its refid, reason and revocation time.
#[tokio::test]
async fn a_revoked_certificate_appears_in_the_ca_crl() {
    let lab = lab_with(&[]);
    let asked = install_crl(&lab);
    crate::lab::replay_masked(
        &lab,
        |name| {
            [
                "trust_crl_add_ca",
                "trust_crl_add_cert_a",
                "trust_crl_add_cert_b",
                "trust_crl_set_internal",
            ]
            .contains(&name)
        },
        mask_keys,
    )
    .await;
    let signing = asked
        .lock()
        .unwrap()
        .iter()
        .filter(|(step, _)| step == "crl")
        .map(|(_, input)| input.clone())
        .next_back()
        .unwrap();
    assert_eq!(signing["revoked"].as_array().unwrap().len(), 1);
    assert_eq!(signing["revoked"][0]["crt"], FAKE_CERT);
    assert_eq!(signing["revoked"][0]["reason"], "1");
    assert_eq!(signing["serial"], "1");
    assert_eq!(signing["lifetime"], "30");
    assert!(
        signing["ca_prv"].as_str().unwrap().contains("PRIVATE KEY"),
        "the CA's key went to the helper's input"
    );
    let doc = ferrowall_model::Document::parse(
        &std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap(),
    )
    .unwrap();
    let crl = doc.root.children_named("crl").next().expect("a list");
    let cert = crl
        .children_named("cert")
        .next()
        .expect("the revoked certificate");
    let field = |name: &str| {
        cert.child(name)
            .map(ferrowall_model::Element::text)
            .unwrap_or_default()
    };
    assert_eq!(field("refid"), "6b3000000bbb1");
    assert_eq!(field("reason"), "1");
    assert!(field("revoke_time")
        .parse::<i64>()
        .is_ok_and(|time| time > 0));
    assert!(crl
        .child("text")
        .is_some_and(|text| !text.text().is_empty()));
}
