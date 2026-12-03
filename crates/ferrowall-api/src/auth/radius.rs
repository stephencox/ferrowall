//! `Auth/Radius.php`'s authentication: an Access-Request (RFC 2865) with the attributes PHP's
//! radius extension puts in, in its order, the password by PAP or MS-CHAPv2 (RFC 2759 in the
//! Microsoft attributes of RFC 2548), sent over UDP with PHP's timeout and three tries, and the
//! answer read for the properties PHP keeps. Accounting is the captive portal's, not here.

use std::net::{ToSocketAddrs, UdpSocket};
use std::time::Duration;

use md5::{Digest, Md5};
use serde_json::{json, Map, Value};

use super::text;

const ACCESS_REQUEST: u8 = 1;
const ACCESS_ACCEPT: u8 = 2;
const ACCESS_REJECT: u8 = 3;

const USER_NAME: u8 = 1;
const USER_PASSWORD: u8 = 2;
const NAS_IP_ADDRESS: u8 = 4;
const NAS_PORT: u8 = 5;
const SERVICE_TYPE: u8 = 6;
const FRAMED_PROTOCOL: u8 = 7;
const FRAMED_IP_ADDRESS: u8 = 8;
const FRAMED_IP_NETMASK: u8 = 9;
const FRAMED_ROUTE: u8 = 22;
const VENDOR_SPECIFIC: u8 = 26;
const CLASS: u8 = 25;
const SESSION_TIMEOUT: u8 = 27;
const IDLE_TIMEOUT: u8 = 28;
const CALLED_STATION_ID: u8 = 30;
const NAS_IDENTIFIER: u8 = 32;
const NAS_PORT_TYPE: u8 = 61;
const ACCT_INTERIM_INTERVAL: u8 = 85;
const MESSAGE_AUTHENTICATOR: u8 = 80;

/// `RADIUS_LOGIN`, `RADIUS_ETHERNET` and `RADIUS_VIRTUAL`.
const LOGIN: u32 = 1;
const ETHERNET: u32 = 15;
const VIRTUAL: u32 = 5;

const VENDOR_MICROSOFT: u32 = 311;
const MS_CHAP_CHALLENGE: u8 = 11;
const MS_CHAP2_RESPONSE: u8 = 25;

/// `$maxRetries`: tries per request.
const TRIES: u32 = 3;

/// A configured RADIUS server (`Radius::setProperties()`).
#[derive(Debug, Clone)]
pub struct Radius {
    pub host: String,
    pub auth_port: String,
    pub secret: String,
    pub protocol: String,
    pub called_station_id: String,
    pub nas_ip_address: String,
    pub timeout: u64,
    pub nas_identifier: String,
    pub sync_memberof: bool,
    pub sync_create_local_users: bool,
    pub sync_memberof_groups: Vec<String>,
    pub sync_default_groups: Vec<String>,
}

/// What an attempt came to: accepted or not, the properties PHP keeps, and why it failed.
#[derive(Debug, Default)]
pub struct Answer {
    pub accepted: bool,
    pub properties: Map<String, Value>,
    pub error: Option<String>,
}

fn list(value: &str) -> Vec<String> {
    if super::php_empty(value) {
        return Vec::new();
    }
    value.to_lowercase().split(',').map(String::from).collect()
}

impl Radius {
    pub fn from_server(server: &ferrowall_model::Element) -> Radius {
        let set = |name: &str, default: &str| {
            let value = text(server, name);
            if super::php_empty(&value) {
                default.to_string()
            } else {
                value
            }
        };
        Radius {
            host: text(server, "host"),
            auth_port: set("radius_auth_port", "1812"),
            secret: text(server, "radius_secret"),
            protocol: set("radius_protocol", "PAP"),
            called_station_id: text(server, "radius_stationid"),
            nas_ip_address: text(server, "radius_nasipaddress"),
            timeout: set("radius_timeout", "10").trim().parse().unwrap_or(10),
            nas_identifier: set("refid", "local"),
            sync_memberof: !super::php_empty(&text(server, "sync_memberof")),
            sync_create_local_users: !super::php_empty(&text(server, "sync_create_local_users")),
            sync_memberof_groups: list(&text(server, "sync_memberof_groups")),
            sync_default_groups: list(&text(server, "sync_default_groups")),
        }
    }

