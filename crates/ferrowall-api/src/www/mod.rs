//! Twins of the legacy pages' shared code in `/usr/local/www`: signing in and the CSRF
//! check every legacy page makes.

pub mod authgui;
pub mod crash_reporter;
pub mod csrf;
pub mod diag_authentication;
pub mod diag_backup;
pub mod firewall_schedule;
pub mod firewall_schedule_edit;
pub mod firewall_scrub;
pub mod firewall_scrub_edit;
pub mod getserviceproviders;
pub mod interfaces;
mod interfaces_common;
pub mod interfaces_ppps;
pub mod interfaces_ppps_edit;
pub mod legacy;
pub mod legacy_util;
pub mod services_ntpd;
pub mod services_ntpd_gps;
pub mod services_ntpd_pps;
pub mod services_opendns;
pub mod status_wireless;
pub mod system_advanced_admin;
pub mod system_advanced_firewall;
pub mod system_advanced_misc;
pub mod system_authservers;
pub mod system_general;
pub mod system_usermanager_passwordmg;
