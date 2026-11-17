//! `FieldTypes/CertificateField.php`: a certificate, CA or CRL from the trust store, by
//! `refid`. CAs that only sign OCSP responses are left out.

use serde_json::Value;

use super::base_list_field::{as_choices, labels, natcasesort, Listed};
use super::{setter_text, Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Element, Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct CertificateField {
    listed: Listed,
    /// The root element listed: `cert`, `ca` or `crl`.
    kind: &'static str,
}

impl Default for CertificateField {
    fn default() -> CertificateField {
        CertificateField {
            listed: Listed::default(),
            kind: "cert",
        }
    }
}

impl FieldType for CertificateField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\CertificateField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        if setter != "type" {
            return Ok(self.listed.list.configure(setter, data));
        }
        self.kind = match setter_text(data).trim().to_ascii_lowercase().as_str() {
            "ca" => "ca",
            "crl" => "crl",
            _ => "cert",
        };
        Ok(true)
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let text = |element: &Element, name: &str| {
            element.child(name).map(Element::text).unwrap_or_default()
        };
        let mut options = labels(
            ctx.document
                .root
                .children_named(self.kind)
                .filter(|cert| !(self.kind == "ca" && text(cert, "x509_extensions") == "ocsp"))
                .map(|cert| (text(cert, "refid"), text(cert, "descr"))),
        );
        natcasesort(&mut options);
        self.listed.options = as_choices(options);
        Ok(())
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.listed.node_data(state, ctx.catalog)
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        self.listed.description(state)
    }

    fn default_message(&self) -> &'static str {
        "Please select a valid certificate from the list."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.listed
            .validators(state, ctx.catalog.gettext(self.default_message()))
    }
}
