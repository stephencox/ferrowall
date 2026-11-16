//! System: Trust: Revocation, after `Trust\Api\CrlController`: one row per
//! authority, `get` (a new or the stored list with the per-reason
//! certificate selections), `set` (internal lists signed with the
//! authority key, or an imported CRL), `del`, `raw_dump` and
//! `get_ocsp_info_data`. PHP signs with phpseclib; here `openssl ca
//! -gencrl` signs from a throwaway index of the revoked serials.

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::trust::{parse_x509, text, uniqid};
use super::trust_store::{self as store, decode_b64, encode_b64, Scratch};
use super::{configd_detached, reply, search_recordset, value_text};
use crate::areas::Request;
use crate::App;

/// `CrlController::$status_codes`.
const STATUS_CODES: [&str; 7] = ["unspecified", "keyCompromise", "cACompromise", "affiliationChanged", "superseded", "cessationOfOperation", "certificateHold"];

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "trust" || request.controller != "crl" {
        return None;
    }
    let caref = request.arg(0).unwrap_or("");
    let post = !request.is_get;
    let value = match request.action {
        "search" => {
            let document = crate::load_config(app).ok();
            search_recordset(request, document.as_ref().map(rows).unwrap_or_default(), None, None)
        }
        "get" => match crate::load_config(app) {
            Ok(document) if request.is_get && !caref.is_empty() => get(&document, caref),
            _ => json!([]),
        },
        "set" => {
            if !post || caref.is_empty() {
                json!({"status": "failed"})
            } else {
                let payload = request.body.and_then(|body| body.get("crl")).and_then(Value::as_object).cloned().unwrap_or_default();
                let result = set(app, caref, &payload);
                if result["status"] == "saved" {
                    configd_detached(app, "system trust crl").await;
                }
                result
            }
        }
        "del" => {
            if !post || caref.is_empty() {
                json!({"status": "failed"})
            } else {
                let result = delete(app, caref);
                if result["status"] == "deleted" {
                    configd_detached(app, "system trust crl").await;
                }
                result
            }
        }
        "raw_dump" | "rawDump" => match crate::load_config(app) {
            Ok(document) if request.is_get && !caref.is_empty() => {
                let text = get(&document, caref)["crl"]["text"].as_str().unwrap_or("").to_string();
                if text.is_empty() { json!([]) } else { store::dump_crl(&text) }
            }
            _ => json!([]),
        },
        "get_ocsp_info_data" | "getOcspInfoData" => match crate::load_config(app) {
            Ok(document) => json!({"payload": ocsp_index(&document, caref, now())}),
            Err(_) => json!({"payload": ""}),
        },
        _ => return None,
    };
    Some(reply(value))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0)
}

/// `searchAction`: every authority, with the description of its CRL.
fn rows(document: &Document) -> Vec<Value> {
    let mut items: Vec<Map<String, Value>> = Vec::new();
    for ca in document.root.children_named("ca") {
        let refid = text(ca, "refid");
        let row = json!({"descr": text(ca, "descr"), "refid": refid});
        match items.iter_mut().find(|item| item["refid"] == refid) {
            Some(item) => *item = row.as_object().cloned().unwrap_or_default(),
            None => items.push(row.as_object().cloned().unwrap_or_default()),
        }
    }
    for crl in document.root.children_named("crl") {
        let caref = text(crl, "caref");
        if let Some(item) = items.iter_mut().find(|item| item["refid"] == caref) {
            item.insert("crl_descr".into(), json!(text(crl, "descr")));
        }
    }
    items.into_iter().map(Value::Object).collect()
}

