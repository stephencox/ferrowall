//! `Kea/FieldTypes/KeaPoolsField.php`: a subnet's pools, one per line, each a range
//! (`first-last`) or a subnet.

use super::super::{Context, FieldState, FieldType};
use crate::fields::hostname_field::php_trim;
use crate::firewall::util::{cidr_to_range, is_ip_address, is_ip_in_cidr, is_subnet};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct KeaPoolsField;

/// `getValues()`: the lines that aren't empty.
fn values(value: &str) -> impl Iterator<Item = &str> {
    value.split('\n').filter(|line| !line.is_empty())
}

/// `checkSubnet($subnet)`: each pool once per end that falls outside `subnet` (a pool with
/// both ends outside is listed twice, as PHP lists it).
pub fn check_subnet(value: &str, subnet: &str) -> Vec<String> {
    let mut invalid = Vec::new();
    for pool in values(value) {
        let ends: Vec<String> = if is_subnet(pool) {
            cidr_to_range(pool)
                .map(|(first, last)| vec![first, last])
                .unwrap_or_default()
        } else {
            pool.split('-').map(str::to_string).collect()
        };
        for end in ends {
            if !is_ip_in_cidr(php_trim(&end), subnet) {
                invalid.push(pool.to_string());
            }
        }
    }
    invalid
}

impl FieldType for KeaPoolsField {
    fn class(&self) -> &'static str {
        r"OPNsense\Kea\FieldTypes\KeaPoolsField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, _setter: &str, _data: &OptionData) -> Result<bool, Error> {
        Ok(false)
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let format = ctx
            .catalog
            .gettext("Entry \"%s\" is not a valid range or subnet.");
        let messages = state
            .value
            .split('\n')
            .filter(|entry| !entry.is_empty())
            .filter(|entry| {
                let parts: Vec<&str> = entry.split('-').collect();
                let valid = match parts.as_slice() {
                    [first, last] => {
                        is_ip_address(php_trim(first)) && is_ip_address(php_trim(last))
                    }
                    [subnet] => is_subnet(subnet),
                    _ => false,
                };
                !valid
            })
            .map(|entry| crate::php::sprintf(format, &[entry]))
            .collect();
        vec![Validator::Callback { messages }]
    }
}
