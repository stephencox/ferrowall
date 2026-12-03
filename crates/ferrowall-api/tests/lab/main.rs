//! The authenticators against the live lab servers (`sh tools/lab/lab.sh start`): OpenLDAP
//! on 127.0.0.1:10389 and FreeRADIUS on 127.0.0.1:11812/udp. Run with
//! `cargo test --offline --test lab`; with the lab down these fail, they never skip.
use std::path::PathBuf;
use std::sync::Arc;

use ferrowall_api::auth::authentication_factory::{AuthenticationFactory, Service, System};
use ferrowall_api::auth::totp::Totp;
use ferrowall_api::backend::Configd;
use ferrowall_model::{Config, Document};

mod ldap_record;
#[path = "../support/ldap_wire.rs"]
mod ldap_wire;

const LDAP: &str = "<authserver><refid>ldaplab</refid><type>ldap</type><name>Lab LDAP</name>\
    <host>127.0.0.1</host><ldap_port>10389</ldap_port><ldap_urltype>TCP - Standard</ldap_urltype>\
    <ldap_protver>3</ldap_protver><ldap_scope>subtree</ldap_scope>\
    <ldap_basedn>dc=lab,dc=internal</ldap_basedn><ldap_authcn>ou=people,dc=lab,dc=internal</ldap_authcn>\
    <ldap_attr_user>uid</ldap_attr_user><ldap_binddn>cn=admin,dc=lab,dc=internal</ldap_binddn>\
    <ldap_bindpw>labadmin</ldap_bindpw><ldap_read_properties>1</ldap_read_properties>\
    <ldap_sync_memberof>1</ldap_sync_memberof></authserver>";

const LDAP_TOTP: &str = "<authserver><refid>ldaptotp</refid><type>ldap-totp</type><name>Lab LDAP TOTP</name>\
    <host>127.0.0.1</host><ldap_port>10389</ldap_port><ldap_urltype>TCP - Standard</ldap_urltype>\
    <ldap_protver>3</ldap_protver><ldap_scope>subtree</ldap_scope>\
    <ldap_basedn>dc=lab,dc=internal</ldap_basedn><ldap_authcn>ou=people,dc=lab,dc=internal</ldap_authcn>\
    <ldap_attr_user>uid</ldap_attr_user><ldap_binddn>cn=admin,dc=lab,dc=internal</ldap_binddn>\
    <ldap_bindpw>labadmin</ldap_bindpw></authserver>";

fn radius(protocol: &str) -> String {
    format!(
        "<authserver><refid>radlab</refid><type>radius</type><name>Lab RADIUS</name>\
         <host>127.0.0.1</host><radius_auth_port>11812</radius_auth_port>\
         <radius_secret>labsecret</radius_secret><radius_protocol>{protocol}</radius_protocol>\
         <radius_timeout>2</radius_timeout><sync_memberof>1</sync_memberof></authserver>"
    )
}

/// RFC 6238's seed, base32.
const SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

struct Lab {
    _dir: tempfile::TempDir,
    path: PathBuf,
    doc: Arc<Document>,
    system: System,
}

fn lab(authmode: &str, servers: &str) -> Lab {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.xml");
    std::fs::write(
        &path,
        format!(
            "<?xml version=\"1.0\"?>\n<opnsense><system><webgui><authmode>{authmode}</authmode></webgui>\
             {servers}\
             <group><name>admins</name><gid>2000</gid><scope>user</scope></group>\
             <group><name>staff</name><gid>2001</gid><scope>user</scope></group>\
             <user><name>lisa</name><uid>2000</uid><scope>user</scope><otp_seed>{SEED}</otp_seed></user>\
             <user><name>rita</name><uid>2001</uid><scope>user</scope></user>\
             </system></opnsense>\n"
        ),
    )
    .unwrap();
    let doc = Arc::new(Config::open(&path).unwrap().document);
    let system = System {
        config_path: path.clone(),
        configd: Configd::new(dir.path().join("no-configd.sock")),
        revision: ferrowall_model::Revision::default(),
    };
    Lab {
        _dir: dir,
        path,
        doc,
        system,
    }
}

