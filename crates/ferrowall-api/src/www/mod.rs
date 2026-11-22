//! Twins of the legacy pages' shared code in `/usr/local/www`: signing in and the CSRF
//! check every legacy page makes.

pub mod authgui;
pub mod crash_reporter;
pub mod csrf;
pub mod diag_authentication;
pub mod diag_backup;
pub mod firewall_nat_out;
pub mod firewall_nat_out_edit;
pub mod firewall_rule_lookup;
pub mod firewall_schedule;
pub mod firewall_schedule_edit;
pub mod firewall_scrub;
pub mod firewall_scrub_edit;
pub mod getserviceproviders;
pub mod interfaces;
pub mod interfaces_ppps;
pub mod interfaces_ppps_edit;
pub mod interfaces_wireless;
pub mod interfaces_wireless_edit;
pub mod legacy;
pub mod legacy_util;
pub mod status_wireless;
pub mod system_advanced_admin;
pub mod system_advanced_firewall;
pub mod system_advanced_misc;
pub mod system_authservers;
pub mod system_general;