/// `getAction($caref)`.
fn get(document: &Document, caref: &str) -> Value {
    if !document.root.children_named("ca").any(|ca| text(ca, "refid") == caref) {
        return json!({"caref": "", "descr": ""});
    }
    let mut result = json!({"caref": caref, "descr": "", "serial": "0", "lifetime": "9999"});
    for crl in document.root.children_named("crl").filter(|crl| text(crl, "caref") == caref) {
        result["descr"] = json!(text(crl, "descr"));
        result["serial"] = json!(text(crl, "serial"));
        result["lifetime"] = json!(text(crl, "lifetime"));
    }
    // refid -> (reason code, description), certificates of this authority first.
    let mut certs: Vec<(String, Option<String>, String)> = Vec::new();
    let mut put = |refid: String, code: Option<String>, descr: String| match certs.iter_mut().find(|(known, _, _)| *known == refid) {
        Some(entry) => *entry = (refid, code, descr),
        None => certs.push((refid, code, descr)),
    };
    for cert in document.root.children_named("cert").filter(|cert| text(cert, "caref") == caref) {
        put(text(cert, "refid"), None, text(cert, "descr"));
    }
    let mut method = "internal".to_string();
    for crl in document.root.children_named("crl").filter(|crl| text(crl, "caref") == caref) {
        for cert in crl.children_named("cert") {
            let refid = text(cert, "refid");
            if !refid.is_empty() {
                let reason = text(cert, "reason");
                put(refid, Some(if reason == "-1" { "0".into() } else { reason }), text(cert, "descr"));
            }
        }
        method = text(crl, "crlmethod");
        let stored = text(crl, "text");
        result["text"] = json!(if stored.is_empty() { String::new() } else { decode_b64(&stored) });
    }
    let selected = |on: bool| json!(if on { "1" } else { "0" });
    result["crlmethod"] = json!({
        "internal": {"value": "Internal", "selected": selected(method == "internal")},
        "existing": {"value": "Import existing", "selected": selected(method == "existing")},
    });
    for code in 0..STATUS_CODES.len() {
        let code = code.to_string();
        let options: Map<String, Value> = certs.iter().map(|(refid, reason, descr)| (refid.clone(), json!({"value": descr, "selected": selected(reason.as_deref() == Some(code.as_str()))}))).collect();
        result[format!("revoked_reason_{code}")] = if options.is_empty() { json!([]) } else { Value::Object(options) };
    }
    json!({"crl": result})
}

/// The authority's material for signing, or the validation message PHP gives.
fn signer(document: &Document, caref: &str, at: i64) -> Result<(String, String), String> {
    let ca = document.root.children_named("ca").find(|ca| text(ca, "refid") == caref);
    let crt = ca.map(|ca| text(ca, "crt")).filter(|crt| !crt.is_empty()).map(|crt| decode_b64(&crt));
    let prv = ca.map(|ca| text(ca, "prv")).filter(|prv| !prv.is_empty()).map(|prv| decode_b64(&prv));
    let Some(crt) = crt else { return Err("Certificate does not seem to exist".into()) };
    let Some(prv) = prv else { return Err("Certificate private key missing".into()) };
    let valid = parse_x509(&crt).is_some_and(|parsed| parsed["valid_from"].as_i64().unwrap_or(i64::MAX) <= at && at <= parsed["valid_to"].as_i64().unwrap_or(0));
    if !valid {
        return Err("Cert revocation error: CA certificate invalid: invalid date".into());
    }
    if !store::private_key_ok(&prv) {
        return Err("Cert revocation error: Unable to load CA private key".into());
    }
    Ok((crt, prv))
}

