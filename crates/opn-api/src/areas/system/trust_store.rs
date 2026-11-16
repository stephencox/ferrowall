//! `OPNsense\Trust\Store` on the openssl command line. PHP calls the
//! openssl extension (`openssl_pkey_new`, `openssl_csr_new`,
//! `openssl_csr_sign`, `openssl_pkcs12_export`) with an `opnsense.cnf`
//! template; here the same template drives `openssl genpkey`, `req`,
//! `x509 -req` and `pkcs12`. User input only reaches openssl as an argument
//! vector, stdin, or a file in a private temp directory, never a shell.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Map, Value};

/// The template `_createSSLOptions` reads; the 26.7 copy is the fallback.
const TEMPLATE_PATH: &str = "/usr/local/etc/ssl/opnsense.cnf";
const TEMPLATE: &str = include_str!("../../../testdata/system/trust_opnsense.cnf");

/// `Store::$issuer_map` order is also `dn()` order: what `openssl_csr_new` writes.
pub(super) const DN_FIELDS: [(&str, &str); 7] = [
    ("country", "C"),
    ("state", "ST"),
    ("city", "L"),
    ("organization", "O"),
    ("organizationalunit", "OU"),
    ("email", "emailAddress"),
    ("commonname", "CN"),
];

/// The openssl binary: PHP's proc_open calls use `/usr/local/bin/openssl`
/// (the library the extension links), else the base system one.
fn binary() -> &'static str {
    ["/usr/local/bin/openssl", "/usr/bin/openssl"].into_iter().find(|path| Path::new(path).exists()).unwrap_or("openssl")
}

/// One openssl run: exit status, stdout bytes and stderr text.
pub(super) struct Exec {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl Exec {
    pub fn ok(&self) -> bool {
        self.status == 0
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// The openssl error lines, as `_addSSLErrors` joins `openssl_error_string()`.
    pub fn error(&self) -> String {
        let lines: Vec<&str> = self.stderr.lines().map(str::trim).filter(|line| !line.is_empty() && !line.contains("RAND_load_file") && !line.starts_with("Can't load")).collect();
        if lines.is_empty() {
            format!("openssl exited with status {}", self.status)
        } else {
            lines.join(" ")
        }
    }
}

/// Run openssl with `args`, feeding `input` on stdin. `HOME` points at the
/// work directory because the template reads `$ENV::HOME/.rnd`.
pub(super) fn exec(args: &[&str], input: &[u8], dir: &Path) -> Exec {
    let child = Command::new(binary())
        .args(args)
        .current_dir(dir)
        .env("HOME", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        return Exec { status: -1, stdout: Vec::new(), stderr: "unable to run openssl".into() };
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input);
    }
    match child.wait_with_output() {
        Ok(output) => Exec { status: output.status.code().unwrap_or(-1), stdout: output.stdout, stderr: String::from_utf8_lossy(&output.stderr).into_owned() },
        Err(err) => Exec { status: -1, stdout: Vec::new(), stderr: err.to_string() },
    }
}

/// A private scratch directory, removed on drop.
pub(super) struct Scratch(PathBuf);

impl Scratch {
    pub fn new() -> Result<Self, String> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let count = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("opn-trust-{}-{}-{}-{count}", std::process::id(), now.as_secs(), now.subsec_nanos()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).map_err(|err| err.to_string())?;
        Ok(Scratch(dir))
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn dir(&self) -> &Path {
        &self.0
    }

