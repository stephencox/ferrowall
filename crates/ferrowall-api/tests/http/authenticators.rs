//! The LDAP, RADIUS and TOTP authenticators behind the login, against servers scripted in
//! the test: a RADIUS responder that checks PAP and MS-CHAPv2 as FreeRADIUS does, and an LDAP
//! server that replays exchanges recorded from the lab's OpenLDAP (`tests/lab`).
use std::net::UdpSocket;
use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ferrowall_api::auth::authentication_factory::{AuthenticationFactory, Service, System};
use ferrowall_api::auth::{mschap, password, radius::hmac_md5};
use ferrowall_api::backend::Configd;
use ferrowall_model::{Config, Document};
use md5::{Digest, Md5};

use crate::ldap_wire;

const SECRET: &[u8] = b"labsecret";

/// The RADIUS users the responder knows, and their passwords.
const USERS: [(&str, &str); 2] = [("rita", "ritapass"), ("ralph", "ralphpass")];

fn attributes(data: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at + 2 <= data.len() {
        let length = usize::from(data[at + 1]);
        found.push((data[at], data[at + 2..at + length].to_vec()));
        at += length;
    }
    found
}

/// The password from a PAP User-Password (RFC 2865, 5.2).
fn unhide(hidden: &[u8], authenticator: &[u8]) -> String {
    let mut previous = authenticator.to_vec();
    let mut out = Vec::new();
    for block in hidden.chunks(16) {
        let mask = Md5::digest([SECRET, &previous].concat());
        out.extend(block.iter().zip(mask.iter()).map(|(a, b)| a ^ b));
        previous = block.to_vec();
    }
    String::from_utf8_lossy(&out)
        .trim_end_matches('\0')
        .to_string()
}

/// Whether the request's password checks out, by PAP or by MS-CHAPv2 (vendor 311, 11 and 25).
fn verified(request: &[u8]) -> bool {
    let found = attributes(&request[20..]);
    let get = |kind: u8| {
        found
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, v)| v.clone())
    };
    let Some(user) = get(1).map(|name| String::from_utf8_lossy(&name).into_owned()) else {
        return false;
    };
    let Some((_, password)) = USERS.iter().find(|(name, _)| *name == user) else {
        return false;
    };
    if let Some(hidden) = get(2) {
        return unhide(&hidden, &request[4..20]) == *password;
    }
    let vendor = |kind: u8| {
        found
            .iter()
            .filter(|(k, _)| *k == 26)
            .find(|(_, v)| v[..4] == 311u32.to_be_bytes() && v[4] == kind)
            .map(|(_, v)| v[6..].to_vec())
    };
    let (Some(challenge), Some(response)) = (vendor(11), vendor(25)) else {
        return false;
    };
    let peer = &response[2..18];
    response[26..50] == mschap::nt_response(&challenge, peer, &user, password)
}

/// A RADIUS server on a free port: Access-Accept (with Class `cn=admins` and a
/// Session-Timeout, as the auth lab's server answers rita) or Access-Reject, each signed with
/// a Message-Authenticator first, as FreeRADIUS 3.2 answers.
pub(crate) fn responder() -> u16 {
    serve_radius(false)
}

/// `responder()`, its Access-Accept with an Idle-Timeout (attribute 28) as well.
fn responder_with_idle_timeout() -> u16 {
    serve_radius(true)
}

