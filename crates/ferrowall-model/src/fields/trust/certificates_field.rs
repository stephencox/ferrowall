//! `Trust/FieldTypes/CertificatesField.php`: each certificate's certificate, signing
//! request and key as text, its subject and validity read in (from the certificate, else the
//! request), what can be done with it (`action`), whether something other than a user or
//! the certificate list refers to it (`in_use`), and whether a user has its common name
//! (`is_user`).
//!
//! `getStaticChildren()`'s externally provided certificates (`system trust ext_sources`)
//! are not listed yet: Certificates (the next part of the plan) lists them.

use super::super::{Context, Field, FieldType};
use super::{apply, decoded, holders, is_refid, parse, set, text};
use crate::Error;

#[derive(Debug, Clone, Default)]
pub(super) struct CertificatesField;

/// `$node->action` from what the item holds.
fn action(csr: &str, crt: &str, prv: &str) -> Option<&'static str> {
    if !csr.is_empty() && !prv.is_empty() {
        Some("import_csr")
    } else if !csr.is_empty() {
        Some("sign_csr")
    } else if !crt.is_empty() && !prv.is_empty() {
        Some("reissue")
    } else if !crt.is_empty() {
        Some("manual")
    } else {
        None
    }
}

/// Whether one of the places holding the refid counts as a use: anything but a user's
/// certificate list (`system.user`) and the certificate list itself (`cert`), each named
/// by its holder's parent and grandparent, as the field's xpath walk names them.
fn in_use(ancestors: &[String]) -> bool {
    // `ancestors` runs root first; the walk takes the holder's parent, then its parent while
    // that has a parent of its own, at most two names.
    let mut names: Vec<&str> = Vec::new();
    let mut at = ancestors.len();
    while at > 0 && names.len() < 2 {
        at -= 1;
        names.push(&ancestors[at]);
        if at < 2 {
            break;
        }
    }
    let path: Vec<&str> = names.into_iter().rev().collect();
    let path = path.join(".");
    !path.is_empty() && path != "system.user" && path != "cert"
}

impl FieldType for CertificatesField {
    fn class(&self) -> &'static str {
        r"OPNsense\Trust\FieldTypes\CertificatesField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn is_container(&self) -> bool {
        true
    }

    fn is_array(&self) -> bool {
        true
    }

    fn post_load_items(
        &mut self,
        items: &mut Vec<(String, Field)>,
        ctx: &Context,
    ) -> Result<(), Error> {
        let usernames: Vec<String> = ctx
            .document
            .root
            .child("system")
            .into_iter()
            .flat_map(|system| system.children_named("user"))
            .filter_map(|user| user.child("name").map(crate::Element::text))
            .collect();
        let payloads: Vec<(String, String)> = items
            .iter()
            .map(|(_, item)| (decoded(item, "crt"), decoded(item, "csr")))
            .collect();
        let x509: Vec<String> = payloads
            .iter()
            .filter(|(crt, _)| !crt.is_empty())
            .map(|(crt, _)| crt.clone())
            .collect();
        let csr: Vec<String> = payloads
            .iter()
            .filter(|(crt, csr)| crt.is_empty() && !csr.is_empty())
            .map(|(_, csr)| csr.clone())
            .collect();
        let parsed = parse(ctx, &x509, &csr);
        let (mut x509, mut csr) = (parsed.x509.into_iter(), parsed.csr.into_iter());
        for ((_, item), (crt, request)) in items.iter_mut().zip(payloads) {
            set(item, "csr_payload", &request);
            set(item, "crt_payload", &crt);
            let payload = if !crt.is_empty() {
                x509.next()
                    .flatten()
                    .and_then(|found| found.get("parsed").cloned())
            } else if !request.is_empty() {
                csr.next().flatten()
            } else {
                None
            };
            if let Some(fields) = payload.as_ref().and_then(|payload| payload.as_object()) {
                apply(item, fields, ctx);
            }
            let prv = decoded(item, "prv");
            set(item, "prv_payload", &prv);
            if let Some(action) = action(&request, &crt, &prv) {
                set(item, "action", action);
            }
            let refid = text(item, "refid");
            if is_refid(&refid)
                && holders(ctx.document, &refid)
                    .iter()
                    .any(|ancestors| in_use(ancestors))
            {
                set(item, "in_use", "1");
            }
            let commonname = text(item, "commonname");
            set(
                item,
                "is_user",
                if usernames.contains(&commonname) {
                    "1"
                } else {
                    "0"
                },
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::in_use;

    fn path(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    /// The refid's holders as the field's walk names them: `<opnsense><system><webgui>
    /// <ssl-certref>` is `system.webgui`, a user's `system.user`, the list's own `cert`, a
    /// revocation list's `crl.cert`.
    #[test]
    fn only_users_and_the_list_itself_are_no_use() {
        assert!(in_use(&path(&["opnsense", "system", "webgui"])));
        assert!(!in_use(&path(&["opnsense", "system", "user"])));
        assert!(!in_use(&path(&["opnsense", "cert"])));
        assert!(in_use(&path(&["opnsense", "crl", "cert"])));
        assert!(in_use(&path(&[
            "opnsense",
            "OPNsense",
            "IPsec",
            "Connections",
            "remote"
        ])));
    }
}
