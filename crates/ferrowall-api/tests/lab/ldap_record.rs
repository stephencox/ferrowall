//! The recording half of `ldap_wire`: a proxy that records what the client and the lab's
//! OpenLDAP exchange, saved as `testdata/ldap/<name>.json`.
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::ldap_wire::{hex, path, read_message, Exchange};

/// An LDAPMessage's protocolOp tag: after the SEQUENCE header and the messageID.
pub fn op_tag(message: &[u8]) -> u8 {
    let mut at = 1;
    at += if message[at] & 0x80 == 0 {
        1
    } else {
        1 + usize::from(message[at] & 0x7f)
    };
    at += 2 + usize::from(message[at + 1]);
    message[at]
}

/// The answer to a request: messages up to the one that ends it (search entries and
/// references come before the result).
fn read_answer(upstream: &mut TcpStream) -> Option<Vec<u8>> {
    let mut answer = Vec::new();
    loop {
        let message = read_message(upstream)?;
        let tag = op_tag(&message);
        answer.extend_from_slice(&message);
        if tag != 0x64 && tag != 0x73 {
            return Some(answer);
        }
    }
}

/// A proxy on a free port to `upstream`; each connection's exchanges in the order the
/// connections were made.
pub fn record(upstream: &'static str) -> (u16, Arc<Mutex<Vec<Vec<Exchange>>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let recorded: Arc<Mutex<Vec<Vec<Exchange>>>> = Arc::default();
    let shared = Arc::clone(&recorded);
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let Ok(mut client) = client else { break };
            let index = {
                let mut all = shared.lock().unwrap();
                all.push(Vec::new());
                all.len() - 1
            };
            let shared = Arc::clone(&shared);
            std::thread::spawn(move || {
                let mut server = TcpStream::connect(upstream).unwrap();
                while let Some(request) = read_message(&mut client) {
                    server.write_all(&request).unwrap();
                    let answer = if op_tag(&request) == 0x42 {
                        Vec::new()
                    } else {
                        let Some(answer) = read_answer(&mut server) else {
                            break;
                        };
                        client.write_all(&answer).unwrap();
                        answer
                    };
                    shared.lock().unwrap()[index].push((request, answer));
                }
            });
        }
    });
    (port, recorded)
}

pub fn save(name: &str, connections: &[Vec<Exchange>]) {
    let value: Vec<Value> = connections
        .iter()
        .map(|script| {
            json!(script
                .iter()
                .map(|(request, answer)| json!({"request": hex(request), "answer": hex(answer)}))
                .collect::<Vec<_>>())
        })
        .collect();
    std::fs::write(
        path(name),
        serde_json::to_string_pretty(&value).unwrap() + "\n",
    )
    .unwrap();
}