    /// `authenticate($username, $password)`.
    pub fn authenticate(&self, user: &str, password: &str) -> Answer {
        let mut random = [0u8; 17];
        getrandom::fill(&mut random).expect("the system's random source");
        let identifier = random[16];
        let mut authenticator = [0u8; 16];
        authenticator.copy_from_slice(&random[..16]);
        let request = match self.request(identifier, &authenticator, user, password) {
            Ok(request) => request,
            Err(error) => return failed(error),
        };
        match self.send(&request) {
            Ok(reply) => self.read(&reply, identifier, &authenticator),
            Err(error) => failed(error),
        }
    }

    fn request(
        &self,
        identifier: u8,
        authenticator: &[u8; 16],
        user: &str,
        password: &str,
    ) -> Result<Vec<u8>, String> {
        let mut attributes = Vec::new();
        // radius_create_request(…, true): a Message-Authenticator first, filled in last.
        attribute(&mut attributes, MESSAGE_AUTHENTICATOR, &[0u8; 16]);
        attribute(&mut attributes, USER_NAME, user.as_bytes());
        attribute(&mut attributes, SERVICE_TYPE, &LOGIN.to_be_bytes());
        if self.nas_ip_address.is_empty() {
            attribute(&mut attributes, FRAMED_PROTOCOL, &ETHERNET.to_be_bytes());
        }
        attribute(
            &mut attributes,
            NAS_IDENTIFIER,
            self.nas_identifier.as_bytes(),
        );
        attribute(&mut attributes, NAS_PORT, &0u32.to_be_bytes());
        let port_type = if self.nas_ip_address.is_empty() {
            ETHERNET
        } else {
            VIRTUAL
        };
        attribute(&mut attributes, NAS_PORT_TYPE, &port_type.to_be_bytes());
        if !self.called_station_id.is_empty() {
            attribute(
                &mut attributes,
                CALLED_STATION_ID,
                self.called_station_id.as_bytes(),
            );
        }
        if !self.nas_ip_address.is_empty() {
            let address: std::net::Ipv4Addr = self
                .nas_ip_address
                .parse()
                .map_err(|_| format!("Invalid NAS IP address {}", self.nas_ip_address))?;
            attribute(&mut attributes, NAS_IP_ADDRESS, &address.octets());
        }
        match self.protocol.as_str() {
            "PAP" => attribute(
                &mut attributes,
                USER_PASSWORD,
                &self.hide(password, authenticator),
            ),
            "MSCHAPv2" => {
                let mut random = [0u8; 33];
                getrandom::fill(&mut random).expect("the system's random source");
                let (challenge, peer) = (&random[..16], &random[16..32]);
                let mut response = vec![random[32], 1];
                response.extend_from_slice(peer);
                response.extend_from_slice(&[0u8; 8]);
                response.extend_from_slice(&super::mschap::nt_response(
                    challenge, peer, user, password,
                ));
                vendor(&mut attributes, MS_CHAP_CHALLENGE, challenge);
                vendor(&mut attributes, MS_CHAP2_RESPONSE, &response);
            }
            other => return Err(format!("Unsupported protocol {other}")),
        }
        let mut packet = vec![ACCESS_REQUEST, identifier, 0, 0];
        packet.extend_from_slice(authenticator);
        packet.extend_from_slice(&attributes);
        let length = u16::try_from(packet.len()).map_err(|_| "request too long".to_string())?;
        packet[2..4].copy_from_slice(&length.to_be_bytes());
        let signature = hmac_md5(self.secret.as_bytes(), &packet);
        // The Message-Authenticator's value starts after the header and its type and length.
        packet[22..38].copy_from_slice(&signature);
        Ok(packet)
    }

