//! Password checks and the authenticators, against auth.php's recording on OPNsense 26.7:
//! password_verify() over hashes PHP made in each format, Auth\Local and Auth\API for users
//! added to the config, and the hashes User::generatePasswordHash() makes.

use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ferrowall_api::auth::authentication_factory::{AuthenticationFactory, Service};
use ferrowall_api::auth::{api, local, padded, password};
use ferrowall_model::Document;
use serde_json::Value;

fn golden(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/goldens")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn assert_verify_matches_php(formats: &[&str]) {
    let cases = golden("auth.cases.json");
    let recorded = golden("auth.php.json");
    let mut checked = 0;
    for (case, php) in cases["verify"]
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded["verify"].as_array().unwrap())
    {
        let format = case["format"].as_str().unwrap();
        if !formats.contains(&format) {
            continue;
        }
        let hash = php["hash"].as_str().unwrap();
        for (attempt, expected) in case["try"]
            .as_array()
            .unwrap()
            .iter()
            .zip(php["results"].as_array().unwrap())
        {
            let attempt = attempt.as_str().unwrap();
            assert_eq!(
                password::verify(attempt, hash),
                expected.as_bool().unwrap(),
                "{format} {attempt:?}"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, formats.len());
}

#[test]
fn verify_matches_php_for_bcrypt() {
    assert_verify_matches_php(&["bcrypt10", "bcrypt11", "bcrypt2a", "bcrypt2b"]);
}

#[test]
fn verify_matches_php_for_sha512() {
    assert_verify_matches_php(&["sha512_empty_salt", "sha512", "sha512_rounds"]);
}

#[test]
fn verify_matches_php_for_sha256_and_md5() {
    assert_verify_matches_php(&["sha256", "md5"]);
}

#[test]
fn verify_matches_php_for_argon2() {
    assert_verify_matches_php(&["argon2id", "argon2i"]);
}

#[test]
fn verify_matches_php_for_malformed() {
    assert_verify_matches_php(&["truncated", "empty", "plain"]);
}

/// The lab config with the recorder's test users, their expiry rebuilt from today's date and
/// their secrets hashed the way the recorder hashed them.
fn config_with_users() -> Document {
    let cases = golden("auth.cases.json");
    let mut users = String::new();
    for (index, user) in cases["users"].as_array().unwrap().iter().enumerate() {
        let name = user["name"].as_str().unwrap();
        let hash = password::hash(user["password"].as_str().unwrap(), false);
        users.push_str(&format!(
            "<user><name>{name}</name><uid>{}</uid><scope>user</scope><password>{hash}</password>",
            3000 + index
        ));
        if user["disabled"] == Value::Bool(true) {
            users.push_str("<disabled>1</disabled>");
        }
        if let Some(days) = user["expires_days"].as_i64() {
            let date = jiff::Zoned::now()
                .date()
                .checked_add(jiff::Span::new().days(days))
                .unwrap();
            users.push_str(&format!("<expires>{}</expires>", date.strftime("%m/%d/%Y")));
        } else if let Some(expires) = user["expires"].as_str() {
            users.push_str(&format!("<expires>{expires}</expires>"));
        }
        if let Some(key) = user.get("apikey") {
            let secret = sha512_empty_salt(key["secret"].as_str().unwrap());
            let key = key["key"].as_str().unwrap();
            if user["legacy_apikey"] == Value::Bool(true) {
                users.push_str(&format!(
                    "<apikeys><item><key>{key}</key><secret>{secret}</secret></item></apikeys>"
                ));
            } else {
                let after = user["stored_after"].as_str().unwrap_or_default();
                users.push_str(&format!("<apikeys>{key}|{secret}{after}</apikeys>"));
            }
        }
        users.push_str("</user>");
    }
    Document::parse(&format!("<opnsense><system>{users}</system></opnsense>")).unwrap()
}

/// `crypt($secret, '$6$')`, the form ApiKeyField stores.
fn sha512_empty_salt(secret: &str) -> String {
    password::sha_crypt(secret, "$6$").unwrap()
}

#[test]
fn local_authentication_matches_php() {
    let doc = config_with_users();
    let cases = golden("auth.cases.json");
    let recorded = golden("auth.php.json");
    for (case, expected) in cases["local"]
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded["local"].as_array().unwrap())
    {
        let (user, password) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        assert_eq!(
            local::authenticate(&doc, user, password).is_some(),
            expected.as_bool().unwrap(),
            "{user} {password:?}"
        );
    }
}

#[test]
fn api_keys_authenticate_in_both_storage_forms() {
    let doc = config_with_users();
    let cases = golden("auth.cases.json");
    let recorded = golden("auth.php.json");
    for (case, expected) in cases["api"]
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded["api"].as_array().unwrap())
    {
        let (key, secret) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        let user = api::authenticate(&doc, key, secret);
        assert_eq!(
            user.is_some(),
            expected.as_bool().unwrap(),
            "{key} {secret:?}"
        );
    }
    assert_eq!(
        api::authenticate(&doc, "KEYTWO", "SECRETTWO").unwrap().name,
        "t_key_legacy"
    );
}

#[test]
fn new_hashes_use_argon2id_with_php_defaults_and_verify() {
    let php = golden("auth.php.json")["made"]["default"]
        .as_str()
        .unwrap()
        .to_string();
    let hash = password::hash("made-by-ferrowall", false);
    // password_hash($password, PASSWORD_ARGON2ID): 64 MiB, 4 passes, one lane, a 16-byte
    // salt and a 32-byte hash, unpadded base64.
    assert!(
        hash.starts_with("$argon2id$v=19$m=65536,t=4,p=1$"),
        "{hash}"
    );
    assert_eq!(hash.len(), php.len());
    assert!(password::verify("made-by-ferrowall", &hash));
    assert!(!password::verify("made-by-php", &hash));
    assert!(password::verify("made-by-php", &php));
}