fn serve_radius(idle_timeout: bool) -> u16 {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        while let Ok((length, from)) = socket.recv_from(&mut buffer) {
            let request = &buffer[..length];
            let accepted = verified(request);
            let mut reply = vec![if accepted { 2 } else { 3 }, request[1], 0, 0];
            reply.extend_from_slice(&request[4..20]);
            reply.extend_from_slice(&[80, 18]);
            reply.extend_from_slice(&[0; 16]);
            if accepted {
                reply.extend_from_slice(&[25, 11]);
                reply.extend_from_slice(b"cn=admins");
                reply.extend_from_slice(&[27, 6]);
                reply.extend_from_slice(&3600u32.to_be_bytes());
                if idle_timeout {
                    reply.extend_from_slice(&[28, 6]);
                    reply.extend_from_slice(&600u32.to_be_bytes());
                }
            }
            let total = u16::try_from(reply.len()).unwrap();
            reply[2..4].copy_from_slice(&total.to_be_bytes());
            let signature = hmac_md5(SECRET, &reply);
            reply[22..38].copy_from_slice(&signature);
            let authenticator = Md5::digest([&reply[..], SECRET].concat());
            reply[4..20].copy_from_slice(&authenticator);
            socket.send_to(&reply, from).unwrap();
        }
    });
    port
}

fn radius(name: &str, port: u16, protocol: &str, timeout: u64) -> String {
    format!(
        "<authserver><refid>rad{port}</refid><type>radius</type><name>{name}</name>\
         <host>127.0.0.1</host><radius_auth_port>{port}</radius_auth_port>\
         <radius_secret>labsecret</radius_secret><radius_protocol>{protocol}</radius_protocol>\
         <radius_timeout>{timeout}</radius_timeout></authserver>"
    )
}

