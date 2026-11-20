//! LDAP on the wire for the authenticator tests: BER-framed messages, and a server that
//! replays a recording (`tests/lab`'s `ldap_record.rs` makes them), checking each request is
//! the one recorded.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::Value;

/// One request and the server's whole answer to it (empty for an unbind).
pub type Exchange = (Vec<u8>, Vec<u8>);

/// The lab's directory as an `authserver` on `port`, named `name`, with `extra` settings.
pub fn server(name: &str, kind: &str, port: u16, extra: &str) -> String {
    format!(
        "<authserver><refid>{kind}{port}</refid><type>{kind}</type><name>{name}</name>\
         <host>127.0.0.1</host><ldap_port>{port}</ldap_port><ldap_urltype>TCP - Standard</ldap_urltype>\
         <ldap_protver>3</ldap_protver><ldap_scope>subtree</ldap_scope>\
         <ldap_basedn>dc=lab,dc=internal</ldap_basedn><ldap_authcn>ou=people,dc=lab,dc=internal</ldap_authcn>\
         <ldap_attr_user>uid</ldap_attr_user><ldap_binddn>cn=admin,dc=lab,dc=internal</ldap_binddn>\
         <ldap_bindpw>labadmin</ldap_bindpw>{extra}</authserver>"
    )
}

/// The next BER element from `stream`, whole.
pub fn read_message(stream: &mut impl Read) -> Option<Vec<u8>> {
    let mut head = [0u8; 2];
    stream.read_exact(&mut head).ok()?;
    let mut message = head.to_vec();
    let length = if head[1] & 0x80 == 0 {
        usize::from(head[1])
    } else {
        let mut bytes = vec![0u8; usize::from(head[1] & 0x7f)];
        stream.read_exact(&mut bytes).ok()?;
        message.extend_from_slice(&bytes);
        bytes
            .iter()
            .fold(0, |length, byte| (length << 8) | usize::from(*byte))
    };
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).ok()?;
    message.extend_from_slice(&body);
    Some(message)
}

/// A server on a free port that plays `connections` back, one script per connection in
/// order; a request other than the recorded one is noted and its connection closed.
pub fn replay(connections: Vec<Vec<Exchange>>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let mismatches: Arc<Mutex<Vec<String>>> = Arc::default();
    let noted = Arc::clone(&mismatches);
    std::thread::spawn(move || {
        for (index, (client, script)) in listener.incoming().zip(connections).enumerate() {
            let Ok(mut client) = client else { break };
            let noted = Arc::clone(&noted);
            std::thread::spawn(move || {
                for (step, (request, answer)) in script.into_iter().enumerate() {
                    let Some(sent) = read_message(&mut client) else {
                        return;
                    };
                    if sent != request {
                        noted.lock().unwrap().push(format!(
                            "connection {index} step {step}: sent {}, recorded {}",
                            hex(&sent),
                            hex(&request)
                        ));
                        return;
                    }
                    client.write_all(&answer).unwrap();
                }
            });
        }
    });
    (port, mismatches)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

pub fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("testdata/ldap/{name}.json"))
}

pub fn load(name: &str) -> Vec<Vec<Exchange>> {
    let value: Value = serde_json::from_str(&std::fs::read_to_string(path(name)).unwrap()).unwrap();
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|script| {
            script
                .as_array()
                .unwrap()
                .iter()
                .map(|step| {
                    let field = |name: &str| unhex(step[name].as_str().unwrap());
                    (field("request"), field("answer"))
                })
                .collect()
        })
        .collect()
}

/// The recorded sign-ins: name, the server's further settings, the user and the password.
pub const SIGN_INS: [(&str, &str, &str, &str); 4] = [
    (
        "lisa_signs_in",
        "<ldap_read_properties>1</ldap_read_properties><ldap_sync_memberof>1</ldap_sync_memberof>",
        "lisa",
        "lisapass",
    ),
    (
        "lisa_wrong_password",
        "<ldap_read_properties>1</ldap_read_properties><ldap_sync_memberof>1</ldap_sync_memberof>",
        "lisa",
        "wrong",
    ),
    ("a_wildcard_user", "", "*", "lisapass"),
    (
        "nobody_unknown",
        "<ldap_read_properties>1</ldap_read_properties><ldap_sync_memberof>1</ldap_sync_memberof>",
        "nobody",
        "x",
    ),
];

/// The picker's fields for the lab directory on `port`: host, port, transport, base DN, bind
/// DN and password.
pub fn picker(port: u16) -> [String; 6] {
    [
        "127.0.0.1".into(),
        port.to_string(),
        "TCP - Standard".into(),
        "dc=lab,dc=internal".into(),
        "cn=admin,dc=lab,dc=internal".into(),
        "labadmin".into(),
    ]
}

/// The config the sign-ins run against: the lab groups, and lisa as a local user (uid
/// 2000) in neither.
pub fn config(authmode: &str, servers: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<opnsense><system><webgui><authmode>{authmode}</authmode></webgui>\
         {servers}\
         <group><name>admins</name><gid>2000</gid><scope>user</scope></group>\
         <group><name>staff</name><gid>2001</gid><scope>user</scope></group>\
         <user><name>lisa</name><uid>2000</uid><scope>user</scope></user>\
         </system></opnsense>\n"
    )
}
