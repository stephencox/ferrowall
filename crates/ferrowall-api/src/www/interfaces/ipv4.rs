//! interfaces.php's IPv4 configuration types: static, the DHCP client (its basic, advanced
//! and file-override modes), and the PPP types, which keep only their type (their link is
//! edited on the Point-to-Point page).

use serde_json::{json, Map, Value};

use super::Form;
use crate::www::legacy::Visit;
use crate::www::legacy_util::{do_input_validation, empty, text};

/// The DHCP client's settings the save copies as posted, in the page's order.
const DHCP_FIELDS: &[&str] = &[
    "dhcphostname",
    "alias-address",
    "alias-subnet",
    "dhcprejectfrom",
    "adv_dhcp_pt_timeout",
    "adv_dhcp_pt_retry",
    "adv_dhcp_pt_select_timeout",
    "adv_dhcp_pt_reboot",
    "adv_dhcp_pt_backoff_cutoff",
    "adv_dhcp_pt_initial_interval",
    "adv_dhcp_pt_values",
    "adv_dhcp_send_options",
    "adv_dhcp_request_options",
    "adv_dhcp_required_options",
    "adv_dhcp_option_modifiers",
    "adv_dhcp_config_advanced",
    "adv_dhcp_config_file_override",
    "adv_dhcp_config_file_override_path",
];

/// The type's checks (the page's `switch ($pconfig['type'])`).
pub fn validate_type4(visit: &Visit, _name: &str, form: &Form, errors: &mut Vec<String>) {
    let posted = Value::Object(form.clone());
    match text(&posted, "type").as_str() {
        "staticv4" => do_input_validation(
            &posted,
            &[
                ("ipaddr", "IPv4 address"),
                ("subnet", "Subnet bit count"),
                ("gateway", "Gateway"),
            ],
            visit.catalog,
            errors,
        ),
        "dhcp" => {
            let advanced = !empty(form.get("adv_dhcp_config_advanced"))
                || !empty(form.get("adv_dhcp_config_file_override"));
            // userIsAdmin(): the page-all privilege.
            if advanced
                && !visit
                    .state
                    .acl()
                    .has_privilege(visit.doc, visit.user, "page-all", visit.remote)
            {
                errors.push(visit.catalog.gettext("Advanced options may only be edited by system administrators due to the increased possibility of privilege escalation.").to_string());
            }
            let path = text(&posted, "adv_dhcp_config_file_override_path");
            // file_exists(), read directly: it runs nothing.
            if !empty(form.get("adv_dhcp_config_file_override"))
                && !std::path::Path::new(&path).exists()
            {
                errors.push(ferrowall_model::sprintf(
                    visit
                        .catalog
                        .gettext("The DHCP override file \"%s\" does not exist."),
                    &[&path],
                ));
            }
        }
        _ => {}
    }
}

/// The type's settings in `$new_config` (the page's `switch ($pconfig['type'])`).
pub fn store_type4(form: &Form, new_config: &mut Map<String, Value>) {
    let posted = Value::Object(form.clone());
    let value = |key: &str| form.get(key).cloned().unwrap_or(Value::Null);
    let kind = text(&posted, "type");
    match kind.as_str() {
        "staticv4" => {
            new_config.insert("ipaddr".into(), value("ipaddr"));
            new_config.insert("subnet".into(), value("subnet"));
            if text(&posted, "gateway") != "none" {
                new_config.insert("gateway".into(), value("gateway"));
            }
        }
        "dhcp" => {
            new_config.insert("ipaddr".into(), json!("dhcp"));
            for key in DHCP_FIELDS {
                new_config.insert((*key).into(), value(key));
            }
            // "flipped in GUI on purpose"
            if empty(form.get("dhcpoverridemtu")) {
                new_config.insert("dhcphonourmtu".into(), json!(true));
            }
            if form
                .get("dhcpvlanprio")
                .is_some_and(|prio| !prio.is_null() && !text(&posted, "dhcpvlanprio").is_empty())
            {
                new_config.insert("dhcpvlanprio".into(), value("dhcpvlanprio"));
            }
        }
        "l2tp" | "ppp" | "pppoe" | "pptp" => {
            new_config.insert("ipaddr".into(), json!(kind));
        }
        _ => {}
    }
}