fn document(authmode: &str, servers: &str) -> Arc<Document> {
    let hash = password::hash("opnsense", false);
    Arc::new(
        Document::parse(&format!(
            "<opnsense><system><webgui><authmode>{authmode}</authmode></webgui>{servers}\
             <user><name>root</name><uid>0</uid><password>{hash}</password></user>\
             </system></opnsense>"
        ))
        .unwrap(),
    )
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

async fn sign_in(
    factory: &AuthenticationFactory,
    doc: &Arc<Document>,
    user: &str,
    password: &str,
) -> Option<String> {
    factory
        .authenticate(Arc::clone(doc), Service::WebGui, user, password, None, None)
        .await
        .map(|found| found.name)
}

#[tokio::test]
async fn radius_pap_and_mschapv2_users_sign_in() {
    let port = responder();
    for protocol in ["PAP", "MSCHAPv2"] {
        let doc = document("Lab RADIUS", &radius("Lab RADIUS", port, protocol, 2));
        let factory = AuthenticationFactory::new();
        assert_eq!(
            sign_in(&factory, &doc, "rita", "ritapass").await.as_deref(),
            Some("rita"),
            "{protocol}"
        );
        assert_eq!(
            sign_in(&factory, &doc, "ralph", "ralphpass")
                .await
                .as_deref(),
            Some("ralph"),
            "{protocol}"
        );
        assert_eq!(
            sign_in(&factory, &doc, "rita", "ralphpass").await,
            None,
            "{protocol}"
        );
        assert_eq!(
            sign_in(&factory, &doc, "nobody", "x").await,
            None,
            "{protocol}"
        );
    }
}

/// 26.7.10's `WebGui::checkConstraints()`: `installer` signs in to the web GUI only while
/// its scope isn't `system`; a refusal is audited as a failed constraint.
#[tokio::test]
async fn the_system_installer_never_signs_in_to_the_web_gui() {
    let dir = tempfile::tempdir().unwrap();
    let (log, lines) = log_socket(dir.path());
    let hash = password::hash("opnsense", false);
    let doc = |scope: &str| {
        Arc::new(
            Document::parse(&format!(
                "<opnsense><system><webgui><authmode/></webgui>\
                 <user><name>installer</name><uid>1000</uid><scope>{scope}</scope>\
                 <password>{hash}</password></user></system></opnsense>"
            ))
            .unwrap(),
        )
    };
    let factory = AuthenticationFactory::new().with_log(&log);
    assert_eq!(
        sign_in(&factory, &doc("system"), "installer", "opnsense").await,
        None
    );
    let refused = next_line(&lines);
    assert!(refused.starts_with("<36>1 "), "{refused}");
    assert!(refused.ends_with(" - - user installer could not authenticate for WebGui, failed constraints on OPNsense\\Auth\\Services\\WebGui authenticated via OPNsense\\Auth\\Local at -"), "{refused}");
    assert_eq!(
        sign_in(&factory, &doc("user"), "installer", "opnsense")
            .await
            .as_deref(),
        Some("installer")
    );
}

#[tokio::test]
async fn a_wrong_password_is_refused_with_phps_audit_line() {
    let dir = tempfile::tempdir().unwrap();
    let (log, lines) = log_socket(dir.path());
    let port = responder();
    let doc = document("Lab RADIUS", &radius("Lab RADIUS", port, "PAP", 2));
    let factory = AuthenticationFactory::new().with_log(&log);
    // A refusal is answered no earlier than two seconds after the attempt began: RADIUS
    // goes through Base::authenticate()'s padding since 26.7.10.
    let started = Instant::now();
    assert_eq!(sign_in(&factory, &doc, "rita", "wrong").await, None);
    assert!(
        started.elapsed() >= Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    let failed = next_line(&lines);
    assert!(failed.starts_with("<39>1 "), "{failed}");
    assert!(failed.ends_with(" - - user rita failed authentication for WebGui on OPNsense\\Auth\\Services\\WebGui via OPNsense\\Auth\\Radius at -"), "{failed}");
    let warning = next_line(&lines);
    assert!(warning.starts_with("<36>1 "), "{warning}");
    assert!(warning.ends_with(" - - user rita could not authenticate for WebGui. [using OPNsense\\Auth\\Services\\WebGui + OPNsense\\Auth\\Radius] at -"), "{warning}");
    assert_eq!(
        sign_in(&factory, &doc, "rita", "ritapass").await.as_deref(),
        Some("rita")
    );
    let success = next_line(&lines);
    assert!(success.ends_with(" - - user rita authenticated successfully for WebGui [using OPNsense\\Auth\\Services\\WebGui + OPNsense\\Auth\\Radius] at -"), "{success}");
}

#[tokio::test]
async fn an_unreachable_server_fails_within_its_timeout_and_local_still_signs_in() {
    // A port nothing listens on.
    let closed = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let doc = document("Gone,Local Database", &radius("Gone", closed, "PAP", 2));
    let factory = AuthenticationFactory::new();
    let started = Instant::now();
    assert_eq!(
        sign_in(&factory, &doc, "root", "opnsense").await.as_deref(),
        Some("root")
    );
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
}

/// A replaying LDAP server for the recorded sign-in `name`, and the config naming it, written
/// to `dir`.
fn ldap_lab(
    dir: &std::path::Path,
    name: &str,
) -> (
    Arc<Document>,
    System,
    std::sync::Arc<std::sync::Mutex<Vec<String>>>,
) {
    let (_, extra, _, _) = ldap_wire::SIGN_INS
        .iter()
        .find(|(found, ..)| *found == name)
        .unwrap();
    let (port, mismatches) = ldap_wire::replay(ldap_wire::load(name));
    let path = dir.join("config.xml");
    let servers = ldap_wire::server("Lab LDAP", "ldap", port, extra);
    std::fs::write(&path, ldap_wire::config("Lab LDAP", &servers)).unwrap();
    let doc = Arc::new(Config::open(&path).unwrap().document);
    let system = System {
        config_path: path,
        configd: Configd::new(dir.join("no-configd.sock")),
        revision: ferrowall_model::Revision::default(),
    };
    (doc, system, mismatches)
}

fn members(system: &System, group: &str) -> String {
    let doc = Config::open(&system.config_path).unwrap().document;
    let found = doc
        .root
        .child("system")
        .unwrap()
        .children_named("group")
        .find(|found| found.child("name").map(|name| name.text()) == Some(group.into()))
        .and_then(|found| found.child("member").map(|member| member.text()))
        .unwrap_or_default();
    found
}

#[tokio::test]
async fn ldap_users_sign_in_with_their_groups() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, system, mismatches) = ldap_lab(dir.path(), "lisa_signs_in");
    let found = AuthenticationFactory::new()
        .authenticate(
            doc,
            Service::WebGui,
            "lisa",
            "lisapass",
            Some(system.clone()),
            None,
        )
        .await;
    assert_eq!(*mismatches.lock().unwrap(), Vec::<String>::new());
    assert_eq!(found.map(|user| user.name).as_deref(), Some("lisa"));
    // memberOf cn=admins and cn=staff: both local groups gain her uid.
    assert_eq!(members(&system, "admins"), "2000");
    assert_eq!(members(&system, "staff"), "2000");
}

