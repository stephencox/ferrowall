//! `Trust/FieldTypes/CAsField.php`: each authority's certificate and key as text, the
//! certificate's subject and validity read into the item's fields, how often the config
//! refers to it (`refcount`), and `existing` for one that has its certificate.

use super::super::{Context, Field, FieldType};
use super::{apply, decoded, holders, is_refid, parse, set, text};
use crate::Error;

#[derive(Debug, Clone, Default)]
pub(super) struct CAsField;

impl FieldType for CAsField {
    fn class(&self) -> &'static str {
        r"OPNsense\Trust\FieldTypes\CAsField"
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
        let payloads: Vec<String> = items.iter().map(|(_, item)| decoded(item, "crt")).collect();
        let readable: Vec<String> = payloads
            .iter()
            .filter(|pem| !pem.is_empty())
            .cloned()
            .collect();
        let mut parsed = parse(ctx, &readable, &[]).x509.into_iter();
        for ((_, item), crt) in items.iter_mut().zip(payloads) {
            set(item, "crt_payload", &crt);
            if !crt.is_empty() {
                if let Some(found) = parsed.next().flatten() {
                    if let Some(fields) = found.get("parsed").and_then(|parsed| parsed.as_object())
                    {
                        apply(item, fields, ctx);
                    }
                }
            }
            let prv = decoded(item, "prv");
            set(item, "prv_payload", &prv);
            let refid = text(item, "refid");
            let refcount = if is_refid(&refid) {
                i64::try_from(holders(ctx.document, &refid).len()).unwrap_or(0) - 1
            } else {
                0
            };
            set(item, "refcount", &refcount.to_string());
            if !crt.is_empty() {
                set(item, "action", "existing");
            }
        }
        Ok(())
    }
}