/// `setAction($caref)`.
fn set(app: &App, caref: &str, payload: &Map<String, Value>) -> Value {
    let field = |key: &str| payload.get(key).map(value_text).unwrap_or_default();
    let method = field("crlmethod");
    let descr = field("descr");
    let at = now();
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return json!({"status": "failed"}) };
    let mut validations = Map::new();
    if method != "internal" && method != "existing" {
        validations.insert("crl.crlmethod".into(), json!(format!("Invalid method {method}")));
    }
    if descr.is_empty() || descr.len() > 255 || descr.contains('\n') {
        validations.insert("crl.descr".into(), json!("Description should be a string between 1 and 255 characters."));
    }
    let mut authority = None;
    if method == "existing" {
        if !crl_ok(&field("text")) {
            validations.insert("crl.text".into(), json!("Invalid CRL provided."));
        }
    } else {
        match signer(&document, caref, at) {
            Ok(pair) => authority = Some(pair),
            Err(message) => {
                validations.insert("crl.caref".into(), json!(message));
            }
        }
    }
    if !validations.is_empty() {
        return json!({"status": "failed", "validations": validations});
    }
    // refid -> reason, later reasons winning (PHP loops 0..=7).
    let mut revoked: Vec<(String, String)> = Vec::new();
    if method == "internal" {
        for code in 0..=STATUS_CODES.len() {
            for refid in field(&format!("revoked_reason_{code}")).split(',').filter(|refid| !refid.is_empty()) {
                revoked.retain(|(known, _)| known != refid);
                revoked.push((refid.to_string(), code.to_string()));
            }
        }
    }
    // Keep the first CRL of this authority, drop duplicates.
    let mut seen = false;
    document.root.retain_elements(|element| {
        if element.name != "crl" || text(element, "caref") != caref {
            return true;
        }
        let keep = !seen;
        seen = true;
        keep
    });
    let fresh_refid = uniqid();
    if !seen {
        let mut crl = Element::new("crl");
        crl.child_mut("refid").set_text(&fresh_refid);
        insert_after_last(&mut document.root, "crl", crl);
    }
    let certs: Vec<(String, String, String, String, String)> = document.root.children_named("cert").map(|cert| (text(cert, "refid"), text(cert, "descr"), text(cert, "caref"), text(cert, "crt"), text(cert, "prv"))).collect();
    let found = if seen { document.root.child_where_mut("crl", |crl| text(crl, "caref") == caref) } else { document.root.child_where_mut("crl", |crl| text(crl, "refid") == fresh_refid) };
    let Some(crl) = found else {
        return json!({"status": "failed"});
    };
    if method == "existing" {
        crl.child_mut("text").set_text(&encode_b64(field("text").as_bytes()));
    }
    crl.child_mut("caref").set_text(caref);
    crl.child_mut("lifetime").set_text(&field("lifetime"));
    crl.child_mut("descr").set_text(&descr);
    let posted_serial = field("serial");
    let serial = if posted_serial.is_empty() || posted_serial == "0" { text(crl, "serial") } else { posted_serial };
    let serial = php_int(&serial) + 1;
    crl.child_mut("serial").set_text(&serial.to_string());
    crl.child_mut("crlmethod").set_text(&method);
    // Revoked entries: keep (with the new reason) or drop the stored ones, add the new ones.
    crl.retain_elements(|element| element.name != "cert" || revoked.iter().any(|(refid, _)| *refid == text(element, "refid")));
    let mut listed: Vec<(String, String)> = Vec::new();
    for (refid, reason) in &revoked {
        if let Some(cert) = crl.child_where_mut("cert", |cert| text(cert, "refid") == *refid) {
            cert.child_mut("reason").set_text(reason);
            listed.push((text(cert, "crt"), reason.clone()));
        }
    }
    let present: Vec<String> = crl.children_named("cert").map(|cert| text(cert, "refid")).collect();
    for (refid, descr, cert_caref, crt, prv) in &certs {
        let Some((_, reason)) = revoked.iter().find(|(wanted, _)| wanted == refid).filter(|_| !present.contains(refid)) else { continue };
        let entry = crl.append_element("cert");
        for (name, value) in [("refid", refid.as_str()), ("descr", descr), ("caref", cert_caref), ("crt", crt), ("prv", prv)] {
            entry.child_mut(name).set_text(value);
        }
        entry.child_mut("revoke_time").set_text(&at.to_string());
        entry.child_mut("reason").set_text(reason);
        listed.push((crt.clone(), reason.clone()));
    }
    if let Some((ca_crt, ca_prv)) = authority {
        let lifetime = php_int(&field("lifetime"));
        match sign_crl(&ca_crt, &ca_prv, &listed, serial, lifetime, at) {
            Ok(pem) => crl.child_mut("text").set_text(&encode_b64(format!("{pem}\n").as_bytes())),
            Err(message) => return json!({"status": "failed", "validations": {"crl.caref": format!("Cert revocation error: CRL signature invalid {message}")}}),
        }
    }
    if crate::store_config(app, &document).is_err() {
        return json!({"status": "failed"});
    }
    json!({"status": "saved"})
}

/// Insert `element` after the last `name` child (`//opnsense/crl[last()]`),
/// else append it, as the controller places a new list.
fn insert_after_last(parent: &mut Element, name: &str, element: Element) {
    let mut wrapper = Element::new("wrapper");
    *wrapper.append_element(name) = element;
    let Some(node) = wrapper.children.pop() else { return };
    let mut last = None;
    for (index, child) in parent.children.iter().enumerate() {
        // The node type is private to opn_model; look at it through a probe element.
        let mut probe = Element::new("probe");
        probe.children.push(child.clone());
        if probe.child(name).is_some() {
            last = Some(index);
        }
    }
    match last {
        Some(index) => parent.children.insert(index + 1, node),
        None => parent.children.push(node),
    }
}

