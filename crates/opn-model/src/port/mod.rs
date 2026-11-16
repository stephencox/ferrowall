//! Feature ports. Each file is owned by one task. Do not edit another feature file.

mod alias;
mod auth;
mod dnsmasq;
mod firewall;
mod interfaces;
mod ipsec;
mod kea;
mod openvpn;
mod services;

/// Sibling values and optional catalogs. Unloaded catalogs are empty slices.
#[derive(Default)]
pub struct Context<'a> {
    /// The field's setters as written in the model XML (`IsDomain` → `Y`).
    pub params: &'a [(&'a str, &'a str)],
    pub siblings: &'a [(&'a str, &'a str)],
    pub multiple: bool,
    pub interface_keys: &'a [&'a str],
    pub group_ids: &'a [&'a str],
    pub user_ids: &'a [(&'a str, &'a str)],
    /// `ids list rulemetadata` keys such as `classtype.trojan-activity`. Empty skips the check.
    pub policy_rules: &'a [&'a str],
    /// Gateway names from `interface gateways list`. Empty skips the check.
    pub gateway_names: &'a [&'a str],
    /// Schedule names from `schedules/schedule`. Empty skips the check.
    pub schedule_names: &'a [&'a str],
    /// Privilege ids. Empty skips the check.
    pub privilege_names: &'a [&'a str],
    /// Alias names from the config. Empty skips nested-alias membership.
    pub alias_names: &'a [&'a str],
}


impl Context<'_> {
    /// A `Y`/`N` setter, PHP style (`strtoupper(trim($value)) === 'Y'`).
    pub fn flag(&self, name: &str) -> bool {
        self.params.iter().any(|(key, value)| *key == name && value.trim().eq_ignore_ascii_case("y"))
    }

    /// A setter's raw text.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.iter().find(|(key, _)| *key == name).map(|(_, value)| *value)
    }
}

/// `None` when this module does not own `type_name`.
/// `Some` is the list of validation messages. An empty list means the value is valid.
pub fn validate(type_name: &str, value: &str, ctx: &Context<'_>) -> Option<Vec<String>> {
    auth::validate(type_name, value, ctx)
        .or_else(|| firewall::validate(type_name, value, ctx))
        .or_else(|| interfaces::validate(type_name, value, ctx))
        .or_else(|| kea::validate(type_name, value, ctx))
        .or_else(|| alias::validate(type_name, value, ctx))
        .or_else(|| dnsmasq::validate(type_name, value, ctx))
        .or_else(|| ipsec::validate(type_name, value, ctx))
        .or_else(|| openvpn::validate(type_name, value, ctx))
        .or_else(|| services::validate(type_name, value, ctx))
}

/// `None` when this module does not own `type_name`.
/// `Some` is the value to store.
pub fn normalize(type_name: &str, value: &str, ctx: &Context<'_>) -> Option<String> {
    auth::normalize(type_name, value, ctx)
        .or_else(|| firewall::normalize(type_name, value, ctx))
        .or_else(|| interfaces::normalize(type_name, value, ctx))
        .or_else(|| kea::normalize(type_name, value, ctx))
        .or_else(|| alias::normalize(type_name, value, ctx))
        .or_else(|| dnsmasq::normalize(type_name, value, ctx))
        .or_else(|| ipsec::normalize(type_name, value, ctx))
        .or_else(|| openvpn::normalize(type_name, value, ctx))
        .or_else(|| services::normalize(type_name, value, ctx))
}