    /// RFC 2865, 5.2: the password padded to 16-byte blocks, each XORed with the MD5 of the
    /// secret and the block before (the request authenticator for the first).
    fn hide(&self, password: &str, authenticator: &[u8; 16]) -> Vec<u8> {
        let mut padded = password.as_bytes().to_vec();
        padded.resize(padded.len().div_ceil(16).max(1) * 16, 0);
        let mut previous = authenticator.to_vec();
        let mut out = Vec::with_capacity(padded.len());
        for block in padded.chunks(16) {
            let mut md5 = Md5::new();
            md5.update(self.secret.as_bytes());
            md5.update(&previous);
            let mask = md5.finalize();
            let hidden: Vec<u8> = block.iter().zip(mask.iter()).map(|(a, b)| a ^ b).collect();
            out.extend_from_slice(&hidden);
            previous = hidden;
        }
        out
    }

    /// The request to the server, tried three times, each waiting the timeout.
    fn send(&self, request: &[u8]) -> Result<Vec<u8>, String> {
        let target = format!("{}:{}", self.host, self.auth_port)
            .to_socket_addrs()
            .map_err(|err| format!("Cannot resolve {}: {err}", self.host))?
            .next()
            .ok_or_else(|| format!("Cannot resolve {}", self.host))?;
        let local = if target.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };
        let socket = UdpSocket::bind(local).map_err(|err| err.to_string())?;
        // Connected: only the server's answers arrive, and a closed port (ICMP unreachable)
        // fails the try at once instead of after the timeout.
        socket.connect(target).map_err(|err| err.to_string())?;
        socket
            .set_read_timeout(Some(Duration::from_secs(self.timeout.max(1))))
            .map_err(|err| err.to_string())?;
        let mut buffer = [0u8; 4096];
        for _ in 0..TRIES {
            if socket.send(request).is_err() {
                continue;
            }
            if let Ok(length) = socket.recv(&mut buffer) {
                return Ok(buffer[..length].to_vec());
            }
        }
        Err("No valid RADIUS responses received".into())
    }

    /// The answer: checked against the request (identifier, Response Authenticator and any
    /// Message-Authenticator), then accepted with its properties or rejected.
    fn read(&self, reply: &[u8], identifier: u8, authenticator: &[u8; 16]) -> Answer {
        if reply.len() < 20 || reply[1] != identifier {
            return failed("No valid RADIUS responses received".into());
        }
        let length = usize::from(u16::from_be_bytes([reply[2], reply[3]]));
        if length < 20 || length > reply.len() {
            return failed("Malformed RADIUS response".into());
        }
        let reply = &reply[..length];
        let mut md5 = Md5::new();
        md5.update(&reply[..4]);
        md5.update(authenticator);
        md5.update(&reply[20..]);
        md5.update(self.secret.as_bytes());
        if md5.finalize().as_slice() != &reply[4..20] {
            return failed("Response authenticator mismatch".into());
        }
        let attributes = attributes(&reply[20..]);
        if let Some((at, _)) = attributes
            .iter()
            .find(|(_, kind)| *kind == MESSAGE_AUTHENTICATOR)
        {
            let mut zeroed = reply.to_vec();
            zeroed[4..20].copy_from_slice(authenticator);
            let value = 20 + at + 2..20 + at + 18;
            zeroed[value.clone()].fill(0);
            if hmac_md5(self.secret.as_bytes(), &zeroed).as_slice() != &reply[value] {
                return failed("Message-Authenticator mismatch".into());
            }
        }
        match reply[0] {
            ACCESS_ACCEPT => Answer {
                accepted: true,
                properties: self.properties(reply, &attributes),
                error: None,
            },
            ACCESS_REJECT => Answer::default(),
            other => failed(format!("Radius unexpected response:{other}")),
        }
    }

    /// The Access-Accept's attributes PHP keeps (`lastAuthProperties`).
    fn properties(&self, reply: &[u8], attributes: &[(usize, u8)]) -> Map<String, Value> {
        let mut properties = Map::new();
        let mut routes: Vec<Value> = Vec::new();
        for (at, kind) in attributes {
            let length = usize::from(reply[20 + at + 1]);
            let data = &reply[20 + at + 2..20 + at + length];
            let int = || {
                data.get(..4)
                    .map(|bytes| u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
            };
            let addr = || {
                data.get(..4).map(|bytes| {
                    std::net::Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3]).to_string()
                })
            };
            match *kind {
                SESSION_TIMEOUT => {
                    properties.insert("session_timeout".into(), json!(int().unwrap_or(0)));
                }
                IDLE_TIMEOUT => {
                    properties.insert("idle_timeout".into(), json!(int().unwrap_or(0)));
                }
                ACCT_INTERIM_INTERVAL => {
                    let interval = int().unwrap_or(0);
                    if interval >= 60 {
                        properties.insert("Acct-Interim-Interval".into(), json!(interval));
                    }
                }
                FRAMED_IP_ADDRESS => {
                    properties.insert("Framed-IP-Address".into(), json!(addr()));
                }
                FRAMED_IP_NETMASK => {
                    properties.insert("Framed-IP-Netmask".into(), json!(addr()));
                }
                FRAMED_ROUTE => routes.push(json!(String::from_utf8_lossy(data))),
                CLASS if self.sync_memberof => {
                    // `class` takes its place at the first Class; later ones join it.
                    let class = String::from_utf8_lossy(data).into_owned();
                    match properties.get_mut("class") {
                        Some(Value::String(joined)) => {
                            joined.push('\n');
                            joined.push_str(&class);
                        }
                        _ => {
                            properties.insert("class".into(), json!(class));
                        }
                    }
                }
                _ => {}
            }
        }
        if !routes.is_empty() {
            properties.insert("Framed-Route".into(), Value::Array(routes));
        }
        properties
    }
}