fn members(lab: &Lab, group: &str) -> String {
    let doc = Config::open(&lab.path).unwrap().document;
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

async fn sign_in(lab: &Lab, user: &str, password: &str) -> Option<String> {
    AuthenticationFactory::new()
        .authenticate(
            Arc::clone(&lab.doc),
            Service::WebGui,
            user,
            password,
            Some(lab.system.clone()),
            None,
        )
        .await
        .map(|found| found.name)
}

#[tokio::test]
async fn ldap_users_sign_in_with_their_groups() {
    let lab = lab("Lab LDAP", LDAP);
    assert_eq!(
        sign_in(&lab, "lisa", "lisapass").await.as_deref(),
        Some("lisa")
    );
    assert_eq!(members(&lab, "admins"), "2000");
    assert_eq!(members(&lab, "staff"), "2000");
    assert_eq!(sign_in(&lab, "lisa", "wrong").await, None);
    assert_eq!(
        sign_in(&lab, "*", "lisapass").await,
        None,
        "a wildcard finds no one"
    );
    assert_eq!(
        sign_in(&lab, "lisa", "").await,
        None,
        "never an anonymous bind"
    );
}

/// `list_containers()` blocks (as PHP's call does); a controller runs it off the runtime.
#[test]
fn ldap_lists_its_containers() {
    let lab = lab("Lab LDAP", LDAP);
    let server = lab
        .doc
        .root
        .child("system")
        .unwrap()
        .child("authserver")
        .unwrap();
    let ldap = ferrowall_api::auth::ldap::Ldap::from_server(server);
    let mut containers = ldap.list_containers().unwrap();
    containers.sort();
    assert!(
        containers.contains(&"ou=people,dc=lab,dc=internal".to_string()),
        "{containers:?}"
    );
}

#[tokio::test]
async fn ldap_totp_wants_the_token_first() {
    let lab = lab("Lab LDAP TOTP", LDAP_TOTP);
    let secret = ferrowall_api::auth::totp::base32_decode(SEED);
    let token = Totp::default().token(jiff::Timestamp::now().as_second(), &secret);
    assert_eq!(
        sign_in(&lab, "lisa", &format!("{token}lisapass"))
            .await
            .as_deref(),
        Some("lisa")
    );
    assert_eq!(sign_in(&lab, "lisa", "lisapass").await, None);
    assert_eq!(
        sign_in(&lab, "lisa", "000000lisapass")
            .await
            .filter(|_| token != "000000"),
        None
    );
}

#[tokio::test]
async fn radius_pap_and_mschapv2_users_sign_in() {
    for protocol in ["PAP", "MSCHAPv2"] {
        let lab = lab("Lab RADIUS", &radius(protocol));
        assert_eq!(
            sign_in(&lab, "rita", "ritapass").await.as_deref(),
            Some("rita"),
            "{protocol}"
        );
        assert_eq!(
            members(&lab, "admins"),
            "2001",
            "{protocol}: Class links the group"
        );
        assert_eq!(sign_in(&lab, "rita", "wrong").await, None, "{protocol}");
        assert_eq!(
            sign_in(&lab, "ralph", "ralphpass").await.as_deref(),
            Some("ralph"),
            "{protocol}"
        );
    }
}

/// Records `testdata/ldap/`: each sign-in through a proxy to the lab, for the replaying
/// server in `tests/http/authenticators.rs`. A recording that changes shows in git.
#[tokio::test]
async fn records_the_ldap_exchanges() {
    for (name, extra, user, password) in ldap_wire::SIGN_INS {
        let (port, recorded) = ldap_record::record("127.0.0.1:10389");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.xml");
        let servers = ldap_wire::server("Lab LDAP", "ldap", port, extra);
        std::fs::write(&path, ldap_wire::config("Lab LDAP", &servers)).unwrap();
        let doc = Arc::new(Config::open(&path).unwrap().document);
        let system = System {
            config_path: path.clone(),
            configd: Configd::new(dir.path().join("no-configd.sock")),
            revision: ferrowall_model::Revision::default(),
        };
        let _ = AuthenticationFactory::new()
            .authenticate(doc, Service::WebGui, user, password, Some(system), None)
            .await;
        // The client's connections close as the sign-in returns; let the proxy see the ends.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let connections = recorded.lock().unwrap().clone();
        assert!(
            !connections.is_empty() && connections.iter().all(|script| !script.is_empty()),
            "{name}: the lab answered nothing ({connections:?})"
        );
        ldap_record::save(name, &connections);

        // The recording replays: the same sign-in sends the same requests again.
        let (port, mismatches) = ldap_wire::replay(ldap_wire::load(name));
        let servers = ldap_wire::server("Lab LDAP", "ldap", port, extra);
        std::fs::write(&path, ldap_wire::config("Lab LDAP", &servers)).unwrap();
        let doc = Arc::new(Config::open(&path).unwrap().document);
        let _ = AuthenticationFactory::new()
            .authenticate(doc, Service::WebGui, user, password, None, None)
            .await;
        assert_eq!(*mismatches.lock().unwrap(), Vec::<String>::new(), "{name}");
    }
}

/// Records `testdata/ldap/containers.json`: the picker's container search of the lab.
#[test]
fn records_the_ldap_containers() {
    let (port, recorded) = ldap_record::record("127.0.0.1:10389");
    let [host, port_text, urltype, base, bind_dn, bind_password] = ldap_wire::picker(port);
    let ldap = ferrowall_api::auth::ldap::Ldap::picker(
        &host,
        &port_text,
        &urltype,
        &base,
        &bind_dn,
        &bind_password,
    );
    let mut found = ldap.list_containers().unwrap();
    found.sort();
    assert_eq!(
        found,
        [
            "ou=groups,dc=lab,dc=internal",
            "ou=people,dc=lab,dc=internal"
        ]
    );
    std::thread::sleep(std::time::Duration::from_millis(200));
    let connections = recorded.lock().unwrap().clone();
    assert!(connections.iter().all(|script| !script.is_empty()) && !connections.is_empty());
    ldap_record::save("containers", &connections);
    let (port, mismatches) = ldap_wire::replay(ldap_wire::load("containers"));
    let [host, port_text, urltype, base, bind_dn, bind_password] = ldap_wire::picker(port);
    let replayed = ferrowall_api::auth::ldap::Ldap::picker(
        &host,
        &port_text,
        &urltype,
        &base,
        &bind_dn,
        &bind_password,
    )
    .list_containers()
    .unwrap();
    assert_eq!(*mismatches.lock().unwrap(), Vec::<String>::new());
    assert_eq!(replayed.len(), 2);
}
