//! OpenVPN client export: `ExportController::downloadAction`'s config
//! assembly, `Store::getCertificate`, and the three export providers of
//! `OPNsense\OpenVPN` (`PlainOpenVPN`, `ArchiveOpenVPN`, `ViscosityVisz`).
//! Certificate work runs `/usr/bin/openssl`; the archives are built with the
//! same `zip -r` / `tar cfz` invocations PHP's `Shell::run_safe` makes.

use std::path::Path;
use std::process::Command;

use opn_model::{Document, Element};
use serde_json::{Map, Value};

use super::ossl;

/// PHP `empty()` of a config value.
fn empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Bool(flag)) => !flag,
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::Array(list)) => list.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
    }
}

/// PHP string interpolation of a config value.
fn s(config: &Map<String, Value>, key: &str) -> String {
    match config.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => "Array".into(),
        _ => String::new(),
    }
}

/// `Store::cleanCert`: drop `\r` and empty lines, end with one newline.
pub fn clean_cert(text: &str) -> String {
    let cleaned = text.replace('\r', "");
    let kept: Vec<&str> = cleaned.split('\n').filter(|line| !line.is_empty() && *line != "0").collect();
    format!("{}\n", kept.join("\n"))
}

fn decode(element: &Element, name: &str) -> String {
    String::from_utf8_lossy(&ossl::base64_decode(&element.child(name).map(|node| node.text()).unwrap_or_default())).into_owned()
}

fn child_text(element: &Element, name: &str) -> String {
    element.child(name).map(|node| node.text()).unwrap_or_default()
}

/// `Store::getCaChain($caref)`: the CA and its issuers, newline joined.
pub fn ca_chain(document: &Document, caref: &str) -> String {
    let mut chain: Vec<String> = Vec::new();
    let mut next = caref.to_string();
    while let Some(ca) = document.root.children_named("ca").find(|ca| ca.child("refid").is_some() && child_text(ca, "refid") == next) {
        let data = decode(ca, "crt");
        if chain.contains(&data) {
            break;
        }
        chain.push(data);
        next = child_text(ca, "caref");
    }
    chain.join("\n")
}

/// `Store::getCertificate($certref)`, the keys the export reads.
#[derive(Debug, Clone, Default)]
pub struct Certificate {
    pub info: ossl::CertInfo,
    pub parsed: bool,
    pub crt: String,
    pub prv: Option<String>,
    pub ca: Option<String>,
}

pub fn certificate(document: &Document, certref: &str) -> Option<Certificate> {
    let cert = document.root.children_named("cert").find(|cert| cert.child("refid").is_some() && child_text(cert, "refid") == certref)?;
    let pem = decode(cert, "crt");
    let info = ossl::cert_info(&pem);
    let prv = (!child_text(cert, "prv").is_empty()).then(|| clean_cert(&decode(cert, "prv")));
    let chain = ca_chain(document, &child_text(cert, "caref"));
    Some(Certificate {
        parsed: info.is_some(),
        info: info.unwrap_or_default(),
        crt: clean_cert(&pem),
        prv,
        ca: (!chain.is_empty()).then(|| clean_cert(&chain)),
    })
}

/// `server_subject` as PHP builds it from `openssl_x509_parse()['subject']`.
pub fn subject_value(info: &ossl::CertInfo) -> Value {
    let mut map = Map::new();
    for (key, values) in &info.subject {
        let value = if values.len() == 1 { Value::String(values[0].clone()) } else { Value::Array(values.iter().cloned().map(Value::String).collect()) };
        map.insert(key.clone(), value);
    }
    Value::Object(map)
}

/// The subject keys in certificate order (serde maps sort their keys).
pub const SUBJECT_ORDER: &str = "__server_subject_order";

/// (file name, contents) pairs of an archive.
pub type Files = Vec<(String, Vec<u8>)>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Template {
    Plain,
    Archive,
    Viscosity,
}

impl Template {
    pub fn from_name(name: &str) -> Option<Template> {
        match name {
            "PlainOpenVPN" => Some(Template::Plain),
            "ArchiveOpenVPN" => Some(Template::Archive),
            "ViscosityVisz" => Some(Template::Viscosity),
            _ => None,
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Template::Plain => "ovpn",
            Template::Archive => "zip",
            Template::Viscosity => "visz",
        }
    }