    /// Write a file and return its path as text for an argument.
    pub fn file(&self, name: &str, content: &[u8]) -> Result<String, String> {
        let path = self.path(name);
        std::fs::write(&path, content).map_err(|err| err.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    }

    pub fn arg(&self, name: &str) -> String {
        self.path(name).to_string_lossy().into_owned()
    }

    pub fn read(&self, name: &str) -> Result<String, String> {
        std::fs::read_to_string(self.path(name)).map_err(|err| err.to_string())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `proc_open` result as PHP returns it from `dumpX509`/`dumpCSR`/`dumpCRL`.
fn proc_json(args: &[&str], input: &str) -> Value {
    let Ok(scratch) = Scratch::new() else {
        return json!({"exit_status": -1, "stderr": "", "stdout": ""});
    };
    let run = exec(args, input.as_bytes(), scratch.dir());
    json!({"exit_status": run.status, "stderr": run.stderr, "stdout": run.text()})
}

/// `Store::dumpX509`: `openssl x509 -fingerprint -sha256 -text`.
pub(super) fn dump_x509(pem: &str) -> Value {
    proc_json(&["x509", "-fingerprint", "-sha256", "-text"], pem)
}

/// `Store::dumpCSR`: `openssl req -text -noout`.
pub(super) fn dump_csr(pem: &str) -> Value {
    proc_json(&["req", "-text", "-noout"], pem)
}

/// `Store::dumpCRL`: `openssl crl -fingerprint -sha256 -text`.
pub(super) fn dump_crl(pem: &str) -> Value {
    proc_json(&["crl", "-fingerprint", "-sha256", "-text"], pem)
}

/// `Store::verify`: `openssl verify` against the local trust store.
pub(super) fn verify(pem: &str) -> Exec {
    match Scratch::new() {
        Ok(scratch) => exec(&["verify"], pem.as_bytes(), scratch.dir()),
        Err(message) => Exec { status: -1, stdout: Vec::new(), stderr: message },
    }
}

/// Whether openssl reads `pem` as a private key (`openssl_pkey_get_private`).
pub(super) fn private_key_ok(pem: &str) -> bool {
    Scratch::new().is_ok_and(|scratch| exec(&["pkey", "-noout", "-passin", "pass:"], pem.as_bytes(), scratch.dir()).ok())
}

/// `openssl_x509_check_private_key`: the certificate's public key is the key's.
pub(super) fn key_matches(crt: &str, prv: &str) -> bool {
    let Ok(scratch) = Scratch::new() else { return false };
    let from_cert = exec(&["x509", "-noout", "-pubkey"], crt.as_bytes(), scratch.dir());
    let from_key = exec(&["pkey", "-pubout", "-passin", "pass:"], prv.as_bytes(), scratch.dir());
    from_cert.ok() && from_key.ok() && from_cert.stdout == from_key.stdout
}

/// `_createSSLOptions`: the template with each `###OPNsense:<tag>###`
/// placeholder replaced by `<tag> = <value>` (CR/LF removed).
pub(super) fn ssl_config(extns: &[(String, String)]) -> String {
    let mut template = std::fs::read_to_string(TEMPLATE_PATH).unwrap_or_else(|_| TEMPLATE.to_string());
    for (tag, value) in extns {
        let line = format!("{tag} = {}", value.replace(['\r', '\n'], ""));
        template = template.replace(&format!("###OPNsense:{tag}###"), &line);
    }
    template
}

/// `-subj` text for an ordered (short name, value) list; `\`, `/` and `+`
/// are escaped so a value cannot start another attribute.
pub(super) fn subject_arg(dn: &[(String, String)]) -> String {
    let mut out = String::new();
    for (key, value) in dn {
        out.push('/');
        out.push_str(key);
        out.push('=');
        for ch in value.chars() {
            if matches!(ch, '\\' | '/' | '+') {
                out.push('\\');
            }
            out.push(ch);
        }
    }
    if out.is_empty() {
        out.push('/');
    }
    out
}

/// What a certificate is made with (`_createSSLOptions` arguments).
pub(super) struct Options<'a> {
    pub key_type: &'a str,
    pub lifetime: &'a str,
    pub digest: &'a str,
    /// The template section: `usr_cert`, `server_cert`, `v3_ca`, `v3_req`, ...
    pub section: &'a str,
    pub extns: &'a [(String, String)],
}

impl Options<'_> {
    fn digest_arg(&self) -> String {
        format!("-{}", if self.digest.is_empty() { "sha256" } else { self.digest })
    }

    fn days(&self) -> String {
        let days: i64 = self.lifetime.trim().parse().unwrap_or(0);
        days.to_string()
    }
}

/// The authority that signs: its certificate, key and the serial to use
/// (`(int)$ca->serial + 1`, stored back by the caller).
pub(super) struct Authority {
    pub crt: String,
    pub prv: String,
    pub serial: i64,
}

/// `openssl_pkey_new`: RSA for a numeric `key_type`, else that EC curve.
fn new_key(scratch: &Scratch, key_type: &str) -> Result<String, String> {
    let out = scratch.arg("key.pem");
    let run = if !key_type.is_empty() && key_type.chars().all(|ch| ch.is_ascii_digit()) {
        exec(&["genpkey", "-algorithm", "RSA", "-pkeyopt", &format!("rsa_keygen_bits:{key_type}"), "-out", &out], b"", scratch.dir())
    } else {
        exec(&["genpkey", "-algorithm", "EC", "-pkeyopt", &format!("ec_paramgen_curve:{key_type}"), "-pkeyopt", "ec_param_enc:named_curve", "-out", &out], b"", scratch.dir())
    };
    if !run.ok() {
        return Err(run.error());
    }
    scratch.read("key.pem")
}

/// `openssl_csr_new($dn, $key, $args)`: `v3_req` is a request template
/// (`req_extensions`), every other section only matters when signing.
fn new_csr(scratch: &Scratch, options: &Options<'_>, dn: &[(String, String)]) -> Result<String, String> {
    let config = scratch.file("openssl.cnf", ssl_config(options.extns).as_bytes())?;
    let subject = subject_arg(dn);
    let (key, out, digest) = (scratch.arg("key.pem"), scratch.arg("req.csr"), options.digest_arg());
    let mut args = vec!["req", "-new", "-batch", "-utf8", "-key", &key, "-out", &out, "-config", &config, "-subj", &subject, &digest];
    if options.section == "v3_req" {
        args.extend(["-reqexts", "v3_req"]);
    }
    let run = exec(&args, b"", scratch.dir());
    if !run.ok() {
        return Err(run.error());
    }
    scratch.read("req.csr")
}

/// `_signCert`: sign `req.csr` with the authority, or self-sign with
/// `key.pem` (serial 0), adding the template section's extensions.
fn sign(scratch: &Scratch, options: &Options<'_>, authority: Option<&Authority>) -> Result<String, String> {
    let config = scratch.file("openssl.cnf", ssl_config(options.extns).as_bytes())?;
    let (csr, out, days, digest) = (scratch.arg("req.csr"), scratch.arg("crt.pem"), options.days(), options.digest_arg());
    let section = if options.section == "v3_req" { "usr_cert" } else { options.section };
    let mut args: Vec<String> = ["x509", "-req", "-in", &csr, "-out", &out, "-days", &days, &digest, "-extfile", &config, "-extensions", section].iter().map(|arg| arg.to_string()).collect();
    match authority {
        Some(authority) => {
            args.extend(["-CA".into(), scratch.file("ca.crt", authority.crt.as_bytes())?, "-CAkey".into(), scratch.file("ca.key", authority.prv.as_bytes())?]);
            args.extend(["-set_serial".into(), authority.serial.to_string()]);
        }
        None => args.extend(["-signkey".into(), scratch.arg("key.pem"), "-set_serial".into(), "0".into()]),
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let run = exec(&refs, b"", scratch.dir());
    if !run.ok() {
        return Err(run.error());
    }
    scratch.read("crt.pem")
}

/// What `Store::createCert` returns on success.
pub(super) struct Created {
    pub crt: String,
    pub csr: String,
    pub prv: String,
}

/// `Store::createCert`: a new key and request, then signed by `authority`,
/// self-signed (`Some(None)`), or returned as a CSR (`None`, external).
pub(super) fn create_cert(options: &Options<'_>, dn: &[(String, String)], signer: Option<Option<&Authority>>) -> Result<Created, String> {
    let scratch = Scratch::new()?;
    let prv = new_key(&scratch, options.key_type)?;
    let csr = new_csr(&scratch, options, dn)?;
    match signer {
        Some(authority) => Ok(Created { crt: sign(&scratch, options, authority)?, csr: String::new(), prv }),
        None => Ok(Created { crt: String::new(), csr, prv }),
    }
}

/// `Store::signCert`: sign a posted CSR with an authority.
pub(super) fn sign_csr(options: &Options<'_>, csr: &str, authority: &Authority) -> Result<String, String> {
    let scratch = Scratch::new()?;
    scratch.file("req.csr", csr.as_bytes())?;
    sign(&scratch, options, Some(authority))
}

/// `Store::reIssueCert`: a new request for `dn` with the existing key, signed by the authority.
pub(super) fn reissue(options: &Options<'_>, dn: &[(String, String)], prv: &str, authority: &Authority) -> Result<String, String> {
    let scratch = Scratch::new()?;
    scratch.file("key.pem", prv.as_bytes())?;
    new_csr(&scratch, options, dn)?;
    sign(&scratch, options, Some(authority))
}

/// `Store::getPKCS12`: the certificate, its key and the authority chain,
/// encrypted with `passphrase` (empty allowed), `friendly_name` when set.
pub(super) fn pkcs12(crt: &str, prv: &str, friendly_name: &str, passphrase: &str, chain: &[String]) -> Result<Vec<u8>, String> {
    let scratch = Scratch::new()?;
    let mut args = vec!["pkcs12".to_string(), "-export".into(), "-in".into(), scratch.file("crt.pem", crt.as_bytes())?, "-inkey".into(), scratch.file("key.pem", prv.as_bytes())?];
    if !friendly_name.is_empty() {
        args.extend(["-name".into(), friendly_name.to_string()]);
    }
    if !chain.is_empty() {
        args.extend(["-certfile".into(), scratch.file("chain.pem", chain.join("\n").as_bytes())?]);
    }
    args.extend(["-passout".into(), "stdin".into(), "-out".into(), scratch.arg("out.p12")]);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let run = exec(&refs, format!("{passphrase}\n").as_bytes(), scratch.dir());
    if !run.ok() {
        return Err(run.error());
    }
    std::fs::read(scratch.path("out.p12")).map_err(|err| err.to_string())
}

/// A distinguished name: (short name, value) pairs in certificate order.
pub(super) type Name = Vec<(String, String)>;

/// The `label=` block of `-nameopt sep_multiline` output as a [`Name`].
fn name_pairs(text: &str, label: &str) -> Name {
    let mut pairs = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if !line.starts_with(' ') {
            inside = line.trim_end() == format!("{label}=");
            continue;
        }
        if inside {
            if let Some((key, value)) = line.trim().split_once('=') {
                pairs.push((key.to_string(), value.to_string()));
            }
        }
    }
    pairs
}

const NAME_OPT: &str = "sep_multiline,sname,utf8,-esc_msb";

/// Subject and issuer of a certificate (`openssl_x509_parse` subject/issuer arrays).
pub(super) fn x509_names(pem: &str) -> Option<(Name, Name)> {
    let scratch = Scratch::new().ok()?;
    let run = exec(&["x509", "-noout", "-subject", "-issuer", "-nameopt", NAME_OPT], pem.as_bytes(), scratch.dir());
    if !run.ok() {
        return None;
    }
    let text = run.text();
    Some((name_pairs(&text, "subject"), name_pairs(&text, "issuer")))
}

/// `Store::parseCSR`: subject fields of a request plus `name` (`/K=V...`).
pub(super) fn parse_csr(pem: &str) -> Option<Map<String, Value>> {
    let scratch = Scratch::new().ok()?;
    let run = exec(&["req", "-noout", "-subject", "-nameopt", NAME_OPT], pem.as_bytes(), scratch.dir());
    if !run.ok() {
        return None;
    }
    let pairs = name_pairs(&run.text(), "subject");
    let mut result = Map::new();
    result.insert("name".into(), json!(pairs.iter().map(|(key, value)| format!("/{key}={value}")).collect::<String>()));
    for (target, key) in DN_FIELDS {
        if let Some((_, value)) = pairs.iter().rev().find(|(name, _)| name == key).filter(|(_, value)| !value.is_empty()) {
            result.insert(target.into(), json!(value));
        }
    }
    Some(result)
}

/// `Cert::compare_issuer`: every subject value of the authority occurs in the issuer.
pub(super) fn subject_within(subject: &[(String, String)], issuer: &[(String, String)]) -> bool {
    subject.iter().all(|(_, value)| issuer.iter().any(|(_, other)| other == value))
}

pub(super) fn encode_b64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

/// `base64_decode` (non-alphabet bytes skipped) as text.
pub(super) fn decode_b64(text: &str) -> String {
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0;
    for ch in text.bytes() {
        let value = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dn(cn: &str) -> Vec<(String, String)> {
        vec![("C".into(), "NL".into()), ("ST".into(), "Zuid/Holland".into()), ("O".into(), "a+b".into()), ("CN".into(), cn.into())]
    }

    #[test]
    fn subjects_escape_separators() {
        assert_eq!(subject_arg(&dn("x")), "/C=NL/ST=Zuid\\/Holland/O=a\\+b/CN=x");
        assert_eq!(subject_arg(&[]), "/");
    }

    #[test]
    fn template_placeholders_take_the_extensions() {
        let config = ssl_config(&[("subjectAltName".into(), "DNS:a,\r\nIP:10.0.0.1".into())]);
        assert!(config.contains("subjectAltName = DNS:a,IP:10.0.0.1"), "{config}");
        assert!(config.contains("###OPNsense:authorityInfoAccess###"));
        assert!(config.contains("[ server_cert ]"));
    }

    #[test]
    fn create_sign_reissue_and_export() {
        let ca_opts = Options { key_type: "prime256v1", lifetime: "30", digest: "sha256", section: "v3_ca", extns: &[] };
        let ca = create_cert(&ca_opts, &[("CN".into(), "lab-ca".into())], Some(None)).expect("ca");
        assert!(ca.crt.contains("BEGIN CERTIFICATE") && ca.prv.contains("PRIVATE KEY"));
        let authority = Authority { crt: ca.crt.clone(), prv: ca.prv.clone(), serial: 7 };
        let alt = vec![("subjectAltName".to_string(), "DNS:fw.lab,IP:10.0.0.1".to_string())];
        let server = Options { key_type: "2048", lifetime: "397", digest: "sha256", section: "server_cert", extns: &alt };
        let made = create_cert(&server, &dn("fw.lab"), Some(Some(&authority))).expect("signed");
        let parsed = super::super::trust::parse_x509(&made.crt).expect("parse");
        assert_eq!(parsed["commonname"], "fw.lab");
        assert_eq!(parsed["state"], "Zuid/Holland");
        assert_eq!(parsed["cert_type"], "server_cert");
        assert_eq!(parsed["altnames_dns"], "fw.lab");
        assert_eq!(parsed["serialNumber"], "07");
        let (subject, issuer) = x509_names(&made.crt).expect("names");
        assert_eq!(subject[1], ("ST".to_string(), "Zuid/Holland".to_string()));
        assert_eq!(issuer, vec![("CN".to_string(), "lab-ca".to_string())]);
        let (ca_subject, _) = x509_names(&ca.crt).unwrap();
        assert!(subject_within(&ca_subject, &issuer));
        assert!(!subject_within(&subject, &issuer));
        assert!(key_matches(&made.crt, &made.prv));
        assert!(!key_matches(&made.crt, &ca.prv));

        // External: a CSR (with the v3_req extensions) and its key, no certificate.
        let request = Options { section: "v3_req", ..server };
        let external = create_cert(&request, &dn("ext.lab"), None).expect("csr");
        assert!(external.crt.is_empty() && external.csr.contains("CERTIFICATE REQUEST"));
        let csr = parse_csr(&external.csr).expect("csr parse");
        assert_eq!(csr["name"], "/C=NL/ST=Zuid/Holland/O=a+b/CN=ext.lab");
        assert_eq!(csr["commonname"], "ext.lab");
        let dumped = dump_csr(&external.csr);
        assert_eq!(dumped["exit_status"], 0);
        assert!(dumped["stdout"].as_str().unwrap().contains("Requested Extensions"), "{dumped}");

        // Sign that CSR as a client certificate.
        let client = Options { key_type: "2048", lifetime: "10", digest: "sha512", section: "usr_cert", extns: &[] };
        let signed = sign_csr(&client, &external.csr, &Authority { serial: 8, ..authority }).expect("sign csr");
        let parsed = super::super::trust::parse_x509(&signed).unwrap();
        assert_eq!(parsed["cert_type"], "usr_cert");
        assert_eq!(parsed["serialNumber"], "08");
        assert!(key_matches(&signed, &external.prv));

        // Reissue keeps the key.
        let authority = Authority { crt: ca.crt.clone(), prv: ca.prv.clone(), serial: 9 };
        let again = reissue(&server, &dn("fw2.lab"), &made.prv, &authority).expect("reissue");
        assert!(key_matches(&again, &made.prv));
        assert_eq!(super::super::trust::parse_x509(&again).unwrap()["commonname"], "fw2.lab");

        // PKCS#12 with the chain, readable with the passphrase.
        let p12 = pkcs12(&made.crt, &made.prv, "fw cert", "s3cret", std::slice::from_ref(&ca.crt)).expect("p12");
        let scratch = Scratch::new().unwrap();
        let info = exec(&["pkcs12", "-passin", "pass:s3cret", "-nokeys"], &p12, scratch.dir());
        assert!(info.ok(), "{}", info.stderr);
        let text = info.text();
        assert!(text.contains("friendlyName: fw cert") && text.matches("BEGIN CERTIFICATE").count() == 2, "{text}");
        assert!(pkcs12(&made.crt, "", "", "", &[]).is_err());

        let dump = dump_x509(&made.crt);
        assert!(dump["stdout"].as_str().unwrap().contains("sha256 Fingerprint="), "{dump}");
        assert!(private_key_ok(&made.prv) && !private_key_ok("nope"));
    }

    #[test]
    fn base64_round_trip() {
        let text = "-----BEGIN X-----\nabc\n";
        assert_eq!(decode_b64(&encode_b64(text.as_bytes())), text);
        assert_eq!(encode_b64(b"ab"), "YWI=");
    }
}