/// PHP's `(int)` of a numeric prefix.
fn php_int(value: &str) -> i64 {
    let trimmed = value.trim();
    let digits: String = trimmed.chars().enumerate().take_while(|(index, ch)| ch.is_ascii_digit() || (*index == 0 && *ch == '-')).map(|(_, ch)| ch).collect();
    digits.parse().unwrap_or(0)
}

/// `X509::loadCRL`: openssl reads it as a CRL.
fn crl_ok(text: &str) -> bool {
    Scratch::new().is_ok_and(|scratch| text.contains("BEGIN X509 CRL") && store::exec(&["crl", "-noout"], text.as_bytes(), scratch.dir()).ok())
}

/// `X509::signCRL`: the revoked serials with their reason, CRL number
/// `serial`, next update `lifetime` days on (or 9999-12-31 from 2050 on).
fn sign_crl(ca_crt: &str, ca_prv: &str, revoked: &[(String, String)], serial: i64, lifetime: i64, at: i64) -> Result<String, String> {
    let scratch = Scratch::new()?;
    let stamp = asn1_time(at, false);
    let mut index = String::new();
    for (crt_b64, reason) in revoked {
        let Some(parsed) = parse_x509(&decode_b64(crt_b64)) else { continue };
        let Some(number) = parsed.get("serialNumber").and_then(Value::as_str).filter(|number| !number.is_empty()) else { continue };
        let expires = asn1_time(parsed["valid_to"].as_i64().unwrap_or(at), false);
        let code = reason.parse::<usize>().ok().and_then(|code| STATUS_CODES.get(code)).copied().unwrap_or("unspecified");
        let reason = match code {
            "cACompromise" => "CACompromise".to_string(),
            "certificateHold" => "certificateHold,holdInstructionNone".to_string(),
            other => other.to_string(),
        };
        index.push_str(&format!("R\t{expires}\t{stamp},{reason}\t{number}\tunknown\t/CN={number}\n"));
    }
    scratch.file("index.txt", index.as_bytes())?;
    let mut number = format!("{serial:X}");
    if number.len() % 2 == 1 {
        number.insert(0, '0');
    }
    scratch.file("crlnumber", format!("{number}\n").as_bytes())?;
    let config = format!(
        "[ ca ]\ndefault_ca = CA_default\n[ CA_default ]\ndatabase = {}\ncrlnumber = {}\ndefault_md = sha256\nunique_subject = no\ncrl_extensions = crl_ext\n[ crl_ext ]\nauthorityKeyIdentifier = keyid:always\n",
        scratch.arg("index.txt"),
        scratch.arg("crlnumber")
    );
    let config = scratch.file("ca.cnf", config.as_bytes())?;
    let (key, cert, out) = (scratch.file("ca.key", ca_prv.as_bytes())?, scratch.file("ca.crt", ca_crt.as_bytes())?, scratch.arg("crl.pem"));
    let next = at + lifetime * 86400;
    let mut args = vec!["ca".to_string(), "-gencrl".into(), "-batch".into(), "-config".into(), config, "-keyfile".into(), key, "-cert".into(), cert, "-out".into(), out];
    if year_of(next) < 2050 {
        args.extend(["-crl_nextupdate".into(), asn1_time(next, false)]);
    } else {
        args.extend(["-crl_nextupdate".into(), "99991231235959Z".into()]);
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let run = store::exec(&refs, b"", scratch.dir());
    if !run.ok() {
        return Err(run.error());
    }
    Ok(scratch.read("crl.pem")?.trim_end().to_string())
}

/// Days since 1970-01-01 to (year, month, day).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

fn year_of(at: i64) -> i64 {
    civil(at.div_euclid(86400)).0
}

/// `YYMMDDHHMMSSZ` (UTCTime, before 2050) or `YYYYMMDDHHMMSSZ`; `short`
/// always uses two year digits (`date("ymdHis")`).
fn asn1_time(at: i64, short: bool) -> String {
    let (year, month, day) = civil(at.div_euclid(86400));
    let seconds = at.rem_euclid(86400);
    let clock = format!("{month:02}{day:02}{:02}{:02}{:02}Z", seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if short || year < 2050 { format!("{:02}{clock}", year.rem_euclid(100)) } else { format!("{year:04}{clock}") }
}

/// `delAction($caref)`.
fn delete(app: &App, caref: &str) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return json!({"status": "failed"}) };
    let before = document.root.children_named("crl").count();
    document.root.retain_elements(|element| element.name != "crl" || text(element, "caref") != caref);
    if document.root.children_named("crl").count() == before {
        return json!({"status": "not found"});
    }
    if crate::store_config(app, &document).is_err() {
        return json!({"status": "failed"});
    }
    json!({"status": "deleted"})
}

