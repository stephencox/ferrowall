//! `Diagnostics/FieldTypes/HostField.php`: a packet capture's host filter, addresses,
//! networks and MAC addresses joined by `and`, `or` and `not`, separated by spaces.

use super::super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{php, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct HostField;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Net,
    And,
    Or,
    Not,
}

/// The callback's messages for `data`: each part that is no token, or else each token out of
/// place.
fn messages(data: &str, catalog: &crate::gettext::Catalog) -> Vec<String> {
    let parts: Vec<&str> = data.split(' ').filter(|part| !part.is_empty()).collect();
    let mut tokens = Vec::with_capacity(parts.len());
    let mut invalid = Vec::new();
    for part in &parts {
        if php::is_ip_address(part) || php::is_subnet(part) || php::filter_mac(part) {
            tokens.push(Token::Net);
        } else {
            match part.to_ascii_lowercase().as_str() {
                "and" => tokens.push(Token::And),
                "or" => tokens.push(Token::Or),
                "not" => tokens.push(Token::Not),
                _ => invalid.push(php::sprintf(catalog.gettext("invalid token %s"), &[part])),
            }
        }
    }
    if !invalid.is_empty() {
        return invalid;
    }
    let unexpected = catalog.gettext("unexpected token at %d (%s)");
    (0..tokens.len())
        .filter(|&at| {
            let this = tokens[at];
            let previous = at.checked_sub(1).map(|before| tokens[before]);
            let next = tokens.get(at + 1).copied();
            let joins = matches!(this, Token::And | Token::Or);
            (this == Token::Net && previous == Some(Token::Net))
                || (this == Token::Not && next != Some(Token::Net))
                || (joins && previous != Some(Token::Net))
                || (joins && !matches!(next, Some(Token::Net | Token::Not)))
        })
        .map(|at| {
            unexpected
                .replacen("%d", &at.to_string(), 1)
                .replacen("%s", parts[at], 1)
        })
        .collect()
}

impl FieldType for HostField {
    fn class(&self) -> &'static str {
        r"OPNsense\Diagnostics\FieldTypes\HostField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    /// `$internalIsContainer = false`.
    fn is_container(&self) -> bool {
        false
    }

    fn configure(&mut self, _setter: &str, _data: &OptionData) -> Result<bool, Error> {
        Ok(false)
    }

    /// Checked only with a value (`$this->internalValue != null`).
    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        vec![Validator::Callback {
            messages: messages(&state.value, ctx.catalog),
        }]
    }
}
