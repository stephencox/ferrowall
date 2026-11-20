//! The server over HTTP: routing, sign-in, sessions and API authentication, each answer
//! compared with the stock GUI's recorded one (tools/goldens/http.sh).

mod api_auth;
mod auth_group_priv;
mod auth_user;
mod authenticators;
mod backup;
mod controller;
mod crash_reporter;
mod cron;
mod diag_authentication;
mod diag_backup;
mod diagnostics;
mod firmware;
mod gateways;
mod hasync;
mod initial_setup;
mod interfaces;
mod interfaces_assignment;
mod interfaces_devices;
mod interfaces_lagg;
mod interfaces_vlan;
mod lab;
mod language;
#[path = "../support/ldap_wire.rs"]
mod ldap_wire;
mod legacy;
mod legacy_readonly;
mod log;
mod login;
mod routes;
mod routing;
mod service;
mod session;
mod shell;
mod snapshots;
mod syslog;
mod system_advanced_admin;
mod system_advanced_misc;
mod system_authservers;
mod system_general;
mod trust_ca;
mod trust_ca_fixture;
mod trust_cert;
mod trust_crl;
mod trust_settings;
mod tunables;