/// `getOcspInfoDataAction`: an openssl CA `index.txt` for the authority's certificates.
fn ocsp_index(document: &Document, caref: &str, at: i64) -> String {
    let mut revoked: Vec<(String, String)> = Vec::new();
    for crl in document.root.children_named("crl").filter(|crl| text(crl, "caref") == caref) {
        for cert in crl.children_named("cert") {
            let time = text(cert, "revoke_time");
            if !time.is_empty() {
                revoked.push((text(cert, "refid"), asn1_time(time.trim().parse().unwrap_or(0), true)));
            }
        }
    }
    let mut out = String::new();
    for cert in document.root.children_named("cert").filter(|cert| text(cert, "caref") == caref) {
        let refid = text(cert, "refid");
        let parsed = parse_x509(&decode_b64(&text(cert, "crt"))).unwrap_or_default();
        let valid_to = parsed.get("valid_to").and_then(Value::as_i64);
        let rev_date = revoked.iter().rev().find(|(known, _)| *known == refid).map(|(_, date)| date.clone()).unwrap_or_default();
        let status = if !rev_date.is_empty() {
            "R"
        } else if valid_to.is_none_or(|valid_to| valid_to < at) {
            "E"
        } else {
            "V"
        };
        let expires = valid_to.map(|valid_to| asn1_time(valid_to, false)).unwrap_or_default();
        let serial = parsed.get("serialNumber").map(value_text).unwrap_or_default();
        let name = parsed.get("name").map(value_text).unwrap_or_default();
        out.push_str(&format!("{status}\t{expires}\t{rev_date}\t{serial}\tunknown\t{name}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::trust::epoch;
    use super::*;
    use crate::tests::send;

    #[test]
    fn asn1_times_match_openssl() {
        assert_eq!(asn1_time(epoch("Nov 15 06:38:25 2026 GMT"), false), "261115063825Z");
        assert_eq!(asn1_time(epoch("Jan  1 00:00:00 2051 GMT"), false), "20510101000000Z");
        assert_eq!(asn1_time(epoch("Jan  1 00:00:00 2051 GMT"), true), "510101000000Z");
        assert_eq!(year_of(epoch("Dec 31 23:59:59 2049 GMT")), 2049);
        assert_eq!(php_int("12abc"), 12);
        assert_eq!(php_int(""), 0);
    }

    fn pem_b64(pem: &str) -> String {
        encode_b64(pem.as_bytes())
    }

    /// An authority and two certificates it signed, as config.xml stores them.
    fn fixture() -> (String, String, String) {
        use super::super::trust_store::{create_cert, Authority, Options};
        let opts = |section| Options { key_type: "2048", lifetime: "30", digest: "sha256", section, extns: &[] };
        let ca = create_cert(&opts("v3_ca"), &[("CN".into(), "lab-ca".into())], Some(None)).unwrap();
        let auth = |serial| Authority { crt: ca.crt.clone(), prv: ca.prv.clone(), serial };
        let one = create_cert(&opts("usr_cert"), &[("CN".into(), "one".into())], Some(Some(&auth(10)))).unwrap();
        let two = create_cert(&opts("usr_cert"), &[("CN".into(), "two".into())], Some(Some(&auth(11)))).unwrap();
        let xml = format!(
            "<?xml version=\"1.0\"?>\n<opnsense><system><hostname>fw</hostname></system><ca uuid=\"c0000000-0000-4000-8000-000000000001\"><refid>aaaaaaaaaaaa1</refid><descr>lab-ca</descr><crt>{}</crt><prv>{}</prv><serial>11</serial></ca><ca uuid=\"c0000000-0000-4000-8000-000000000002\"><refid>aaaaaaaaaaaa2</refid><descr>nokey</descr><crt>{}</crt></ca><cert uuid=\"d0000000-0000-4000-8000-000000000001\"><refid>bbbbbbbbbbbb1</refid><descr>one</descr><caref>aaaaaaaaaaaa1</caref><crt>{}</crt><prv>{}</prv></cert><cert uuid=\"d0000000-0000-4000-8000-000000000002\"><refid>bbbbbbbbbbbb2</refid><descr>two</descr><caref>aaaaaaaaaaaa1</caref><crt>{}</crt></cert><marker>keep-me</marker></opnsense>\n",
            pem_b64(&ca.crt), pem_b64(&ca.prv), pem_b64(&ca.crt), pem_b64(&one.crt), pem_b64(&one.prv), pem_b64(&two.crt)
        );
        (xml, one.crt, two.crt)
    }

    #[tokio::test]
    async fn revocation_lists_follow_the_crl_controller() {
        let (xml, _, _) = fixture();
        let (socket, seen, handle) = crate::tests::fake_configd(|_| "OK\n", 3);
        let (app, dir) = super::super::testing::app_with(&xml, socket);
        let config = || std::fs::read_to_string(dir.join("config.xml")).unwrap();

        let search = send(&app, "POST", "/api/trust/crl/search", "{}").await;
        assert_eq!(search["total"], 2, "{search}");
        assert_eq!(search["rows"][0], json!({"descr": "lab-ca", "refid": "aaaaaaaaaaaa1"}));

        let fresh = send(&app, "GET", "/api/trust/crl/get/aaaaaaaaaaaa1", "").await;
        let crl = &fresh["crl"];
        assert_eq!((crl["caref"].clone(), crl["descr"].clone(), crl["serial"].clone(), crl["lifetime"].clone()), (json!("aaaaaaaaaaaa1"), json!(""), json!("0"), json!("9999")), "{fresh}");
        assert_eq!(crl["crlmethod"]["internal"], json!({"value": "Internal", "selected": "1"}));
        assert_eq!(crl["revoked_reason_0"]["bbbbbbbbbbbb1"], json!({"value": "one", "selected": "0"}));
        assert!(crl.get("text").is_none());
        assert_eq!(send(&app, "GET", "/api/trust/crl/get/nope", "").await, json!({"caref": "", "descr": ""}));

        // Validation: method, description, and an authority without a key.
        let bad = send(&app, "POST", "/api/trust/crl/set/aaaaaaaaaaaa2", r#"{"crl":{"crlmethod":"nope","descr":""}}"#).await;
        assert_eq!(bad["status"], "failed");
        assert_eq!(bad["validations"]["crl.crlmethod"], "Invalid method nope");
        assert_eq!(bad["validations"]["crl.descr"], "Description should be a string between 1 and 255 characters.");
        assert_eq!(bad["validations"]["crl.caref"], "Certificate private key missing");
        let missing = send(&app, "POST", "/api/trust/crl/set/zzz", r#"{"crl":{"crlmethod":"internal","descr":"x"}}"#).await;
        assert_eq!(missing["validations"]["crl.caref"], "Certificate does not seem to exist");
        let forged = send(&app, "POST", "/api/trust/crl/set/aaaaaaaaaaaa1", r#"{"crl":{"crlmethod":"existing","descr":"x","text":"not a crl"}}"#).await;
        assert_eq!(forged["validations"]["crl.text"], "Invalid CRL provided.");
        assert!(!config().contains("<crl>"));

        // Internal: revoke one (key compromise) and two (hold); serial counts on.
        let signed = send(&app, "POST", "/api/trust/crl/set/aaaaaaaaaaaa1", r#"{"crl":{"crlmethod":"internal","descr":"lab crl","serial":"","lifetime":"30","revoked_reason_1":"bbbbbbbbbbbb1","revoked_reason_6":"bbbbbbbbbbbb2"}}"#).await;
        assert_eq!(signed, json!({"status": "saved"}));
        let stored = Document::load_file(dir.join("config.xml")).unwrap();
        let crl = stored.root.child("crl").unwrap();
        assert_eq!(text(crl, "serial"), "1");
        assert_eq!(text(crl, "crlmethod"), "internal");
        assert_eq!(crl.children_named("cert").count(), 2);
        assert!(stored.root.child("marker").is_some());
        let dump = send(&app, "GET", "/api/trust/crl/raw_dump/aaaaaaaaaaaa1", "").await;
        let out = dump["stdout"].as_str().unwrap();
        assert!(out.contains("Serial Number: 0A") && out.contains("Key Compromise") && out.contains("Serial Number: 0B") && out.contains("Certificate Hold"), "{out}");
        assert!(out.contains("CRL Number: \n            1") || out.contains("X509v3 CRL Number"), "{out}");
        let again = send(&app, "GET", "/api/trust/crl/get/aaaaaaaaaaaa1", "").await;
        assert_eq!(again["crl"]["revoked_reason_1"]["bbbbbbbbbbbb1"]["selected"], "1", "{again}");
        assert_eq!(again["crl"]["revoked_reason_6"]["bbbbbbbbbbbb2"]["selected"], "1");
        assert_eq!(again["crl"]["descr"], "lab crl");
        assert!(again["crl"]["text"].as_str().unwrap().starts_with("-----BEGIN X509 CRL-----"));
        let rows = send(&app, "POST", "/api/trust/crl/search", "{}").await;
        assert_eq!(rows["rows"][0]["crl_descr"], "lab crl", "{rows}");
        let index = send(&app, "GET", "/api/trust/crl/get_ocsp_info_data/aaaaaaaaaaaa1", "").await;
        let lines: Vec<&str> = index["payload"].as_str().unwrap().lines().collect();
        assert_eq!(lines.len(), 2, "{index}");
        assert!(lines[0].starts_with("R\t") && lines[0].contains("\t0A\tunknown\t/CN=one"), "{index}");

        // Un-revoke two; one moves to "superseded"; posted serial 5 gives 6.
        let changed = send(&app, "POST", "/api/trust/crl/set/aaaaaaaaaaaa1", r#"{"crl":{"crlmethod":"internal","descr":"lab crl","serial":"5","lifetime":"9999","revoked_reason_4":"bbbbbbbbbbbb1"}}"#).await;
        assert_eq!(changed["status"], "saved");
        let stored = Document::load_file(dir.join("config.xml")).unwrap();
        let crl = stored.root.child("crl").unwrap();
        assert_eq!(text(crl, "serial"), "6");
        let kept: Vec<String> = crl.children_named("cert").map(|cert| format!("{}:{}", text(cert, "refid"), text(cert, "reason"))).collect();
        assert_eq!(kept, ["bbbbbbbbbbbb1:4"]);
        let dump = send(&app, "GET", "/api/trust/crl/raw_dump/aaaaaaaaaaaa1", "").await;
        let out = dump["stdout"].as_str().unwrap();
        assert!(out.contains("Next Update: Dec 31 23:59:59 9999 GMT") && out.contains("Superseded") && !out.contains("Serial Number: 0B"), "{out}");

        // Import an existing CRL (the one just made) on the other authority.
        let existing = again["crl"]["text"].as_str().unwrap().to_string();
        let imported = send(&app, "POST", "/api/trust/crl/set/aaaaaaaaaaaa2", &json!({"crl": {"crlmethod": "existing", "descr": "imported", "text": existing}}).to_string()).await;
        assert_eq!(imported["status"], "saved", "{imported}");
        let stored = Document::load_file(dir.join("config.xml")).unwrap();
        let crls: Vec<&Element> = stored.root.children_named("crl").collect();
        assert_eq!(crls.len(), 2);
        assert_eq!(text(crls[1], "crlmethod"), "existing");
        assert_eq!(decode_b64(&text(crls[1], "text")), existing);

        assert_eq!(send(&app, "POST", "/api/trust/crl/del/aaaaaaaaaaaa2", "{}").await, json!({"status": "deleted"}));
        assert_eq!(send(&app, "POST", "/api/trust/crl/del/aaaaaaaaaaaa2", "{}").await, json!({"status": "not found"}));
        assert_eq!(send(&app, "GET", "/api/trust/crl/del/aaaaaaaaaaaa1", "").await, json!({"status": "failed"}));
        handle.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["&system trust crl", "&system trust crl", "&system trust crl"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