#[tokio::test]
async fn a_wrong_ldap_password_is_refused_with_phps_audit_line() {
    let dir = tempfile::tempdir().unwrap();
    let (log, lines) = log_socket(dir.path());
    let (doc, system, mismatches) = ldap_lab(dir.path(), "lisa_wrong_password");
    let started = Instant::now();
    let found = AuthenticationFactory::new()
        .with_log(&log)
        .authenticate(
            doc,
            Service::WebGui,
            "lisa",
            "wrong",
            Some(system.clone()),
            None,
        )
        .await;
    assert_eq!(*mismatches.lock().unwrap(), Vec::<String>::new());
    assert!(found.is_none());
    assert!(
        started.elapsed() >= Duration::from_secs(2),
        "LDAP pads a failure as Base does"
    );
    let failed = next_line(&lines);
    assert!(failed.ends_with(" - - user lisa failed authentication for WebGui on OPNsense\\Auth\\Services\\WebGui via OPNsense\\Auth\\LDAP at -"), "{failed}");
    let warning = next_line(&lines);
    assert!(warning.ends_with(" - - user lisa could not authenticate for WebGui. [using OPNsense\\Auth\\Services\\WebGui + OPNsense\\Auth\\LDAP] at -"), "{warning}");
    assert_eq!(members(&system, "admins"), "", "no sync without a bind");
}

#[tokio::test]
async fn a_wildcard_username_matches_only_itself() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _, mismatches) = ldap_lab(dir.path(), "a_wildcard_user");
    let found = AuthenticationFactory::new()
        .authenticate(doc, Service::WebGui, "*", "lisapass", None, None)
        .await;
    assert_eq!(*mismatches.lock().unwrap(), Vec::<String>::new());
    assert!(found.is_none());
    // The search went out as an equality match on a literal "*" (uid = "*"), not uid=*.
    let search = &ldap_wire::load("a_wildcard_user")[0][1].0;
    let equality = [0xa3, 0x08, 0x04, 0x03, b'u', b'i', b'd', 0x04, 0x01, b'*'];
    assert!(search
        .windows(equality.len())
        .any(|window| window == equality));
}

#[tokio::test]
async fn a_local_totp_user_signs_in_with_the_token_then_the_password() {
    let seed = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    let hash = password::hash("opnsense", false);
    let doc = Arc::new(
        Document::parse(&format!(
            "<opnsense><system><webgui><authmode>Lab TOTP</authmode></webgui>\
             <authserver><refid>totp</refid><type>totp</type><name>Lab TOTP</name></authserver>\
             <user><name>root</name><uid>0</uid><password>{hash}</password><otp_seed>{seed}</otp_seed></user>\
             </system></opnsense>"
        ))
        .unwrap(),
    );
    let secret = ferrowall_api::auth::totp::base32_decode(seed);
    let now = jiff::Timestamp::now().as_second();
    let token = ferrowall_api::auth::totp::Totp::default().token(now, &secret);
    let factory = AuthenticationFactory::new();
    assert_eq!(
        sign_in(&factory, &doc, "root", &format!("{token}opnsense"))
            .await
            .as_deref(),
        Some("root")
    );
    assert_eq!(
        sign_in(&factory, &doc, "root", "opnsense").await,
        None,
        "the password alone"
    );
    let stale = ferrowall_api::auth::totp::Totp::default().token(now - 300, &secret);
    if stale != token {
        assert_eq!(
            sign_in(&factory, &doc, "root", &format!("{stale}opnsense")).await,
            None,
            "five minutes old"
        );
    }
}