    pub fn file_type(self) -> &'static str {
        match self {
            Template::Plain => "text/ovpn",
            Template::Archive => "application/zip",
            Template::Viscosity => "application/gzip",
        }
    }
}

/// The client config being exported (`$this->config` of a provider).
pub struct Export {
    pub template: Template,
    pub config: Map<String, Value>,
    /// `export_crypt_v2_client_key()`, fetched from configd beforehand when
    /// the server key is a tls-crypt-v2 one.
    pub crypt_v2_client_key: Option<String>,
}

impl Export {
    fn has(&self, key: &str) -> bool {
        !empty(self.config.get(key))
    }

    fn get(&self, key: &str) -> String {
        s(&self.config, key)
    }

    /// `getBaseFilename()`.
    pub fn base_filename(&self) -> String {
        let mut parts = vec![if self.has("description") { self.get("description") } else { "openvpn".into() }];
        if self.has("client_cn") {
            parts.push(self.get("client_cn"));
        }
        parts.join("_").chars().map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' }).collect()
    }

    pub fn filename(&self) -> String {
        format!("{}.{}", self.base_filename(), self.template.extension())
    }

    /// `PlainOpenVPN::openvpnConfParts()` (with the Viscosity header when needed).
    pub fn conf_parts(&self) -> Vec<String> {
        let mut conf = Vec::new();
        if self.template == Template::Viscosity {
            conf.push("#-- Config Auto Generated for Viscosity --#".to_string());
            conf.push("#viscosity startonopen false".into());
            conf.push("#viscosity dhcp true".into());
            conf.push("#viscosity dnssupport true".into());
            if self.has("description") {
                conf.push(format!("#viscosity name {}", self.get("description")));
            }
        }
        conf.push(if self.has("dev_mode") && self.get("dev_mode") == "tap" { "dev tap".into() } else { "dev tun".into() });
        conf.push("persist-tun".into());
        conf.push("persist-key".into());
        let protocol = self.get("protocol");
        if protocol.len() >= 3 && protocol[..3].eq_ignore_ascii_case("tcp") {
            conf.push(format!("proto {}", format!("{protocol}-client").to_lowercase()));
        }
        if self.has("crypto") && self.get("crypto") != "none" {
            conf.push(format!("data-ciphers-fallback {}", self.get("crypto")));
        }
        if self.has("digest") {
            conf.push(format!("auth {}", self.get("digest")));
        }
        conf.push("client".into());
        conf.push("resolv-retry infinite".into());
        if self.config.get("reneg-sec").is_some_and(|value| !value.is_null()) && !self.get("reneg-sec").is_empty() {
            conf.push(format!("reneg-sec {}", self.get("reneg-sec")));
        }
        for hostname in self.get("hostname").split(',') {
            conf.push(format!("remote {hostname} {} {}", self.get("local_port"), protocol.to_lowercase()));
        }
        if self.has("random_local_port") {
            conf.push("lport 0".into());
        }
        if self.has("server_subject") && self.has("validate_server_cn") {
            let subject = self.config.get("server_subject").and_then(Value::as_object).cloned().unwrap_or_default();
            let order: Vec<String> = self
                .config
                .get(SUBJECT_ORDER)
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_else(|| subject.keys().cloned().collect());
            let pairs: Vec<String> = order.iter().map(|key| format!("{key}={}", s(&subject, key))).collect();
            conf.push(format!("verify-x509-name \"{}\" subject", pairs.join(", ")));
            if self.has("server_cert_is_srv") {
                conf.push("remote-cert-tls server".into());
            }
        }
        if self.has("cryptoapi") && self.has("client_cn") {
            conf.push(format!("cryptoapicert \"SUBJ:{}\"", self.get("client_cn")));
        }
        if ["server_user", "server_tls_user"].contains(&self.get("mode").as_str()) {
            conf.push("auth-user-pass".into());
            if self.has("auth_nocache") {
                conf.push("auth-nocache".into());
            }
        }
        if self.has("static_challenge") {
            conf.push("static-challenge \"Enter OTP token:\" 1".into());
        }
        if self.has("compression") {
            let compression = self.get("compression");
            conf.push(match compression.as_str() {
                "no" | "adaptive" | "yes" => format!("comp-lzo {compression}"),
                "pfc" => "compress".into(),
                _ => format!("compress {compression}"),
            });
        }
        if self.has("plain_config") {
            let plain = self.get("plain_config").replace("\r\n", "\n").replace('\r', "\n");
            conf.extend(plain.split('\n').filter(|line| !line.is_empty() && *line != "0").map(str::to_string));
        }
        conf
    }