fn failed(error: String) -> Answer {
    Answer {
        accepted: false,
        properties: Map::new(),
        error: Some(error),
    }
}

/// Each attribute's offset in `attributes` and its type.
fn attributes(data: &[u8]) -> Vec<(usize, u8)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at + 2 <= data.len() {
        let length = usize::from(data[at + 1]);
        if length < 2 || at + length > data.len() {
            break;
        }
        found.push((at, data[at]));
        at += length;
    }
    found
}

fn attribute(out: &mut Vec<u8>, kind: u8, value: &[u8]) {
    out.push(kind);
    out.push(u8::try_from(value.len() + 2).unwrap_or(u8::MAX));
    out.extend_from_slice(value);
}

/// A Microsoft vendor attribute (RFC 2548).
fn vendor(out: &mut Vec<u8>, kind: u8, value: &[u8]) {
    let mut inner = VENDOR_MICROSOFT.to_be_bytes().to_vec();
    inner.push(kind);
    inner.push(u8::try_from(value.len() + 2).unwrap_or(u8::MAX));
    inner.extend_from_slice(value);
    attribute(out, VENDOR_SPECIFIC, &inner);
}

/// HMAC-MD5 (RFC 2104), for the Message-Authenticator (RFC 3579).
pub fn hmac_md5(key: &[u8], message: &[u8]) -> [u8; 16] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..16].copy_from_slice(&Md5::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let pad = |byte: u8| block.iter().map(|key| key ^ byte).collect::<Vec<u8>>();
    let mut inner = Md5::new();
    inner.update(pad(0x36));
    inner.update(message);
    let mut outer = Md5::new();
    outer.update(pad(0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::hmac_md5;

    /// RFC 2104's first test vector.
    #[test]
    fn hmac_md5_is_rfc_2104() {
        let mac = hmac_md5(&[0x0b; 16], b"Hi There");
        let hex: String = mac.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(hex, "9294727a3638bb1c13f48ef8158bfc9d");
    }
}