#[test]
fn compliance_mode_hashes_with_sha512_crypt() {
    let hash = password::hash("made-by-ferrowall", true);
    let php = golden("auth.php.json")["made"]["sha512"]
        .as_str()
        .unwrap()
        .to_string();
    // $6$<16-character salt>$<86 characters>, as openssl passwd -6 writes it.
    let shape = |hash: &str| hash.split('$').map(str::len).collect::<Vec<_>>();
    assert_eq!(shape(&hash), shape(&php), "{hash}");
    assert!(password::verify("made-by-ferrowall", &hash));
    assert!(password::verify("made-by-php", &php));
}

fn log_socket(dir: &std::path::Path) -> (PathBuf, UnixDatagram) {
    let path = dir.join("log");
    let receiver = UnixDatagram::bind(&path).unwrap();
    receiver
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    (path, receiver)
}

fn next_line(receiver: &UnixDatagram) -> String {
    let mut buffer = [0u8; 2048];
    let length = receiver.recv(&mut buffer).unwrap();
    String::from_utf8_lossy(&buffer[..length]).into_owned()
}

#[tokio::test]
async fn authmode_tries_servers_in_order_and_logs_like_php() {
    let dir = tempfile::tempdir().unwrap();
    let (log, lines) = log_socket(dir.path());
    let hash = password::hash("pw", false);
    let doc = Arc::new(
        Document::parse(&format!(
            "<opnsense><system><webgui><authmode>Guest Vouchers,Local Database</authmode></webgui>\
             <authserver><type>voucher</type><name>Guest Vouchers</name></authserver>\
             <user><name>alice</name><uid>2000</uid><password>{hash}</password></user></system></opnsense>"
        ))
        .unwrap(),
    );
    let factory = AuthenticationFactory::new().with_log(&log);
    let user = factory
        .authenticate(Arc::clone(&doc), Service::WebGui, "alice", "pw", None, None)
        .await;
    assert_eq!(user.unwrap().name, "alice");
    let unavailable = next_line(&lines);
    assert!(unavailable.contains(" audit "), "{unavailable}");
    assert!(
        unavailable.ends_with(
            "authentication server Guest Vouchers (voucher) is not available in ferrowall"
        ),
        "{unavailable}"
    );
    let success = next_line(&lines);
    assert!(success.starts_with("<37>1 "), "{success}");
    assert!(
        success.ends_with(" - - user alice authenticated successfully for WebGui [using OPNsense\\Auth\\Services\\WebGui + OPNsense\\Auth\\Local] at -"),
        "{success}"
    );

    let started = Instant::now();
    assert!(factory
        .authenticate(doc, Service::WebGui, "alice", "wrong", None, None)
        .await
        .is_none());
    assert!(started.elapsed() >= Duration::from_secs(2));
    let _ = next_line(&lines); // the unavailable server again
    let failed = next_line(&lines);
    assert!(failed.starts_with("<39>1 "), "{failed}");
    assert!(failed.ends_with(" - - user alice failed authentication for WebGui on OPNsense\\Auth\\Services\\WebGui via OPNsense\\Auth\\Local at -"), "{failed}");
    let warning = next_line(&lines);
    assert!(warning.starts_with("<36>1 "), "{warning}");
    assert!(
        warning.ends_with(" - - user alice could not authenticate for WebGui. [using OPNsense\\Auth\\Services\\WebGui + OPNsense\\Auth\\Local] at -"),
        "{warning}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_authentication_is_padded_without_blocking() {
    let started = Instant::now();
    let attempts: Vec<_> = (0..10)
        .map(|_| tokio::spawn(async move { padded::<()>(Instant::now(), None).await }))
        .collect();
    for attempt in attempts {
        assert!(attempt.await.unwrap().is_none());
    }
    let took = started.elapsed();
    assert!(
        took >= Duration::from_secs(2) && took < Duration::from_millis(2500),
        "{took:?}"
    );
    let quick = Instant::now();
    assert_eq!(padded(Instant::now(), Some(1)).await, Some(1));
    assert!(quick.elapsed() < Duration::from_millis(50));
}

#[tokio::test]
async fn authentication_attempts_are_limited_like_phps_workers() {
    // In PHP a failed login holds a worker for its two seconds, so guesses are bounded by the
    // worker pool; ferrowall runs at most 16 attempts at once, so 32 failures take two rounds.
    let dir = tempfile::tempdir().unwrap();
    let factory = Arc::new(AuthenticationFactory::new().with_log(dir.path().join("log")));
    let doc = Arc::new(Document::parse("<opnsense><system/></opnsense>").unwrap());
    let started = Instant::now();
    let attempts: Vec<_> = (0..32)
        .map(|_| {
            let (factory, doc) = (Arc::clone(&factory), Arc::clone(&doc));
            tokio::spawn(async move {
                factory
                    .authenticate(doc, Service::WebGui, "nobody", "guess", None, None)
                    .await
            })
        })
        .collect();
    for attempt in attempts {
        assert!(attempt.await.unwrap().is_none());
    }
    let took = started.elapsed();
    assert!(
        took >= Duration::from_secs(4) && took < Duration::from_millis(4800),
        "{took:?}"
    );
}