    fn tls_key_text(&self) -> String {
        String::from_utf8_lossy(&ossl::base64_decode(&self.get("tls"))).trim().to_string()
    }

    fn crypt_v2_key(&self) -> Result<String, String> {
        self.crypt_v2_client_key.clone().filter(|key| !key.is_empty()).ok_or_else(|| "Failed to generate tls-crypt-v2 client key".to_string())
    }

    /// `PlainOpenVPN::openvpnInlineFiles()`.
    pub fn inline_files(&self) -> Result<Vec<String>, String> {
        let mut conf = Vec::new();
        if self.has("server_ca_chain") {
            conf.push("<ca>".to_string());
            conf.push(self.get("server_ca_chain"));
            conf.push("</ca>".into());
        }
        if self.has("client_crt") && !self.has("cryptoapi") {
            conf.push("<cert>".into());
            conf.extend(self.get("client_crt").trim().split('\n').map(str::to_string));
            conf.push("</cert>".into());
            conf.push("<key>".into());
            conf.extend(self.get("client_prv").trim().split('\n').map(str::to_string));
            conf.push("</key>".into());
        }
        if self.has("tls") {
            match self.get("tlsmode").as_str() {
                "crypt-v2" => {
                    let key = self.crypt_v2_key()?;
                    conf.push("<tls-crypt-v2>".into());
                    conf.push(key);
                    conf.push("</tls-crypt-v2>".into());
                }
                "crypt" => {
                    conf.push("<tls-crypt>".into());
                    conf.extend(self.tls_key_text().split('\n').map(str::to_string));
                    conf.push("</tls-crypt>".into());
                }
                _ => {
                    conf.push("<tls-auth>".into());
                    conf.extend(self.tls_key_text().split('\n').map(str::to_string));
                    conf.push("</tls-auth>".into());
                    conf.push("key-direction 1".into());
                }
            }
        }
        Ok(conf)
    }

    /// `getContent()` of the selected provider.
    pub fn content(&self) -> Result<Vec<u8>, String> {
        match self.template {
            Template::Plain => {
                let mut conf = self.conf_parts();
                conf.extend(self.inline_files()?);
                Ok(conf.join("\n").into_bytes())
            }
            Template::Archive | Template::Viscosity => self.archive(),
        }
    }

    /// The files of the archive providers: the content dir and its (name, bytes) files.
    pub fn archive_files(&self) -> Result<(String, Files), String> {
        let viscosity = self.template == Template::Viscosity;
        let base = self.base_filename();
        let dir = if viscosity { "Viscosity.visc".to_string() } else { base.clone() };
        let mut conf = self.conf_parts();
        let mut files = Vec::new();
        if !self.has("cryptoapi") {
            if self.has("client_crt") {
                let cas = self.config.get("server_ca_chain").map(|_| self.get("server_ca_chain")).unwrap_or_default();
                let p12 = ossl::pkcs12(&self.get("client_crt"), &self.get("client_prv"), &self.get("p12_password"), Some(&cas)).unwrap_or_default();
                let name = if viscosity { "pkcs.p12".to_string() } else { format!("{base}.p12") };
                conf.push(format!("pkcs12 {name}"));
                files.push((name, p12));
            }
        } else if self.has("server_ca_chain") {
            let name = if viscosity { "ca.crt".to_string() } else { format!("{base}.crt") };
            files.push((name.clone(), self.get("server_ca_chain").into_bytes()));
            conf.push(format!("ca {name}"));
        }
        if self.has("tls") {
            let keyfile = if viscosity { "ta.key".to_string() } else { format!("{base}-tls.key") };
            match self.get("tlsmode").as_str() {
                "crypt-v2" => {
                    files.push((keyfile.clone(), self.crypt_v2_key()?.into_bytes()));
                    conf.push(format!("tls-crypt-v2 {keyfile}"));
                }
                "crypt" => {
                    files.push((keyfile.clone(), self.tls_key_text().into_bytes()));
                    conf.push(format!("tls-crypt {keyfile}"));
                }
                _ => {
                    files.push((keyfile.clone(), self.tls_key_text().into_bytes()));
                    conf.push(format!("tls-auth {keyfile} 1"));
                }
            }
        }
        let conf_name = if viscosity { "config.conf".to_string() } else { format!("{base}.ovpn") };
        files.push((conf_name, conf.join("\n").into_bytes()));
        Ok((dir, files))
    }