/// `AuthenticationFactory::get($name)`, as the Tester uses it: one connector, and what it
/// learnt about the user.
#[tokio::test]
async fn the_factory_gives_a_connector_by_name() {
    let port = responder_with_idle_timeout();
    let doc = document("Local Database", &radius("Lab RADIUS", port, "PAP", 2));
    let factory = AuthenticationFactory::new();
    assert!(factory
        .get(Arc::clone(&doc), "No Such Server", None)
        .is_none());
    let mut connector = factory.get(Arc::clone(&doc), "Lab RADIUS", None).unwrap();
    let answer = tokio::task::spawn_blocking(move || {
        let passed = connector.authenticate("rita", "ritapass");
        (passed, connector.last_properties(), connector.last_errors())
    })
    .await
    .unwrap();
    assert!(answer.0);
    assert_eq!(answer.1["session_timeout"], 3600);
    assert_eq!(answer.1["idle_timeout"], 600);
    assert!(
        !answer.1.contains_key("class"),
        "Class is kept only to sync groups"
    );
    assert!(answer.2.is_empty());
    let mut local = factory.get(doc, "Local Database", None).unwrap();
    assert!(local.authenticate("root", "opnsense"));
    assert!(!local.authenticate("root", "wrong"));
}

/// After a directory sign-in, the redirect is decided on the config the sign-in's group sync
/// saved, as PHP's is: lisa holds `page-all` only through the `admins` group she was just
/// linked to, so she lands on the dashboard.
#[tokio::test]
async fn a_directory_user_lands_by_the_groups_the_sign_in_gave_them() {
    use crate::lab::{lab_with, login_form, send};
    let lab = lab_with(&[]);
    let (port, mismatches) = ldap_wire::replay(ldap_wire::load("lisa_signs_in"));
    let path = lab.dir.path().join("config.xml");
    let config = std::fs::read_to_string(&path).unwrap();
    let (_, extra, ..) = ldap_wire::SIGN_INS[0];
    let fixture = format!(
        "{}<group><name>admins</name><gid>1999</gid><scope>system</scope><priv>page-all</priv></group>\
         <user><name>lisa</name><uid>2500</uid><scope>user</scope></user>",
        ldap_wire::server("Lab LDAP", "ldap", port, extra)
    );
    let config = config.replacen("<system>", &format!("<system>{fixture}"), 1);
    let config = match config.find("<authmode>") {
        Some(at) => {
            let end = config[at..].find("</authmode>").unwrap() + at;
            format!("{}<authmode>Lab LDAP{}", &config[..at], &config[end..])
        }
        None => config.replacen("<webgui>", "<webgui><authmode>Lab LDAP</authmode>", 1),
    };
    std::fs::write(&path, config).unwrap();
    let (field, token, session) = login_form(&lab.router).await;
    let answer = send(
        &lab.router,
        "POST",
        "/",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("content-type", "application/x-www-form-urlencoded".into()),
        ],
        &format!("usernamefld=lisa&passwordfld=lisapass&login=1&{field}={token}"),
    )
    .await;
    assert_eq!(*mismatches.lock().unwrap(), Vec::<String>::new());
    assert_eq!(answer.status, 302, "{}", answer.body);
    assert_eq!(answer.location.as_deref(), Some("/index.php"));
    // The sync's save is the sign-in request's, by no one yet: `(root)@address` at `/`.
    let saved = Config::open(&path).unwrap().document;
    let revision = saved.root.child("revision").unwrap();
    let field = |name: &str| {
        revision
            .child(name)
            .map(|found| found.text())
            .unwrap_or_default()
    };
    assert_eq!(field("username"), "(root)@127.0.0.1");
    assert_eq!(field("description"), "/ made changes");
}
