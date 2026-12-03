//! System: Trust: the helper, and the Authorities, Certificates and Revocation controllers.

pub mod ca;
pub mod cert;
pub mod crl;
pub mod helper;
pub mod settings;

pub fn routes(api: &mut crate::mvc::router::Endpoints) {
    ca::routes(api);
    cert::routes(api);
    crl::routes(api);
    settings::routes(api);
}

/// `Store::splitCerts()`: the PEM blocks of `text` (trimmed), each from its BEGIN line to
/// the END line of the same label, and every run of anything else between them, in order.
/// A newline between two certificates is a section of its own, as PHP counts it.
pub(crate) fn split_certs(text: &str) -> Vec<&str> {
    const BEGIN: &str = "-----BEGIN ";
    let text = text.trim();
    let mut sections = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        if let Some(block) = pem_block(rest) {
            sections.push(&rest[..block]);
            at += block;
            continue;
        }
        // `(?:(?!-----BEGIN ).)+`: up to the next BEGIN, none at a BEGIN that didn't close.
        let run = rest[1..].find(BEGIN).map_or(rest.len(), |next| next + 1);
        if rest.starts_with(BEGIN) {
            at += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        }
        sections.push(&rest[..run]);
        at += run;
    }
    sections
}

/// The length of the PEM block `text` starts with: `-----BEGIN <label>-----` (the label
/// `[A-Z0-9][A-Z0-9 .-]*`, longest first), anything, then `-----END <label>-----`.
fn pem_block(text: &str) -> Option<usize> {
    let after = text.strip_prefix("-----BEGIN ")?;
    let allowed = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || " .-".contains(c);
    if !after.starts_with(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit()) {
        return None;
    }
    let longest = after.find(|c: char| !allowed(c)).unwrap_or(after.len());
    (1..=longest).rev().find_map(|length| {
        let label = &after[..length];
        let body = after[length..].strip_prefix("-----")?;
        let end = format!("-----END {label}-----");
        let found = body.find(&end)?;
        Some(text.len() - body.len() + found + end.len())
    })
}

#[cfg(test)]
mod tests {
    use super::split_certs;

    const CERT: &str = "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----";
    const KEY: &str = "-----BEGIN PRIVATE KEY-----\nMIIE\n-----END PRIVATE KEY-----";

    #[test]
    fn split_certs_counts_sections_as_php_does() {
        assert_eq!(split_certs(&format!("\n{CERT}\n")), vec![CERT]);
        assert_eq!(split_certs(&format!("{CERT}\n{CERT}")).len(), 3);
        assert_eq!(split_certs(&format!("{CERT}{KEY}")), vec![CERT, KEY]);
        assert_eq!(split_certs("text only"), vec!["text only"]);
        assert_eq!(split_certs("").len(), 0);
        // A block whose END names another label isn't one: the text before the next BEGIN.
        let open = "-----BEGIN CERTIFICATE-----\nMIIB\n-----END OTHER-----";
        assert_eq!(split_certs(open), vec![&open[1..]]);
    }
}