    fn archive(&self) -> Result<Vec<u8>, String> {
        let (dir, files) = self.archive_files()?;
        let tempdir = ossl::TempDir::new("_ovpn")?;
        let content_dir = tempdir.path.join(&dir);
        ossl::create_private_dir(&content_dir)?;
        for (name, bytes) in &files {
            std::fs::write(content_dir.join(name), bytes).map_err(|err| err.to_string())?;
        }
        let output = tempdir.path.join(format!("{dir}.zip"));
        let status = if self.template == Template::Viscosity {
            // cd %s && /usr/bin/tar cfz %s Viscosity.visc
            Command::new(tool("/usr/bin/tar", "tar")).current_dir(&tempdir.path).arg("cfz").arg(&output).arg("Viscosity.visc").status()
        } else {
            // cd %s && /usr/local/bin/zip -r %s %s
            Command::new(tool("/usr/local/bin/zip", "zip")).current_dir(&tempdir.path).arg("-q").arg("-r").arg(&output).arg(&dir).status()
        };
        status.map_err(|err| err.to_string())?;
        std::fs::read(&output).map_err(|err| err.to_string())
    }
}

/// The PHP path when it exists (the guest), else the tool from `PATH`.
fn tool(path: &'static str, name: &'static str) -> &'static str {
    if Path::new(path).exists() {
        path
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn export(template: Template, config: Value) -> Export {
        Export { template, config: config.as_object().cloned().unwrap(), crypt_v2_client_key: None }
    }

    /// The shape of `PlainOpenVPN::getContent()` for a TLS server with
    /// user auth, a CA chain, a client cert and a tls-auth key.
    #[test]
    fn plain_config_follows_php_line_for_line() {
        let ca = "-----BEGIN CERTIFICATE-----\nCA\n-----END CERTIFICATE-----\n";
        let config = json!({
            "description": "agent f2", "dev_mode": "tun", "protocol": "TCP4", "crypto": "AES-256-GCM", "digest": "SHA256",
            "reneg-sec": "", "hostname": "198.51.100.1,vpn.example", "local_port": "1194", "random_local_port": "1",
            "server_subject": {"CN": "srv", "C": "NZ"}, SUBJECT_ORDER: ["C", "CN"], "validate_server_cn": "1", "server_cert_is_srv": true,
            "mode": "server_tls_user", "auth_nocache": "0", "static_challenge": "1", "plain_config": "a\r\nb\n\nc",
            "server_ca_chain": ca, "client_cn": "ada", "client_crt": "-----BEGIN CERTIFICATE-----\nC\n-----END CERTIFICATE-----\n",
            "client_prv": "-----BEGIN PRIVATE KEY-----\nK\n-----END PRIVATE KEY-----\n", "tls": ossl::base64_encode(b"#k\n-----BEGIN OpenVPN Static key V1-----\nab\n-----END OpenVPN Static key V1-----\n"), "tlsmode": "auth",
        });
        let export = export(Template::Plain, config);
        assert_eq!(export.filename(), "agent_f2_ada.ovpn");
        let text = String::from_utf8(export.content().unwrap()).unwrap();
        let expected = [
            "dev tun", "persist-tun", "persist-key", "proto tcp4-client", "data-ciphers-fallback AES-256-GCM", "auth SHA256", "client",
            "resolv-retry infinite", "remote 198.51.100.1 1194 tcp4", "remote vpn.example 1194 tcp4", "lport 0",
            "verify-x509-name \"C=NZ, CN=srv\" subject", "remote-cert-tls server", "auth-user-pass", "static-challenge \"Enter OTP token:\" 1",
            "a", "b", "c", "<ca>", "-----BEGIN CERTIFICATE-----\nCA\n-----END CERTIFICATE-----\n", "</ca>", "<cert>", "-----BEGIN CERTIFICATE-----", "C",
            "-----END CERTIFICATE-----", "</cert>", "<key>", "-----BEGIN PRIVATE KEY-----", "K", "-----END PRIVATE KEY-----", "</key>", "<tls-auth>", "#k",
            "-----BEGIN OpenVPN Static key V1-----", "ab", "-----END OpenVPN Static key V1-----", "</tls-auth>", "key-direction 1",
        ]
        .join("\n");
        assert_eq!(text, expected);
    }

    #[test]
    fn crypt_v2_needs_a_client_key_and_names_follow_php() {
        let mut export = export(Template::Plain, json!({"protocol": "udp", "hostname": "h", "local_port": "1", "tls": "eA==", "tlsmode": "crypt-v2", "mode": ""}));
        assert_eq!(export.content(), Err("Failed to generate tls-crypt-v2 client key".to_string()));
        export.crypt_v2_client_key = Some("-----BEGIN OpenVPN tls-crypt-v2 client key-----\nzz\n-----END OpenVPN tls-crypt-v2 client key-----".into());
        let text = String::from_utf8(export.content().unwrap()).unwrap();
        assert!(text.ends_with("<tls-crypt-v2>\n-----BEGIN OpenVPN tls-crypt-v2 client key-----\nzz\n-----END OpenVPN tls-crypt-v2 client key-----\n</tls-crypt-v2>"));
        assert!(text.starts_with("dev tun\npersist-tun\npersist-key\nclient\nresolv-retry infinite\nremote h 1 udp"));
        assert_eq!(export.filename(), "openvpn.ovpn");
        export.template = Template::Viscosity;
        assert_eq!(export.filename(), "openvpn.visz");
        let (dir, files) = export.archive_files().unwrap();
        assert_eq!(dir, "Viscosity.visc");
        assert_eq!(files.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["ta.key", "config.conf"]);
        assert!(String::from_utf8_lossy(&files[1].1).starts_with("#-- Config Auto Generated for Viscosity --#\n#viscosity startonopen false\n#viscosity dhcp true\n#viscosity dnssupport true\ndev tun"));
        assert!(String::from_utf8_lossy(&files[1].1).ends_with("\ntls-crypt-v2 ta.key"));
    }

    #[test]
    fn archive_with_cryptoapi_ships_the_ca_file() {
        let export = export(
            Template::Archive,
            json!({"description": "x", "client_cn": "u-1", "cryptoapi": "1", "client_crt": "C", "server_ca_chain": "CA\n", "protocol": "udp", "hostname": "h", "local_port": "1", "mode": ""}),
        );
        let (dir, files) = export.archive_files().unwrap();
        assert_eq!(dir, "x_u_1");
        assert_eq!(files[0], ("x_u_1.crt".to_string(), b"CA\n".to_vec()));
        let conf = String::from_utf8_lossy(&files[1].1).to_string();
        assert!(conf.contains("cryptoapicert \"SUBJ:u-1\"\n") && conf.ends_with("\nca x_u_1.crt"));
        let zip = export.content();
        if Path::new("/usr/local/bin/zip").exists() || Path::new("/usr/bin/zip").exists() {
            assert!(zip.unwrap().starts_with(b"PK"));
        }
    }

    #[test]
    fn clean_cert_and_chain_follow_store() {
        assert_eq!(clean_cert("a\r\n\r\nb"), "a\nb\n");
        let document = Document::parse(
            "<opnsense><ca><refid>c2</refid><crt>MgoK</crt><caref>c1</caref></ca><ca><refid>c1</refid><crt>MQo=</crt><caref>c2</caref></ca></opnsense>",
        )
        .unwrap();
        assert_eq!(ca_chain(&document, "c2"), "2\n\n\n1\n");
    }
}
