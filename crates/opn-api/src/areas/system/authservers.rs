//! System: Access: Servers (`system_authservers.php`, with the LDAP container
//! picker `system_usermanager_settings_ldapacpicker.php`) and Access: Tester
//! (`diag_authentication.php`). Both are legacy pages, so the API is this
//! port's own (`/api/auth/server/...`); what it reads and writes in
//! config.xml, and how it authenticates, follows the PHP pages and the
//! `OPNsense\Auth` connectors (`AuthenticationFactory`, `LDAP`, `Radius`,
//! `Local`, `LocalTOTP`, `LDAPTOTP`, `Voucher`).
//!
//! Authentication runs here: local passwords through `password_verify`
//! (`openssl passwd -6` for `$6$` hashes, `php` for bcrypt), TOTP with
//! HMAC-SHA1, LDAP through the OpenLDAP client (`ldapsearch`,
//! which back PHP's ldap extension), RADIUS PAP and MS-CHAPv2 over UDP and vouchers through
//! `sqlite3`. RADIUS MS-CHAPv2 lives in `mschap`.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::{configd_text, configdp, reply, value_text};
use crate::areas::Request;
use crate::App;

/// One pluggable field of a connector (`getConfigurationOptions`).
struct Plug {
    name: &'static str,
    label: &'static str,
    kind: &'static str,
    default: Option<&'static str>,
    options: &'static [(&'static str, &'static str)],
    help: &'static str,
    check: fn(Option<&Value>) -> Option<&'static str>,
}

/// A connector type with a description (`listConfigOptions`), in the order
/// PHP's glob over `library/OPNsense/Auth/*.php` finds them.
struct Kind {
    name: &'static str,
    description: &'static str,
    fields: Vec<Plug>,
}

fn no_check(_: Option<&Value>) -> Option<&'static str> {
    None
}

fn sanitize_int(text: &str) -> String {
    text.chars().filter(|c| c.is_ascii_digit() || *c == '+' || *c == '-').collect()
}

fn case_insensitive() -> Plug {
    Plug { name: "caseInSensitiveUsernames", label: "Match case insensitive", kind: "checkbox", default: None, options: &[], help: "Allow mixed case input when gathering local user settings.", check: no_check }
}

fn totp_fields() -> Vec<Plug> {
    vec![
        Plug {
            name: "otpLength",
            label: "Token length",
            kind: "dropdown",
            default: Some("6"),
            options: &[("6", "6"), ("8", "8")],
            help: "Token length to use",
            check: |value| {
                let text = value.map(value_text).unwrap_or_default();
                (text.trim() != "6" && text.trim() != "8").then_some("Only token lengths of 6 or 8 characters are supported")
            },
        },
        Plug {
            name: "timeWindow",
            label: "Time window",
            kind: "text",
            default: None,
            options: &[],
            help: "The time period in which the token will be valid, default is 30 seconds.",
            check: |value| {
                let text = value.map(value_text).unwrap_or_default();
                (!php_empty_text(&text) && sanitize_int(&text) != text).then_some("Please enter a valid time window in seconds")
            },
        },
        Plug {
            name: "graceperiod",
            label: "Grace period",
            kind: "text",
            default: None,
            options: &[],
            help: "Time in seconds in which this server and the token may differ, default is 10 seconds. Set higher for a less secure easier match.",
            check: |value| {
                let text = value.map(value_text).unwrap_or_default();
                (!php_empty_text(&text) && sanitize_int(&text) != text).then_some("Please enter a valid grace period in seconds")
            },
        },
        Plug {
            name: "passwordFirst",
            label: "Reverse token order",
            kind: "checkbox",
            default: None,
            options: &[],
            help: "Checking this box requires the token after the password. Default requires the token before the password.",
            check: no_check,
        },
    ]
}

fn kinds() -> Vec<Kind> {
    let mut ldap_totp = totp_fields();
    ldap_totp.push(case_insensitive());
    vec![
        Kind { name: "ldap", description: "LDAP", fields: vec![case_insensitive()] },
        Kind { name: "ldap-totp", description: "LDAP + Timebased One Time Password", fields: ldap_totp },
        Kind { name: "totp", description: "Local + Timebased One Time Password", fields: totp_fields() },
        Kind {
            name: "radius",
            description: "Radius",
            fields: vec![
                Plug {
                    name: "radius_protocol",
                    label: "Protocol",
                    kind: "dropdown",
                    default: Some("PAP"),
                    options: &[("PAP", "PAP"), ("MSCHAPv2", "MSCHAPv2")],
                    help: "",
                    check: |value| {
                        let text = value.map(value_text).unwrap_or_default();
                        (text != "PAP" && text != "MSCHAPv2").then_some("Invalid protocol specified")
                    },
                },
                Plug {
                    name: "radius_nasipaddress",
                    label: "NAS IP address",
                    kind: "text",
                    default: Some(""),
                    options: &[],
                    help: "",
                    check: |value| {
                        let text = value.map(value_text).unwrap_or_default();
                        (!php_empty_text(&text) && !is_ipaddr(&text)).then_some("Invalid NAS IP address specified")
                    },
                },
            ],
        },
        Kind {
            name: "voucher",
            description: "Voucher",
            fields: vec![
                Plug { name: "simplePasswords", label: "Use simple passwords (less secure)", kind: "checkbox", default: None, options: &[], help: "Use simple (less secure) passwords, which are easier to read", check: no_check },
                Plug {
                    name: "usernameLength",
                    label: "Username length",
                    kind: "text",
                    default: None,
                    options: &[],
                    help: "Specify alternative username length for generating vouchers",
                    check: |value| {
                        let text = value.map(value_text).unwrap_or_default();
                        (!text.is_empty() && (sanitize_int(&text) != text || php_number(&text) < 1.0)).then_some("Username length must be a number or empty for default.")
                    },
                },
                Plug {
                    name: "passwordLength",
                    label: "Password length",
                    kind: "text",
                    default: None,
                    options: &[],
                    help: "Specify alternative password length for generating vouchers",
                    check: |value| {
                        let text = value.map(value_text).unwrap_or_default();
                        (!text.is_empty() && (sanitize_int(&text) != text || php_number(&text) < 0.0)).then_some("Password length must be a number or empty for default.")
                    },
                },
            ],
        },
    ]
}

/// PHP's `empty()` on a posted value.
fn php_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Bool(flag)) => !flag,
        Some(Value::String(text)) => php_empty_text(text),
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
    }
}

fn php_empty_text(text: &str) -> bool {
    text.is_empty() || text == "0"
}

/// A numeric-leading string as PHP compares it with a number.
fn php_number(text: &str) -> f64 {
    let lead: String = text.trim().chars().enumerate().take_while(|(i, c)| c.is_ascii_digit() || *c == '.' || (*i == 0 && (*c == '-' || *c == '+'))).map(|(_, c)| c).collect();
    lead.parse().unwrap_or(0.0)
}

/// `is_hostname()` from util.inc.
pub(super) fn is_hostname(text: &str) -> bool {
    let label = |part: &str| {
        let bytes = part.as_bytes();
        let edge = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        !bytes.is_empty() && edge(bytes[0]) && edge(bytes[bytes.len() - 1]) && bytes.iter().all(|b| edge(*b) || *b == b'-')
    };
    !text.is_empty() && text.split('.').all(label)
}

/// `is_ipaddr()`: an IPv4 or IPv6 address (IPv6 may carry a `%scope`).
pub(super) fn is_ipaddr(text: &str) -> bool {
    if text.parse::<std::net::Ipv4Addr>().is_ok() {
        return true;
    }
    let address = text.split_once('%').map_or(text, |(address, _)| address);
    address.parse::<std::net::Ipv6Addr>().is_ok()
}

fn system(document: &Document) -> Option<&Element> {
    document.root.child("system")
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// `config_read_array('system', 'authserver')` as flat key/value maps.
fn stored_servers(document: &Document) -> Vec<BTreeMap<String, String>> {
    system(document)
        .map(|system| {
            system
                .children_named("authserver")
                .map(|server| server.element_children().map(|child| (child.name.clone(), child.text())).collect())
                .collect()
        })
        .unwrap_or_default()
}

/// `AuthenticationFactory::listServers()`: Local Database first, then every
/// configured server with a type and a name, keyed by name.
fn list_servers(document: &Document) -> Vec<BTreeMap<String, String>> {
    let mut servers: Vec<BTreeMap<String, String>> = vec![[("name".to_string(), "Local Database".to_string()), ("type".to_string(), "local".to_string())].into_iter().collect()];
    for server in stored_servers(document) {
        let (Some(kind), Some(name)) = (server.get("type"), server.get("name")) else { continue };
        if kind.is_empty() || name.is_empty() {
            continue;
        }
        match servers.iter_mut().find(|known| known.get("name") == Some(name)) {
            Some(known) => *known = server,
            None => servers.push(server),
        }
    }
    servers
}

fn find_server(document: &Document, name: &str) -> Option<BTreeMap<String, String>> {
    list_servers(document).into_iter().find(|server| server.get("name").map(String::as_str) == Some(name))
}

/// `uniqid()`: seconds and microseconds as 8 + 5 hex digits.
fn uniqid() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    format!("{:08x}{:05x}", now.as_secs(), now.subsec_micros())
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "auth" || request.controller != "server" {
        return None;
    }
    let empty = json!({});
    let body = request.body.unwrap_or(&empty);
    let post = !request.is_get;
    let value = match request.action {
        "search" => search(app),
        "get" => get(app, request.arg(0)),
        "list" => tester_list(app),
        "set" | "add" if post => {
            let posted = body.get("server").cloned().unwrap_or_else(|| body.clone());
            let id = if request.action == "add" { None } else { request.arg(0) };
            save(app, id, &posted)
        }
        "del" if post => delete(app, request.arg(0).unwrap_or("")),
        "containers" if post => containers(body).await,
        "test" if post => tester(app, body).await,
        "set" | "add" | "del" | "containers" | "test" => json!({"result": "failed"}),
        _ => return None,
    };
    Some(reply(value))
}

/// The overview table: name, type description, host (the hostname when the
/// server has none); Local Database is the last row and cannot be deleted.
fn search(app: &App) -> Value {
    let Ok(document) = crate::load_config(app) else { return json!({"rows": [], "total": 0}) };
    let kinds = kinds();
    let hostname = system(&document).map(|system| text(system, "hostname")).unwrap_or_default();
    let mut servers = stored_servers(&document);
    servers.push([("name".to_string(), "Local Database".to_string()), ("type".to_string(), "local".to_string())].into_iter().collect());
    let count = servers.len();
    let rows: Vec<Value> = servers
        .iter()
        .enumerate()
        .map(|(index, server)| {
            let name = server.get("name").cloned().unwrap_or_default();
            let kind = server.get("type").cloned().unwrap_or_default();
            let description = kinds.iter().find(|item| item.name == kind).map(|item| item.description.to_string()).unwrap_or_else(|| name.clone());
            let host = server.get("host").filter(|host| !host.is_empty()).cloned().unwrap_or_else(|| hostname.clone());
            json!({"id": index.to_string(), "name": name, "type": kind, "type_description": description, "host": host, "deletable": if index + 1 < count { "1" } else { "0" }})
        })
        .collect();
    json!({"total": rows.len(), "rowCount": rows.len(), "current": 1, "rows": rows})
}

/// Every field the form knows (`$all_authfields`), null unless set.
const ALL_FIELDS: [&str; 30] = [
    "enable_password_policy_constraints", "ldap_attr_user", "ldap_authcn", "ldap_basedn", "ldap_binddn", "ldap_bindpw", "ldap_extended_query",
    "ldap_host", "ldap_port", "ldap_protver", "ldap_read_properties", "ldap_scope", "ldap_urltype", "name", "password_policy_complexity",
    "password_policy_compliance", "password_policy_duration", "password_policy_length", "radius_acct_port", "radius_auth_port", "radius_host",
    "radius_secret", "radius_srvcs", "radius_timeout", "radius_stationid", "sync_create_local_users", "sync_memberof", "ldap_attr_memberof",
    "sync_memberof_constraint", "type",
];

const WEBGUI_POLICY: [&str; 5] = ["password_policy_duration", "enable_password_policy_constraints", "password_policy_complexity", "password_policy_compliance", "password_policy_length"];

fn split_list(value: Option<&String>) -> Value {
    match value.filter(|value| !value.is_empty()) {
        Some(value) => json!(value.split(',').collect::<Vec<_>>()),
        None => json!([]),
    }
}

/// The GET branch: `act=new` defaults or the stored server mapped onto the
/// form's field names (`ldap_authcn` comes back as `ldapauthcontainers`
/// on save), plus the type list and the local groups for the pickers.
fn get(app: &App, id: Option<&str>) -> Value {
    let Ok(document) = crate::load_config(app) else { return json!({"result": "failed"}) };
    let kinds = kinds();
    let mut servers = stored_servers(&document);
    servers.push([("name".to_string(), "Local Database".to_string()), ("type".to_string(), "local".to_string())].into_iter().collect());
    let index = id.and_then(|id| id.parse::<usize>().ok()).filter(|index| *index < servers.len());
    let mut pconfig = Map::new();
    pconfig.insert("sync_memberof_groups".into(), json!([]));
    pconfig.insert("sync_default_groups".into(), json!([]));
    // system_authservers.php: act=new (no id here) gets the defaults; act=edit with an
    // id that names no server leaves $pconfig blank apart from the two group lists.
    match index {
        None if id.is_some() => {}
        None => {
            pconfig.insert("ldap_protver".into(), json!(3));
            pconfig.insert("radius_srvcs".into(), json!("both"));
            pconfig.insert("radius_auth_port".into(), json!("1812"));
            pconfig.insert("radius_acct_port".into(), json!("1813"));
            pconfig.insert("type".into(), json!("ldap"));
            pconfig.insert("sync_memberof_constraint".into(), json!(true));
            for kind in &kinds {
                for field in &kind.fields {
                    if let Some(default) = field.default.filter(|default| !php_empty_text(default)) {
                        if php_empty(pconfig.get(field.name)) {
                            pconfig.insert(field.name.into(), json!(default));
                        }
                    }
                }
            }
        }
        Some(index) => {
            let server = &servers[index];
            let get = |key: &str| server.get(key).cloned();
            let opt = |key: &str| json!(get(key).unwrap_or_default());
            let flag = |key: &str| json!(get(key).is_some_and(|value| !php_empty_text(&value)));
            let kind = get("type").unwrap_or_default();
            pconfig.insert("type".into(), json!(kind));
            pconfig.insert("name".into(), opt("name"));
            if kind == "ldap" || kind == "ldap-totp" {
                for (field, key) in [
                    ("ldap_host", "host"), ("ldap_port", "ldap_port"), ("ldap_urltype", "ldap_urltype"), ("ldap_protver", "ldap_protver"),
                    ("ldap_scope", "ldap_scope"), ("ldap_basedn", "ldap_basedn"), ("ldap_authcn", "ldap_authcn"), ("ldap_extended_query", "ldap_extended_query"),
                    ("ldap_attr_user", "ldap_attr_user"), ("ldap_binddn", "ldap_binddn"), ("ldap_bindpw", "ldap_bindpw"), ("ldap_attr_memberof", "ldap_attr_memberof"),
                ] {
                    pconfig.insert(field.into(), match get(key) { Some(value) => json!(value), None if field.starts_with("ldap_bind") || field == "ldap_attr_memberof" => json!(""), None => Value::Null });
                }
                pconfig.insert("ldap_read_properties".into(), flag("ldap_read_properties"));
                pconfig.insert("sync_memberof".into(), flag("ldap_sync_memberof"));
                pconfig.insert("sync_memberof_constraint".into(), flag("ldap_sync_memberof_constraint"));
                pconfig.insert("sync_create_local_users".into(), flag("ldap_sync_create_local_users"));
                pconfig.insert("sync_memberof_groups".into(), split_list(server.get("ldap_sync_memberof_groups")));
                pconfig.insert("sync_default_groups".into(), split_list(server.get("ldap_sync_default_groups")));
            } else if kind == "radius" {
                for (field, key) in [("radius_host", "host"), ("radius_auth_port", "radius_auth_port"), ("radius_acct_port", "radius_acct_port"), ("radius_secret", "radius_secret"), ("radius_timeout", "radius_timeout"), ("radius_stationid", "radius_stationid")] {
                    pconfig.insert(field.into(), opt(key));
                }
                let both = !php_empty(pconfig.get("radius_auth_port")) && !php_empty(pconfig.get("radius_acct_port"));
                pconfig.insert("radius_srvcs".into(), json!(if both { "both" } else { "auth" }));
                if php_empty(pconfig.get("radius_auth_port")) {
                    pconfig.insert("radius_auth_port".into(), json!(1812));
                }
                pconfig.insert("sync_memberof".into(), flag("sync_memberof"));
                pconfig.insert("ldap_attr_memberof".into(), opt("ldap_attr_memberof"));
                pconfig.insert("sync_create_local_users".into(), flag("sync_create_local_users"));
                pconfig.insert("sync_memberof_groups".into(), split_list(server.get("sync_memberof_groups")));
                pconfig.insert("sync_default_groups".into(), split_list(server.get("sync_default_groups")));
            } else if kind == "local" {
                let webgui = system(&document).and_then(|system| system.child("webgui"));
                for field in WEBGUI_POLICY {
                    let value = webgui.map(|webgui| text(webgui, field)).filter(|value| !php_empty_text(value));
                    pconfig.insert(field.into(), value.map_or(Value::Null, Value::String));
                }
            }
            if let Some(kind) = kinds.iter().find(|item| item.name == kind) {
                for field in &kind.fields {
                    pconfig.insert(field.name.into(), get(field.name).map_or(Value::Null, Value::String));
                }
            }
        }
    }
    for field in ALL_FIELDS {
        pconfig.entry(field.to_string()).or_insert(Value::Null);
    }
    let groups: Vec<String> = system(&document).map(|system| system.children_named("group").map(|group| text(group, "name")).collect()).unwrap_or_default();
    json!({
        "id": index.map(|index| index.to_string()),
        "server": pconfig,
        "types": kind_list(&kinds),
        "groups": groups,
    })
}

fn kind_list(kinds: &[Kind]) -> Value {
    Value::Array(
        kinds
            .iter()
            .map(|kind| {
                let fields: Vec<Value> = kind
                    .fields
                    .iter()
                    .map(|field| json!({"name": field.name, "label": field.label, "type": field.kind, "default": field.default, "options": field.options.iter().map(|(key, label)| json!([key, label])).collect::<Vec<_>>(), "help": field.help}))
                    .collect();
                json!({"type": kind.name, "description": kind.description, "fields": fields})
            })
            .collect(),
    )
}

fn has_control_chars(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x00..=0x08 | 0x0b | 0x0c | 0x0e..=0x1f))
}

/// `do_input_validation($pconfig, $reqdfields, $reqdfieldsn, $input_errors)`.
fn input_validation(posted: &Map<String, Value>, required: &[(&str, &str)], errors: &mut Vec<String>) {
    for (name, value) in posted {
        if let Value::String(text) = value {
            if has_control_chars(text) {
                let label = required.iter().find(|(field, _)| field == name).map_or(name.as_str(), |(_, label)| label);
                errors.push(format!("The field {label} contains invalid characters."));
            }
        }
    }
    for (field, label) in required {
        if php_empty(posted.get(*field)) {
            errors.push(format!("The field {label} is required."));
        }
    }
}

/// A value of the server array: text, PHP `true` (stored as `1`), an empty
/// array (an empty element), or `false`/`unset` (no element at all).
#[derive(Clone, Debug, PartialEq)]
enum Slot {
    Text(String),
    Absent,
}

fn bool_slot(on: bool) -> Slot {
    if on { Slot::Text("1".into()) } else { Slot::Absent }
}

fn posted_text(posted: &Map<String, Value>, key: &str) -> Slot {
    Slot::Text(posted.get(key).map(value_text).unwrap_or_default())
}

/// `implode(",", $list)` of a multi-select, `[]` (empty element) when none.
fn posted_list(posted: &Map<String, Value>, key: &str) -> Slot {
    let value = posted.get(key).or_else(|| posted.get(&format!("{key}[]")));
    if php_empty(value) {
        return Slot::Text(String::new());
    }
    Slot::Text(value.map(value_text).unwrap_or_default())
}

/// The POST branch with `save`: validate, then add or update the server.
fn save(app: &App, id: Option<&str>, posted: &Value) -> Value {
    let posted = posted.as_object().cloned().unwrap_or_default();
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return json!({"result": "failed", "input_errors": ["The configuration could not be read."]}) };
    let mut servers = stored_servers(&document);
    let local_index = servers.len();
    servers.push([("name".to_string(), "Local Database".to_string()), ("type".to_string(), "local".to_string())].into_iter().collect());
    let id = id.filter(|id| !id.is_empty()).and_then(|id| id.parse::<usize>().ok()).filter(|index| *index < servers.len());
    let kinds = kinds();
    let kind = posted.get("type").map(value_text).unwrap_or_default();
    let mut errors = Vec::new();
    if kind == "ldap" || kind == "ldap-totp" {
        let mut required = vec![
            ("name", "Descriptive name"), ("type", "Type"), ("ldap_host", "Hostname or IP"), ("ldap_port", "Port value"), ("ldap_urltype", "Transport"),
            ("ldap_protver", "Protocol version"), ("ldap_scope", "Search level"), ("ldap_attr_user", "User naming Attribute"), ("ldapauthcontainers", "Authentication container"),
        ];
        if !php_empty(posted.get("ldap_binddn")) && !php_empty(posted.get("ldap_bindpw")) {
            required.push(("ldap_binddn", "Bind user DN"));
            required.push(("ldap_bindpw", "Bind Password"));
        }
        input_validation(&posted, &required, &mut errors);
    } else if kind == "radius" {
        let mut required = vec![("name", "Descriptive name"), ("type", "Type"), ("radius_host", "Hostname or IP"), ("radius_srvcs", "Services")];
        let services = posted.get("radius_srvcs").map(value_text).unwrap_or_default();
        if services == "both" || services == "auth" {
            required.push(("radius_auth_port", "Authentication port value"));
        }
        if id.is_none() {
            required.push(("radius_secret", "Shared Secret"));
        }
        input_validation(&posted, &required, &mut errors);
    }
    if let Some(kind) = kinds.iter().find(|item| item.name == kind) {
        for field in &kind.fields {
            if let Some(message) = (field.check)(posted.get(field.name)) {
                errors.push(message.to_string());
            }
        }
    }
    for key in ["ldap_host", "radius_host"] {
        let host = posted.get(key).map(value_text).unwrap_or_default();
        if !php_empty_text(&host) && !(is_hostname(&host) || is_ipaddr(&host)) {
            errors.push("The host name contains invalid characters.".into());
        }
    }
    let name = posted.get("name").map(value_text).unwrap_or_default();
    if id.is_none() && find_server(&document, &name).is_some() {
        errors.push("An authentication server with the same name already exists.".into());
    }
    let timeout = posted.get("radius_timeout").map(value_text).unwrap_or_default();
    if kind == "radius" && !php_empty_text(&timeout) && (timeout.trim().parse::<f64>().map(|value| value <= 0.0).unwrap_or(true)) {
        errors.push("RADIUS Timeout value must be numeric and positive.".into());
    }
    if php_empty_text(&name) {
        errors.push("A server name must be provided.".into());
    } else if name.contains(',') {
        errors.push("Invalid server name given.".into());
    }
    if !php_empty(posted.get("sync_create_local_users")) && php_empty(posted.get("sync_default_groups")) && php_empty(posted.get("sync_memberof")) {
        errors.push("In order to automatically create users, a group policy needs to be configured (either choosing default groups and/or fetching the ones from the provider with the Synchronize groups option) otherwise you will end up with empty users.".into());
    }
    if !errors.is_empty() {
        return json!({"result": "failed", "input_errors": errors});
    }

    // $server: the stored array (edit) or refid/type/name (new), then the type's fields.
    let mut server: Vec<(String, Slot)> = match id {
        Some(index) => servers[index].iter().map(|(key, value)| (key.clone(), Slot::Text(value.clone()))).collect(),
        None => vec![("refid".into(), Slot::Text(uniqid())), ("type".into(), Slot::Text(kind.clone())), ("name".into(), Slot::Text(name.clone()))],
    };
    if id.is_some() {
        // PHP keeps the stored order of an existing array.
        let stored = system(&document).and_then(|system| system.children_named("authserver").nth(id.unwrap_or(0))).map(|item| item.element_children().map(|child| child.name.clone()).collect::<Vec<_>>());
        if let Some(order) = stored {
            server.sort_by_key(|(key, _)| order.iter().position(|name| name == key).unwrap_or(usize::MAX));
        }
    }
    let set = |server: &mut Vec<(String, Slot)>, key: &str, slot: Slot| match server.iter_mut().find(|(name, _)| name == key) {
        Some(found) => found.1 = slot,
        None => server.push((key.to_string(), slot)),
    };
    let server_kind = match server.iter().find(|(key, _)| key == "type") {
        Some((_, Slot::Text(kind))) => kind.clone(),
        _ => String::new(),
    };
    let mut webgui_changes: Vec<(&str, Option<String>)> = Vec::new();
    if server_kind == "ldap" || server_kind == "ldap-totp" {
        for (key, field) in [
            ("host", "ldap_host"), ("ldap_port", "ldap_port"), ("ldap_urltype", "ldap_urltype"), ("ldap_protver", "ldap_protver"), ("ldap_scope", "ldap_scope"),
            ("ldap_basedn", "ldap_basedn"), ("ldap_authcn", "ldapauthcontainers"), ("ldap_extended_query", "ldap_extended_query"), ("ldap_attr_user", "ldap_attr_user"),
        ] {
            set(&mut server, key, posted_text(&posted, field));
        }
        if !php_empty(posted.get("ldap_binddn")) && !php_empty(posted.get("ldap_bindpw")) {
            set(&mut server, "ldap_binddn", posted_text(&posted, "ldap_binddn"));
            set(&mut server, "ldap_bindpw", posted_text(&posted, "ldap_bindpw"));
        } else {
            server.retain(|(key, _)| key != "ldap_binddn" && key != "ldap_bindpw");
        }
        set(&mut server, "ldap_read_properties", bool_slot(!php_empty(posted.get("ldap_read_properties"))));
        set(&mut server, "ldap_attr_memberof", posted_text(&posted, "ldap_attr_memberof"));
        set(&mut server, "ldap_sync_memberof", bool_slot(!php_empty(posted.get("sync_memberof"))));
        set(&mut server, "ldap_sync_memberof_constraint", bool_slot(!php_empty(posted.get("sync_memberof_constraint"))));
        set(&mut server, "ldap_sync_memberof_groups", posted_list(&posted, "sync_memberof_groups"));
        set(&mut server, "ldap_sync_default_groups", posted_list(&posted, "sync_default_groups"));
        set(&mut server, "ldap_sync_create_local_users", bool_slot(!php_empty(posted.get("sync_create_local_users"))));
    } else if server_kind == "radius" {
        set(&mut server, "host", posted_text(&posted, "radius_host"));
        if !php_empty(posted.get("radius_secret")) {
            set(&mut server, "radius_secret", posted_text(&posted, "radius_secret"));
        }
        if !php_empty(posted.get("radius_timeout")) {
            set(&mut server, "radius_timeout", posted_text(&posted, "radius_timeout"));
        } else {
            set(&mut server, "radius_timeout", Slot::Text("5".into()));
        }
        if !php_empty(posted.get("radius_stationid")) {
            set(&mut server, "radius_stationid", posted_text(&posted, "radius_stationid"));
        } else {
            server.retain(|(key, _)| key != "radius_stationid");
        }
        let services = posted.get("radius_srvcs").map(value_text).unwrap_or_default();
        if services == "both" {
            set(&mut server, "radius_auth_port", posted_text(&posted, "radius_auth_port"));
            set(&mut server, "radius_acct_port", posted_text(&posted, "radius_acct_port"));
        }
        if services == "auth" {
            set(&mut server, "radius_auth_port", posted_text(&posted, "radius_auth_port"));
            server.retain(|(key, _)| key != "radius_acct_port");
        }
        set(&mut server, "sync_memberof", bool_slot(!php_empty(posted.get("sync_memberof"))));
        set(&mut server, "sync_memberof_groups", posted_list(&posted, "sync_memberof_groups"));
        set(&mut server, "sync_default_groups", posted_list(&posted, "sync_default_groups"));
        set(&mut server, "sync_create_local_users", bool_slot(!php_empty(posted.get("sync_create_local_users"))));
    } else if server_kind == "local" {
        for field in WEBGUI_POLICY {
            let value = posted.get(field);
            webgui_changes.push((field, (!php_empty(value)).then(|| value.map(value_text).unwrap_or_default())));
        }
    }
    if let Some(kind) = kinds.iter().find(|item| item.name == server_kind) {
        for field in &kind.fields {
            set(&mut server, field.name, posted_text(&posted, field.name));
        }
    }

    let system_node = document.root.child_mut("system");
    if server_kind == "local" {
        let webgui = system_node.child_mut("webgui");
        for (field, value) in webgui_changes {
            match value {
                Some(value) => webgui.child_mut(field).set_text(&value),
                None => webgui.retain_elements(|element| element.name != field),
            }
        }
    } else {
        let mut element = Element::new("authserver");
        for (key, slot) in &server {
            if let Slot::Text(value) = slot {
                let child = element.append_element(key);
                if !value.is_empty() {
                    child.set_text(value);
                }
            }
        }
        match id.filter(|index| *index < local_index) {
            Some(index) => {
                if let Some(slot) = nth_element_mut(system_node, "authserver", index) {
                    *slot = element;
                }
            }
            None => insert_after_last(system_node, "authserver", element),
        }
    }
    match crate::store_config(app, &document) {
        Ok(()) => json!({"result": "saved"}),
        Err(message) => json!({"result": "failed", "input_errors": [message]}),
    }
}

/// `$config['system'][$tag][] = ...`: a new repeated tag goes after the
/// existing ones (PHP serialises the array key where it first appears), or
/// at the end when there is none.
fn insert_after_last(parent: &mut Element, tag: &str, element: Element) {
    let nodes = std::mem::take(&mut parent.children);
    let mut probe = Element::new("");
    let mut flags = Vec::with_capacity(nodes.len());
    for node in nodes {
        probe.children.push(node);
        flags.push(probe.child(tag).is_some());
        let back = probe.children.pop();
        if let Some(back) = back {
            parent.children.push(back);
        }
    }
    let at = flags.iter().rposition(|flag| *flag).map(|last| last + 1);
    *parent.append_element(tag) = element;
    if let Some(at) = at {
        if let Some(node) = parent.children.pop() {
            parent.children.insert(at, node);
        }
    }
}

fn nth_element_mut<'a>(parent: &'a mut Element, name: &str, index: usize) -> Option<&'a mut Element> {
    let mut seen = 0;
    parent.child_where_mut(name, |_| {
        let hit = seen == index;
        seen += 1;
        hit
    })
}

/// `act=del`: every stored server with that row's name is removed.
fn delete(app: &App, id: &str) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return json!({"result": "failed"}) };
    let mut servers = stored_servers(&document);
    servers.push([("name".to_string(), "Local Database".to_string())].into_iter().collect());
    let Some(server) = id.parse::<usize>().ok().and_then(|index| servers.get(index)) else { return json!({"result": "failed"}) };
    let name = server.get("name").cloned().unwrap_or_default();
    document.root.child_mut("system").retain_elements(|element| element.name != "authserver" || text(element, "name") != name);
    match crate::store_config(app, &document) {
        Ok(()) => json!({"result": "deleted"}),
        Err(_) => json!({"result": "failed"}),
    }
}

/// The tester's server picker: `auth_get_authserver_list()` (key = name).
fn tester_list(app: &App) -> Value {
    let servers = crate::load_config(app).map(|document| list_servers(&document)).unwrap_or_default();
    json!(servers.iter().map(|server| json!({"id": server.get("name"), "name": server.get("name")})).collect::<Vec<_>>())
}

// ---------------------------------------------------------------------------
// Authentication connectors.

/// What an authenticator reports back (`getLastAuthProperties`,
/// `getLastAuthErrors`, `getUserName`).
#[derive(Default, Debug)]
pub(super) struct Outcome {
    pub ok: bool,
    pub properties: Vec<(String, Value)>,
    pub errors: Vec<(String, String)>,
    pub username: String,
}

/// `$config->system->user` by name, case-insensitively when asked.
fn local_user<'a>(document: &'a Document, username: &str, insensitive: bool) -> Option<&'a Element> {
    system(document)?.children_named("user").find(|user| {
        let name = text(user, "name");
        !name.is_empty() && (name == username || (insensitive && name.to_lowercase() == username.to_lowercase()))
    })
}

/// `Local::_authenticate`: enabled, not expired, `password_verify`.
fn local_authenticate(document: &Document, username: &str, password: &str, insensitive: bool) -> bool {
    let Some(user) = local_user(document, username, insensitive) else { return false };
    if !php_empty_text(&text(user, "disabled")) {
        return false;
    }
    let expires = text(user, "expires");
    if !expires.is_empty() && expired(&expires) {
        return false;
    }
    password_verify(password, &text(user, "password"))
}

/// `strtotime("-1 day") > strtotime(date("m/d/Y", strtotime($expires)))`:
/// expired once the day after `expires` (mm/dd/yyyy) has started.
fn expired(expires: &str) -> bool {
    let parts: Vec<i64> = expires.split('/').filter_map(|part| part.trim().parse().ok()).collect();
    let [month, day, year] = parts[..] else { return false };
    let days = days_from_civil(year, month, day);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0);
    now - 86_400 > days * 86_400
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// PHP's `password_verify`: SHA-512 crypt is recomputed with
/// `openssl passwd -6 -salt`, bcrypt (and anything else) by PHP itself.
pub(super) fn password_verify(password: &str, hash: &str) -> bool {
    if hash.is_empty() {
        return false;
    }
    if let Some(rest) = hash.strip_prefix("$6$") {
        if !rest.starts_with("rounds=") {
            if let Some((salt, _)) = rest.split_once('$') {
                return pipe("openssl", &["passwd", "-6", "-salt", salt, "-stdin"], password.as_bytes()).is_some_and(|out| out.trim() == hash);
            }
        }
    }
    let input = format!("{hash}\n{password}");
    pipe("php", &["-r", "$in = stream_get_contents(STDIN); $at = strpos($in, \"\\n\"); echo password_verify(substr($in, $at + 1), substr($in, 0, $at)) ? '1' : '0';"], input.as_bytes()).is_some_and(|out| out.trim() == "1")
}

fn pipe(program: &str, args: &[&str], input: &[u8]) -> Option<String> {
    let mut child = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    child.stdin.take()?.write_all(input).ok()?;
    let output = child.wait_with_output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The TOTP trait settings (`setTOTPProperties`).
struct Totp {
    window: i64,
    length: usize,
    grace: i64,
    password_first: bool,
}

impl Totp {
    fn from(server: &BTreeMap<String, String>) -> Self {
        let number = |key: &str, default: i64| server.get(key).filter(|value| !php_empty_text(value)).map(|value| php_number(value) as i64).unwrap_or(default);
        Totp {
            window: number("timeWindow", 30).max(1),
            length: number("otpLength", 6).max(1) as usize,
            grace: number("graceperiod", 10),
            password_first: server.get("passwordFirst").is_some_and(|value| !php_empty_text(value)),
        }
    }

    /// `timesToCheck()`.
    fn moments(&self, now: i64) -> Vec<i64> {
        let (step, start) = if self.grace > self.window { (self.window, -(self.grace / self.window) * self.window) } else { (self.grace, -self.grace) };
        let mut out = Vec::new();
        let mut count = start;
        while count <= self.grace {
            out.push(now + count);
            if self.grace == 0 || step == 0 {
                break;
            }
            count += step;
        }
        out
    }

    /// `calculateToken($moment, $secret)`: RFC 6238 with HMAC-SHA1.
    fn token(&self, moment: i64, secret: &[u8]) -> String {
        let counter = (moment / self.window) as u64;
        let mut message = [0u8; 8];
        message[4..].copy_from_slice(&(counter as u32).to_be_bytes());
        let hash = hmac_sha1(secret, &message);
        let offset = (hash[19] & 0xf) as usize;
        let code = (u32::from(hash[offset] & 0x7f) << 24) | (u32::from(hash[offset + 1]) << 16) | (u32::from(hash[offset + 2]) << 8) | u32::from(hash[offset + 3]);
        let modulo = 10u64.pow(self.length.min(9) as u32);
        format!("{:0width$}", u64::from(code) % modulo, width = self.length)
    }

    /// Split token and password (`_authenticate` of the TOTP trait); `None`
    /// when the token is wrong or the input too short.
    fn check<'a>(&self, seed: &str, password: &'a str, now: i64) -> Option<&'a str> {
        if seed.is_empty() || password.len() <= self.length {
            return None;
        }
        let pw_length = password.len() - self.length;
        let (pw_start, otp_start) = if self.password_first { (0, pw_length) } else { (self.length, 0) };
        let user_password = password.get(pw_start..pw_start + pw_length)?;
        let code = password.get(otp_start..otp_start + self.length)?;
        let secret = base32_decode(seed);
        self.moments(now).into_iter().any(|moment| self.token(moment, &secret) == code).then_some(user_password)
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0)
}

/// `\Base32\Base32::decode`: RFC 4648, padding and unknown characters skipped.
pub(super) fn base32_decode(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buffer = 0u64;
    let mut bits = 0;
    for ch in text.bytes() {
        let value = match ch.to_ascii_uppercase() {
            c @ b'A'..=b'Z' => c - b'A',
            c @ b'2'..=b'7' => c - b'2' + 26,
            _ => continue,
        };
        buffer = (buffer << 5) | u64::from(value);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

/// SHA-1 (FIPS 180-4).
pub(super) fn sha1(input: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut message = input.to_vec();
    let bits = (input.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bits.to_be_bytes());
    for chunk in message.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i / 20 {
                0 => ((b & c) | (!b & d), 0x5A827999),
                1 => (b ^ c ^ d, 0x6ED9EBA1),
                2 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        for (slot, value) in h.iter_mut().zip([a, b, c, d, e]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac<const N: usize>(hash: fn(&[u8]) -> [u8; N], key: &[u8], message: &[u8]) -> [u8; N] {
    let mut block = if key.len() > 64 { hash(key).to_vec() } else { key.to_vec() };
    block.resize(64, 0);
    let inner: Vec<u8> = block.iter().map(|b| b ^ 0x36).chain(message.iter().copied()).collect();
    let inner = hash(&inner);
    let outer: Vec<u8> = block.iter().map(|b| b ^ 0x5c).chain(inner.iter().copied()).collect();
    hash(&outer)
}

fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; 20] {
    hmac(sha1, key, message)
}

fn md5(input: &[u8]) -> [u8; 16] {
    let hex = super::settings::md5_hex(input);
    let mut out = [0u8; 16];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0);
    }
    out
}

fn hmac_md5(key: &[u8], message: &[u8]) -> [u8; 16] {
    hmac(md5, key, message)
}

fn random_bytes(count: usize) -> Vec<u8> {
    use std::io::Read;
    let mut bytes = vec![0u8; count];
    if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
        let _ = file.read_exact(&mut bytes);
    }
    bytes
}

// --- LDAP ------------------------------------------------------------------

/// `LDAP::setProperties` for a stored server.
#[derive(Clone, Debug, Default)]
pub(super) struct Ldap {
    url: String,
    start_tls: bool,
    standard: bool,
    version: String,
    base_dn: String,
    bind_dn: String,
    bind_pw: String,
    attr_user: String,
    extended_query: String,
    containers: String,
    scope: String,
    read_properties: bool,
    sync_memberof: bool,
    sync_constraint: bool,
    sync_create: bool,
    attr_memberof: String,
    sync_limit: String,
    default_groups: String,
    insensitive: bool,
}

/// `ldap_errno` -> text, for the codes `ldapsearch` prints as `(n)`.
fn ldap_url(urltype: &str, host: &str, port: &str) -> (String, bool, bool) {
    let (scheme, start_tls, standard) = if urltype.contains("Standard") {
        ("ldap://", false, true)
    } else if urltype.contains("StartTLS") {
        ("ldap://", true, false)
    } else {
        ("ldaps://", false, false)
    };
    let mut url = scheme.to_string();
    url.push_str(&if host.contains("::") { format!("[{host}]") } else { host.to_string() });
    if !port.is_empty() {
        url.push(':');
        url.push_str(port);
    }
    (url, start_tls, standard)
}

impl Ldap {
    pub(super) fn from(server: &BTreeMap<String, String>) -> Self {
        let get = |key: &str| server.get(key).filter(|value| !php_empty_text(value)).cloned().unwrap_or_default();
        let (url, start_tls, standard) = ldap_url(&get("ldap_urltype"), &server.get("host").cloned().unwrap_or_default(), &get("ldap_port"));
        Ldap {
            url,
            start_tls,
            standard,
            version: if get("ldap_protver").is_empty() { "3".into() } else { get("ldap_protver") },
            base_dn: get("ldap_basedn"),
            bind_dn: get("ldap_binddn"),
            bind_pw: get("ldap_bindpw"),
            attr_user: get("ldap_attr_user"),
            extended_query: get("ldap_extended_query"),
            containers: get("ldap_authcn"),
            scope: if get("ldap_scope").is_empty() { "subtree".into() } else { get("ldap_scope") },
            read_properties: !get("ldap_read_properties").is_empty(),
            sync_memberof: !get("ldap_sync_memberof").is_empty(),
            sync_constraint: !get("ldap_sync_memberof_constraint").is_empty(),
            sync_create: !get("ldap_sync_create_local_users").is_empty(),
            attr_memberof: if get("ldap_attr_memberof").is_empty() { "memberOf".into() } else { get("ldap_attr_memberof") },
            sync_limit: get("ldap_sync_memberof_groups"),
            default_groups: get("ldap_sync_default_groups"),
            insensitive: !get("caseInSensitiveUsernames").is_empty(),
        }
    }

    /// Common client options: URL, protocol version, StartTLS, timeouts and
    /// the TLS policy `connect()` sets (hard with the system CA bundle unless
    /// the transport is plain TCP).
    fn client(&self, program: &str) -> Command {
        let mut command = Command::new(format!("/usr/local/bin/{program}"));
        command.args(["-x", "-H", &self.url, "-P", &self.version, "-o", "nettimeout=30", "-a", "search"]);
        if self.start_tls {
            command.arg("-ZZ");
        }
        if self.standard {
            command.env("LDAPTLS_REQCERT", "never");
        } else {
            command.env("LDAPTLS_REQCERT", "hard").env("LDAPTLS_CACERT", "/usr/local/etc/ssl/cert.pem");
        }
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    /// Run `program` bound as `dn` (anonymous when empty); the password goes
    /// through a 0600 file (`-y`), never the command line.
    fn run_raw(&self, program: &str, dn: &str, password: &str, extra: &[&str]) -> Result<String, (String, Option<i32>)> {
        let mut command = self.client(program);
        let secret = if dn.is_empty() || password.is_empty() { None } else { Some(SecretFile::new(password).map_err(|error| (format!("ldap_error: {error}"), None))?) };
        if let Some(file) = &secret {
            command.args(["-D", dn, "-y"]).arg(&file.path);
        }
        command.args(extra);
        let output = command.output().map_err(|error| (format!("ldap_error: {program}: {error}"), None))?;
        drop(secret);
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err((String::from_utf8_lossy(&output.stderr).into_owned(), output.status.code()))
        }
    }

    fn run(&self, program: &str, dn: &str, password: &str, extra: &[&str]) -> Result<String, Vec<(String, String)>> {
        self.run_raw(program, dn, password, extra).map_err(|(stderr, code)| ldap_errors(&stderr, code))
    }

    /// `connect($url, $dn, $password)`: a bind (anonymous without both).
    /// `ldapsearch` binds first and then reads the root DSE; only a failed
    /// connect, StartTLS or bind counts, a refused root DSE read does not.
    fn connect(&self, dn: &str, password: &str) -> Result<(), Vec<(String, String)>> {
        match self.run_raw("ldapsearch", dn, password, &["-LLL", "-s", "base", "-b", "", "(objectclass=*)", "1.1"]) {
            Ok(_) => Ok(()),
            Err((stderr, code)) if stderr.contains("bind") || stderr.contains("start_tls") || stderr.contains("Can't contact") => Err(ldap_errors(&stderr, code)),
            Err(_) => Ok(()),
        }
    }

    /// `search($filter)` over the authentication containers (or the base
    /// DN), one or subtree level; a failing path is skipped, all failing is
    /// `false`.
    fn search(&self, dn: &str, password: &str, filter: &str, attrs: &[String], containers: &str) -> Option<Vec<Entry>> {
        let paths: Vec<String> = if containers.is_empty() { vec![self.base_dn.clone()] } else { containers.split(';').map(str::to_string).collect() };
        let scope = if self.scope == "one" { "one" } else { "sub" };
        let mut result: Option<Vec<Entry>> = None;
        for base in paths {
            let mut args = vec!["-LLL", "-o", "ldif-wrap=no", "-s", scope, "-b", &base, filter];
            args.extend(attrs.iter().map(String::as_str));
            if let Ok(out) = self.run("ldapsearch", dn, password, &args) {
                result.get_or_insert_with(Vec::new).extend(parse_ldif(&out));
            }
        }
        result
    }

    /// `ldap_read($dn, '(objectclass=*)', ['*', memberOf])` bound as the user.
    fn read(&self, dn: &str, password: &str, user_dn: &str) -> Vec<Entry> {
        let args = ["-LLL", "-o", "ldif-wrap=no", "-s", "base", "-b", user_dn, "(objectclass=*)", "*", self.attr_memberof.as_str()];
        self.run("ldapsearch", dn, password, &args).map(|out| parse_ldif(&out)).unwrap_or_default()
    }

    /// `LDAP::_authenticate`.
    fn authenticate(&self, username: &str, password: &str) -> Outcome {
        let mut outcome = Outcome { username: username.to_string(), ..Outcome::default() };
        if password.is_empty() {
            return outcome;
        }
        if let Err(errors) = self.connect(&self.bind_dn, &self.bind_pw) {
            outcome.errors = errors;
            return outcome;
        }
        let attr = self.attr_user.to_lowercase();
        let safe = ldap_escape_filter(username);
        let filter = if self.extended_query.is_empty() { format!("({attr}={safe})") } else { format!("(&({attr}={safe})({}))", self.extended_query) };
        let attrs: Vec<String> = ["displayName", "cn", "name", "mail", &attr].iter().map(|item| item.to_string()).collect();
        let found = self.search(&self.bind_dn, &self.bind_pw, &filter, &attrs, &self.containers).unwrap_or_default();
        let user_dn = found.iter().find(|entry| [attr.as_str(), "name"].iter().any(|key| entry.values(key).next().is_some())).map(|entry| entry.dn.clone());
        let Some(user_dn) = user_dn else {
            outcome.errors.push(("error".into(), "User DN not found".into()));
            return outcome;
        };
        if let Err(errors) = self.connect(&user_dn, password) {
            outcome.errors = errors;
            return outcome;
        }
        outcome.ok = true;
        outcome.properties.push(("dn".into(), json!(user_dn)));
        let mut memberof = String::new();
        if self.read_properties {
            if let Some(entry) = self.read(&user_dn, password, &user_dn).into_iter().next() {
                for (key, values) in &entry.attrs {
                    let joined = values.join("\n");
                    if key.to_lowercase() == self.attr_memberof.to_lowercase() {
                        memberof = joined.clone();
                    }
                    outcome.properties.push((key.clone(), json!(joined)));
                }
            }
        }
        if (self.sync_memberof && self.read_properties) || self.sync_create {
            let lower = |text: &str| -> Vec<String> { if text.is_empty() { Vec::new() } else { text.to_lowercase().split(',').map(str::to_string).collect() } };
            let default_groups = lower(&self.default_groups);
            let mut sync_groups = lower(&self.sync_limit);
            let members = if !self.sync_memberof {
                sync_groups = default_groups.clone();
                memberof.clone()
            } else if self.sync_constraint {
                let containers: Vec<String> = self.containers.to_lowercase().split(';').map(str::to_string).collect();
                memberof
                    .split('\n')
                    .filter(|member| {
                        let lower = member.to_lowercase();
                        lower.split_once(',').is_some_and(|(_, rest)| containers.iter().any(|container| container == rest))
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                memberof.clone()
            };
            outcome.properties.push(("__sync".into(), json!({"memberof": members, "scope": sync_groups, "create": self.sync_create, "default": default_groups, "insensitive": self.insensitive})));
        }
        outcome
    }
}

/// A password handed to the OpenLDAP tools through `-y <file>`.
struct SecretFile {
    path: std::path::PathBuf,
}

impl SecretFile {
    fn new(secret: &str) -> Result<Self, String> {
        use std::os::unix::fs::OpenOptionsExt;
        let name: String = random_bytes(12).iter().map(|byte| format!("{byte:02x}")).collect();
        let path = std::env::temp_dir().join(format!("opn-ldap-{name}"));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|error| error.to_string())?;
        file.write_all(secret.as_bytes()).map_err(|error| error.to_string())?;
        Ok(SecretFile { path })
    }
}

impl Drop for SecretFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// `ldap_escape($value, '', LDAP_ESCAPE_FILTER)`.
pub(super) fn ldap_escape_filter(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            '\\' => "\\5c".to_string(),
            '*' => "\\2a".to_string(),
            '(' => "\\28".to_string(),
            ')' => "\\29".to_string(),
            '\0' => "\\00".to_string(),
            other => other.to_string(),
        })
        .collect()
}

/// An LDIF entry from `ldapsearch -LLL`; attribute names are lower-cased as
/// `ldap_get_entries` returns them.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Entry {
    pub dn: String,
    pub attrs: Vec<(String, Vec<String>)>,
}

impl Entry {
    fn values<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a String> + 'a {
        self.attrs.iter().filter(move |(name, _)| *name == key).flat_map(|(_, values)| values.iter())
    }
}

pub(super) fn parse_ldif(text: &str) -> Vec<Entry> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(' ') {
            if let Some(last) = lines.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        lines.push(line.to_string());
    }
    let mut entries = Vec::new();
    let mut current: Option<Entry> = None;
    for line in lines {
        if line.trim().is_empty() {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let Some((key, rest)) = line.split_once(':') else { continue };
        let value = if let Some(encoded) = rest.strip_prefix(':') {
            super::access::base64_decode(encoded.trim()).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
        } else {
            rest.strip_prefix(' ').unwrap_or(rest).to_string()
        };
        if key.eq_ignore_ascii_case("dn") {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            current = Some(Entry { dn: value, attrs: Vec::new() });
            continue;
        }
        let Some(entry) = current.as_mut() else { continue };
        let key = key.to_lowercase();
        match entry.attrs.iter_mut().find(|(name, _)| *name == key) {
            Some((_, values)) => values.push(value),
            None => entry.attrs.push((key, vec![value])),
        }
    }
    if let Some(entry) = current {
        entries.push(entry);
    }
    entries
}

/// `ldap_error()` and the diagnostic string from the client's stderr, e.g.
/// `ldap_bind: Invalid credentials (49)` + `additional info: ...`.
fn ldap_errors(stderr: &str, code: Option<i32>) -> Vec<(String, String)> {
    let mut errors = Vec::new();
    let mut ldap_error = String::new();
    let mut info = String::new();
    for line in stderr.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("additional info:") {
            info = rest.trim().to_string();
        } else if let Some((_, message)) = line.split_once(": ") {
            if ldap_error.is_empty() {
                ldap_error = message.rsplit_once(" (").map_or(message, |(text, _)| text).to_string();
            }
        }
    }
    if ldap_error.is_empty() {
        ldap_error = match code {
            Some(code) => format!("LDAP error {code}"),
            None => "LDAP client failed".into(),
        };
    }
    if !info.is_empty() {
        errors.push(("error".to_string(), info));
    }
    errors.push(("ldap_error".to_string(), ldap_error));
    errors
}

/// `system_usermanager_settings_ldapacpicker.php`: bind, then list the DNs
/// matching `(|(ou=*)(cn=Users))` below the base DN, marking the current
/// containers as selected.
async fn containers(body: &Value) -> Value {
    let field = |key: &str| body.get(key).map(value_text).unwrap_or_default();
    if body.get("basedn").is_none() || body.get("host").is_none() {
        return json!([]);
    }
    let current: Vec<String> = if body.get("authcn").is_some() { field("authcn").split(';').map(str::to_string).collect() } else { Vec::new() };
    let urltype = field("urltype");
    let scheme = if urltype.contains("Standard") || urltype.contains("StartTLS") { "ldap://" } else { "ldaps://" };
    let host = field("host");
    let mut url = format!("{scheme}{}", if host.parse::<std::net::Ipv6Addr>().is_ok() { format!("[{host}]") } else { host.clone() });
    if !field("port").is_empty() {
        url.push(':');
        url.push_str(&field("port"));
    }
    let (_, _, standard) = ldap_url(&urltype, &host, "");
    let ldap = Ldap {
        url,
        start_tls: false,
        standard,
        version: if field("proto").is_empty() { "3".into() } else { field("proto") },
        base_dn: field("basedn"),
        scope: "subtree".into(),
        ..Ldap::default()
    };
    let (dn, password) = (field("binddn"), field("bindpw"));
    let found = tokio::task::spawn_blocking(move || {
        ldap.connect(&dn, &password).ok()?;
        let attrs: Vec<String> = ["displayName", "cn", "name", "mail"].iter().map(|item| item.to_string()).collect();
        ldap.search(&dn, &password, "(|(ou=*)(cn=Users))", &attrs, "")
    })
    .await
    .ok()
    .flatten();
    match found {
        Some(entries) => json!(entries.iter().map(|entry| json!({"value": entry.dn, "selected": current.contains(&entry.dn)})).collect::<Vec<_>>()),
        None => json!([]),
    }
}

// --- RADIUS ----------------------------------------------------------------

/// `Radius::setProperties` for a stored server.
#[derive(Clone, Debug)]
pub(super) struct Radius {
    host: String,
    port: String,
    secret: String,
    protocol: String,
    called_station: String,
    /// `preauth(['calling_station_id' => ...])`: the captive portal client's MAC.
    calling_station: String,
    nas_ip: String,
    timeout: u64,
    nas_identifier: String,
    sync_memberof: bool,
    sync_create: bool,
    sync_limit: Vec<String>,
    default_groups: Vec<String>,
}

impl Radius {
    pub(super) fn from(server: &BTreeMap<String, String>) -> Self {
        let get = |key: &str| server.get(key).filter(|value| !php_empty_text(value)).cloned();
        let list = |key: &str| get(key).map(|value| value.to_lowercase().split(',').map(str::to_string).collect()).unwrap_or_default();
        Radius {
            host: get("host").unwrap_or_default(),
            port: get("radius_auth_port").unwrap_or_else(|| "1812".into()),
            secret: get("radius_secret").unwrap_or_default(),
            protocol: get("radius_protocol").unwrap_or_else(|| "PAP".into()),
            called_station: get("radius_stationid").unwrap_or_default(),
            calling_station: String::new(),
            nas_ip: get("radius_nasipaddress").unwrap_or_default(),
            timeout: get("radius_timeout").map(|value| php_number(&value) as u64).filter(|value| *value > 0).unwrap_or(10),
            nas_identifier: get("refid").unwrap_or_else(|| "local".into()),
            sync_memberof: get("sync_memberof").is_some(),
            sync_create: get("sync_create_local_users").is_some(),
            sync_limit: list("sync_memberof_groups"),
            default_groups: list("sync_default_groups"),
        }
    }

    /// The Access-Request `radius_create_request(.., true)` builds, with the
    /// Message-Authenticator filled in. `chap` holds the `Crypt_CHAP_MSv2`
    /// challenges for the MSCHAPv2 protocol; `None` for an unsupported
    /// protocol, which PHP never sends.
    pub(super) fn request(&self, username: &str, password: &str, id: u8, authenticator: [u8; 16], chap: &super::mschap::ChapMsV2) -> Vec<u8> {
        let mut attrs: Vec<(u8, Vec<u8>)> = vec![(80, vec![0u8; 16])];
        attrs.push((1, username.as_bytes().to_vec()));
        attrs.push((6, 1u32.to_be_bytes().to_vec()));
        if self.nas_ip.is_empty() {
            attrs.push((7, 15u32.to_be_bytes().to_vec()));
        }
        attrs.push((32, self.nas_identifier.as_bytes().to_vec()));
        attrs.push((5, 0u32.to_be_bytes().to_vec()));
        attrs.push((61, (if self.nas_ip.is_empty() { 15u32 } else { 5u32 }).to_be_bytes().to_vec()));
        if !self.called_station.is_empty() {
            attrs.push((30, self.called_station.as_bytes().to_vec()));
        }
        if !self.calling_station.is_empty() {
            attrs.push((31, self.calling_station.as_bytes().to_vec()));
        }
        if let Ok(address) = self.nas_ip.parse::<std::net::Ipv4Addr>() {
            attrs.push((4, address.octets().to_vec()));
        }
        if self.protocol == "MSCHAPv2" {
            use super::mschap::{vendor_attribute, MS_CHAP2_RESPONSE, MS_CHAP_CHALLENGE, VENDOR_MICROSOFT};
            attrs.push((26, vendor_attribute(VENDOR_MICROSOFT, MS_CHAP_CHALLENGE, &chap.auth_challenge)));
            attrs.push((26, vendor_attribute(VENDOR_MICROSOFT, MS_CHAP2_RESPONSE, &chap.response_attribute(username, password))));
        } else {
            attrs.push((2, pap_encrypt(password.as_bytes(), self.secret.as_bytes(), &authenticator)));
        }
        let mut packet = vec![1u8, id, 0, 0];
        packet.extend_from_slice(&authenticator);
        for (kind, value) in &attrs {
            for chunk in if value.is_empty() { vec![&value[..]] } else { value.chunks(253).collect() } {
                packet.push(*kind);
                packet.push((chunk.len() + 2) as u8);
                packet.extend_from_slice(chunk);
            }
        }
        let length = packet.len() as u16;
        packet[2..4].copy_from_slice(&length.to_be_bytes());
        let mac = hmac_md5(self.secret.as_bytes(), &packet);
        packet[22..38].copy_from_slice(&mac);
        packet
    }

    /// `Radius::authenticate`: PAP or MSCHAPv2 over UDP, 3 tries of `timeout`
    /// seconds. PHP only syslogs RADIUS errors (`getLastAuthErrors()` stays
    /// empty), so a failure carries no error text.
    fn authenticate(&self, username: &str, password: &str) -> Outcome {
        let mut outcome = Outcome { username: username.to_string(), ..Outcome::default() };
        if self.protocol != "PAP" && self.protocol != "MSCHAPv2" {
            return outcome;
        }
        let address = if self.host.contains(':') && !self.host.starts_with('[') { format!("[{}]:{}", self.host, self.port) } else { format!("{}:{}", self.host, self.port) };
        let id = random_bytes(1)[0];
        let mut authenticator = [0u8; 16];
        authenticator.copy_from_slice(&random_bytes(16));
        let chap = super::mschap::ChapMsV2::generate(&random_bytes(32));
        let packet = self.request(username, password, id, authenticator, &chap);
        let Ok(socket) = std::net::UdpSocket::bind(if address.starts_with('[') { "[::]:0" } else { "0.0.0.0:0" }) else { return outcome };
        if socket.connect(&address).is_err() {
            return outcome;
        }
        let _ = socket.set_read_timeout(Some(std::time::Duration::from_secs(self.timeout.max(1))));
        let mut buffer = [0u8; 4096];
        for _ in 0..3 {
            if socket.send(&packet).is_err() {
                break;
            }
            let Ok(size) = socket.recv(&mut buffer) else { continue };
            let response = &buffer[..size];
            if size < 20 || response[1] != id || !self.response_valid(response, &authenticator) {
                continue;
            }
            match response[0] {
                2 => {
                    outcome.ok = true;
                    let mut classes: Vec<String> = Vec::new();
                    let mut routes: Vec<String> = Vec::new();
                    for (kind, value) in radius_attrs(&response[20..]) {
                        let int = || if value.len() == 4 { u32::from_be_bytes([value[0], value[1], value[2], value[3]]) as i64 } else { 0 };
                        let addr = || if value.len() == 4 { std::net::Ipv4Addr::new(value[0], value[1], value[2], value[3]).to_string() } else { String::new() };
                        match kind {
                            27 => outcome.properties.push(("session_timeout".into(), json!(int()))),
                            85 if int() >= 60 => outcome.properties.push(("Acct-Interim-Interval".into(), json!(int()))),
                            8 => outcome.properties.push(("Framed-IP-Address".into(), json!(addr()))),
                            9 => outcome.properties.push(("Framed-IP-Netmask".into(), json!(addr()))),
                            22 => routes.push(String::from_utf8_lossy(&value).into_owned()),
                            25 if self.sync_memberof => classes.push(String::from_utf8_lossy(&value).into_owned()),
                            _ => {}
                        }
                    }
                    if !routes.is_empty() {
                        outcome.properties.push(("Framed-Route".into(), json!(routes)));
                    }
                    if !classes.is_empty() {
                        outcome.properties.push(("class".into(), json!(classes.join("\n"))));
                    }
                    if self.sync_memberof || self.sync_create {
                        let scope = if self.sync_memberof { self.sync_limit.clone() } else { self.default_groups.clone() };
                        outcome.properties.push(("__sync".into(), json!({"memberof": classes.join("\n"), "scope": scope, "create": self.sync_create, "default": self.default_groups, "insensitive": false})));
                    }
                    return outcome;
                }
                _ => return outcome,
            }
        }
        outcome
    }

    /// Response Authenticator (RFC 2865 3) and, when present, the
    /// Message-Authenticator (RFC 3579 3.2) as libradius checks them.
    pub(super) fn response_valid(&self, response: &[u8], request_authenticator: &[u8; 16]) -> bool {
        let length = usize::from(u16::from_be_bytes([response[2], response[3]]));
        if length < 20 || length > response.len() {
            return false;
        }
        let response = &response[..length];
        let mut check = response[..4].to_vec();
        check.extend_from_slice(request_authenticator);
        check.extend_from_slice(&response[20..]);
        check.extend_from_slice(self.secret.as_bytes());
        if md5(&check) != response[4..20] {
            return false;
        }
        let mut offset = 20;
        while offset + 2 <= response.len() {
            let (kind, size) = (response[offset], usize::from(response[offset + 1]));
            if size < 2 || offset + size > response.len() {
                return false;
            }
            if kind == 80 && size == 18 {
                let mut copy = response.to_vec();
                copy[4..20].copy_from_slice(request_authenticator);
                copy[offset + 2..offset + 18].fill(0);
                return hmac_md5(self.secret.as_bytes(), &copy) == response[offset + 2..offset + 18];
            }
            offset += size;
        }
        true
    }
}

fn radius_attrs(mut data: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let mut out = Vec::new();
    while data.len() >= 2 {
        let size = usize::from(data[1]);
        if size < 2 || size > data.len() {
            break;
        }
        out.push((data[0], data[2..size].to_vec()));
        data = &data[size..];
    }
    out
}

/// User-Password hiding (RFC 2865 5.2).
pub(super) fn pap_encrypt(password: &[u8], secret: &[u8], authenticator: &[u8; 16]) -> Vec<u8> {
    let mut padded = password.to_vec();
    let target = padded.len().div_ceil(16).clamp(1, 8) * 16;
    padded.resize(target, 0);
    let mut out = Vec::with_capacity(padded.len());
    let mut previous = authenticator.to_vec();
    for block in padded.chunks(16) {
        let mut input = secret.to_vec();
        input.extend_from_slice(&previous);
        let hash = md5(&input);
        let cipher: Vec<u8> = block.iter().zip(hash.iter()).map(|(a, b)| a ^ b).collect();
        out.extend_from_slice(&cipher);
        previous = cipher;
    }
    out
}

// --- Voucher ---------------------------------------------------------------

/// `Voucher::_authenticate` on `/conf/vouchers_<refid>.db`. The username is
/// passed as a hex literal so no text from the request reaches the SQL.
fn voucher_authenticate(server: &BTreeMap<String, String>, username: &str, password: &str) -> Outcome {
    let mut outcome = Outcome { username: username.to_string(), ..Outcome::default() };
    let refid = server.get("refid").cloned().unwrap_or_else(|| "default".into());
    if !refid.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return outcome;
    }
    let path = format!("/conf/vouchers_{refid}.db");
    if !std::path::Path::new(&path).exists() {
        return outcome;
    }
    let hex: String = username.bytes().map(|byte| format!("{byte:02X}")).collect();
    let query = format!("select username, password, validity, expirytime, starttime from vouchers where username = CAST(X'{hex}' AS TEXT);");
    let Ok(output) = Command::new("/usr/local/bin/sqlite3").args(["-json", &path, &query]).output() else { return outcome };
    let rows: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap_or_default();
    let Some(row) = rows.first() else { return outcome };
    if !password_verify(password, &row["password"].as_str().map(str::to_string).unwrap_or_default()) {
        return outcome;
    }
    let now = now_secs();
    let start = match row["starttime"].as_i64() {
        Some(start) => start,
        None => {
            let update = format!("update vouchers set starttime = {now} where username = CAST(X'{hex}' AS TEXT);");
            let _ = Command::new("/usr/local/bin/sqlite3").args([&path, &update]).output();
            now
        }
    };
    let expiry = row["expirytime"].as_i64();
    let validity = row["validity"].as_i64().unwrap_or(0);
    let never = expiry == Some(0);
    let not_expired = expiry.is_some_and(|expiry| expiry > 0 && expiry > now);
    if (never || not_expired) && now - start < validity {
        let remaining = validity - (now - start);
        let until = match expiry { Some(expiry) if expiry > 0 => expiry - now, _ => i64::MAX };
        outcome.properties.push(("session_timeout".into(), json!(remaining.min(until))));
        outcome.ok = true;
    }
    outcome
}

/// `AuthenticationFactory::get($name)->authenticate($user, $password)`.
pub(super) fn authenticate(document: &Document, server: &BTreeMap<String, String>, username: &str, password: &str) -> Outcome {
    authenticate_with(document, server, username, password, None)
}

/// `->preauth(['calling_station_id' => $mac])->authenticate(...)`: only the
/// RADIUS connector uses the calling station.
fn authenticate_with(document: &Document, server: &BTreeMap<String, String>, username: &str, password: &str, calling_station_id: Option<&str>) -> Outcome {
    let kind = server.get("type").map(String::as_str).unwrap_or("");
    let insensitive = server.get("caseInSensitiveUsernames").is_some_and(|value| !php_empty_text(value));
    let canonical = |name: &str| if insensitive { local_user(document, name, true).map(|user| text(user, "name")).unwrap_or_default() } else { name.to_string() };
    match kind {
        "local" => Outcome { ok: local_authenticate(document, username, password, false), username: username.to_string(), ..Outcome::default() },
        "totp" => {
            let totp = Totp::from(server);
            let seed = local_user(document, username, false).map(|user| text(user, "otp_seed")).unwrap_or_default();
            let ok = totp.check(&seed, password, now_secs()).is_some_and(|clear| local_authenticate(document, username, clear, false));
            Outcome { ok, username: username.to_string(), ..Outcome::default() }
        }
        "ldap" => {
            let mut outcome = Ldap::from(server).authenticate(username, password);
            outcome.username = canonical(username);
            outcome
        }
        "ldap-totp" => {
            let totp = Totp::from(server);
            let seed = local_user(document, username, insensitive).map(|user| text(user, "otp_seed")).unwrap_or_default();
            let mut outcome = match totp.check(&seed, password, now_secs()) {
                Some(clear) => Ldap::from(server).authenticate(username, clear),
                None => Outcome::default(),
            };
            outcome.username = canonical(username);
            outcome
        }
        "radius" => {
            let mut radius = Radius::from(server);
            radius.calling_station = calling_station_id.filter(|id| !id.is_empty()).unwrap_or_default().to_string();
            radius.authenticate(username, password)
        }
        "voucher" => voucher_authenticate(server, username, password),
        _ => Outcome { username: username.to_string(), ..Outcome::default() },
    }
}

/// `AuthenticationFactory::get($name)->preauth(...)->authenticate()` for the
/// captive portal: `None` when no server of that name exists, else whether
/// it authenticated and its `getLastAuthProperties()`.
pub(crate) fn portal_authenticate(document: &Document, name: &str, username: &str, password: &str, calling_station_id: Option<&str>) -> Option<(bool, Vec<(String, Value)>)> {
    // AuthenticationFactory::listServers() always offers "Local API" (type api).
    if name == "Local API" {
        return Some(api_authenticate(document, username, password));
    }
    let server = find_server(document, name)?;
    let outcome = authenticate_with(document, &server, username, password, calling_station_id);
    Some((outcome.ok, outcome.properties))
}

/// `Auth\API::_authenticate($key, $secret)`: the user holding the API key
/// (`key|hash` lines in `apikeys`), not disabled or expired, and the secret
/// verified against the stored hash; the property `username` is that user.
fn api_authenticate(document: &Document, key: &str, secret: &str) -> (bool, Vec<(String, Value)>) {
    let Some(system) = system(document) else { return (false, Vec::new()) };
    for user in system.children_named("user") {
        let hash = text(user, "apikeys").split('\n').find_map(|line| line.split_once('|').filter(|(stored, _)| *stored == key).map(|(_, hash)| hash.to_string()));
        let Some(hash) = hash else { continue };
        if !php_empty_text(&text(user, "disabled")) {
            return (false, Vec::new());
        }
        let expires = text(user, "expires");
        if !expires.is_empty() && expired(&expires) {
            return (false, Vec::new());
        }
        if password_verify(secret, &hash) {
            return (true, vec![("username".into(), Value::String(text(user, "name")))]);
        }
        return (false, Vec::new());
    }
    (false, Vec::new())
}

/// `Base::groupAllowed($username, $gid)`: the gid is one of the local user's groups.
pub(crate) fn portal_group_allowed(document: &Document, name: &str, username: &str, gid: &str) -> bool {
    let insensitive = find_server(document, name).is_some_and(|server| server.get("caseInSensitiveUsernames").is_some_and(|value| !php_empty_text(value)));
    let Some(user) = local_user(document, username, insensitive) else { return false };
    let uid = text(user, "uid");
    system(document).is_some_and(|system| {
        system.children_named("group").any(|group| group.children_named("member").any(|member| member.text().split(',').any(|id| id == uid)) && text(group, "gid") == gid)
    })
}

/// `Base::setGroupMembership`: link and unlink the local groups named by the
/// directory (`memberOf` / RADIUS `class`), creating the user first when
/// allowed; saves and sends `auth user changed` when anything moved.
async fn sync_groups(app: &App, username: &str, sync: &Value) {
    let memberof = sync["memberof"].as_str().unwrap_or("").to_string();
    let list = |key: &str| -> Vec<String> { sync[key].as_array().map(|items| items.iter().map(value_text).collect()).unwrap_or_default() };
    let (scope, default_groups) = (list("scope"), list("default"));
    let create = sync["create"] == true;
    let insensitive = sync["insensitive"] == true;
    let Ok(document) = crate::load_config(app) else { return };
    let mut ldap_groups: Vec<(String, String)> = default_groups.iter().map(|group| (group.clone(), group.clone())).collect();
    for member in memberof.split('\n') {
        if member.len() >= 3 && member[..3].eq_ignore_ascii_case("cn=") {
            let key = member[3..].split(',').next().unwrap_or("").to_lowercase();
            match ldap_groups.iter_mut().find(|(name, _)| *name == key) {
                Some(found) => found.1 = member.to_string(),
                None => ldap_groups.push((key, member.to_string())),
            }
        }
    }
    let groups: Vec<(String, Vec<String>)> = system(&document)
        .map(|system| system.children_named("group").map(|group| (text(group, "name").to_lowercase(), group.children_named("member").flat_map(|member| member.text().split(',').map(str::to_string).collect::<Vec<_>>()).collect())).collect())
        .unwrap_or_default();
    let known: Vec<String> = groups.iter().map(|(name, _)| name.clone()).collect();
    let sync_groups: Vec<String> = if scope.is_empty() { known } else { scope.iter().chain(default_groups.iter()).cloned().collect() };
    let mut uid = local_user(&document, username, insensitive).map(|user| text(user, "uid"));
    let user_groups: Vec<String> = uid.as_ref().map(|uid| groups.iter().filter(|(_, members)| members.contains(uid)).map(|(name, _)| name.clone()).collect()).unwrap_or_default();
    let in_user: Vec<&String> = sync_groups.iter().filter(|group| user_groups.contains(group)).collect();
    let in_ldap: Vec<&String> = sync_groups.iter().filter(|group| ldap_groups.iter().any(|(name, _)| name == *group)).collect();
    if in_user == in_ldap {
        return;
    }
    if uid.is_none() && create {
        let added = super::decode(&configd_text(app, &configdp("auth add user", &[username])).await);
        if added.is_some_and(|added| added["status"] == "ok") {
            uid = crate::load_config(app).ok().and_then(|document| local_user(&document, username, insensitive).map(|user| text(user, "uid")));
        }
    }
    let Some(uid) = uid else { return };
    {
        let _guard = app.inner.gate.lock().expect("lock");
        let Ok(mut document) = crate::load_config(app) else { return };
        let system_node = document.root.child_mut("system");
        let count = system_node.children_named("group").count();
        for index in 0..count {
            let Some(group) = nth_element_mut(system_node, "group", index) else { continue };
            let name = text(group, "name").to_lowercase();
            if !sync_groups.contains(&name) {
                continue;
            }
            let mut members: Vec<String> = group.children_named("member").flat_map(|member| member.text().split(',').map(str::to_string).collect::<Vec<_>>()).collect();
            let wanted = ldap_groups.iter().any(|(group, member)| *group == name && !member.is_empty());
            let present = members.contains(&uid);
            if present && !wanted {
                members.retain(|member| *member != uid);
            } else if !present && wanted {
                members.push(uid.clone());
            } else {
                continue;
            }
            // `$group->member = implode(',', $members)`: the first <member> in place.
            let mut first = true;
            group.retain_elements(|element| {
                if element.name != "member" {
                    return true;
                }
                std::mem::replace(&mut first, false)
            });
            let member = group.child_mut("member");
            member.set_text(&members.join(","));
        }
        if crate::store_config(app, &document).is_err() {
            return;
        }
    }
    configd_text(app, &configdp("auth user changed", &[username])).await;
}

/// `ACL::userUrlMasks($username)`: the user's own privilege patterns (no
/// source networks), then those of each group with its source networks.
pub(super) fn user_url_masks(document: &Document, username: &str) -> Vec<(String, Vec<String>)> {
    let privs = super::access::acl_privs();
    let patterns = |list: &str| -> Vec<String> {
        list.split(',').filter(|name| !name.is_empty()).filter_map(|name| privs.iter().find(|(id, _, _)| id == name)).flat_map(|(_, _, patterns)| patterns.iter().map(|pattern| pattern.trim().to_string())).collect()
    };
    let Some(system) = system(document) else { return Vec::new() };
    let Some(user) = system.children_named("user").filter(|user| text(user, "name") == username).last() else { return Vec::new() };
    let uid = text(user, "uid");
    let mut out: Vec<(String, Vec<String>)> = user.children_named("priv").flat_map(|node| patterns(&node.text())).map(|pattern| (pattern, Vec::new())).collect();
    for group in system.children_named("group") {
        let member = group.children_named("member").any(|node| node.text().split(',').any(|id| id == uid));
        if !member {
            continue;
        }
        let networks: Vec<String> = text(group, "source_networks").split(',').filter(|net| !net.is_empty()).map(str::to_string).collect();
        for node in group.children_named("priv") {
            out.extend(patterns(&node.text()).into_iter().map(|pattern| (pattern, networks.clone())));
        }
    }
    out
}

/// `getUserGroups($username)`: names of the groups holding the user's uid.
fn user_groups(document: &Document, username: &str) -> Vec<String> {
    let Some(system) = system(document) else { return Vec::new() };
    let Some(user) = system.children_named("user").find(|user| text(user, "name") == username) else { return Vec::new() };
    let uid = text(user, "uid");
    system
        .children_named("group")
        .filter(|group| group.children_named("member").any(|node| node.text().split(',').any(|id| id == uid)))
        .map(|group| text(group, "name"))
        .collect()
}

/// `diag_authentication.php` POST.
async fn tester(app: &App, body: &Value) -> Value {
    let field = |key: &str| body.get(key).map(value_text).unwrap_or_default();
    let (authmode, username, password) = (field("authmode"), field("username"), field("password"));
    let Ok(document) = crate::load_config(app) else { return json!({"result": "failed", "input_errors": ["The configuration could not be read."]}) };
    let mut errors = Vec::new();
    let server = find_server(&document, &authmode);
    if server.is_none() {
        errors.push(format!("{authmode} is not a valid authentication server"));
    }
    if php_empty_text(&username) || php_empty_text(&password) {
        errors.push("A username and password must be specified.".into());
    }
    let Some(server) = server.filter(|_| errors.is_empty()) else { return json!({"result": "failed", "input_errors": errors}) };
    let started = std::time::Instant::now();
    let outcome = {
        let (document, server, username, password) = (document.clone(), server.clone(), username.clone(), password.clone());
        tokio::task::spawn_blocking(move || authenticate(&document, &server, &username, &password)).await.unwrap_or_default()
    };
    if !outcome.ok {
        // Base::authenticate pads a failed attempt to two seconds.
        let left = std::time::Duration::from_secs(2).saturating_sub(started.elapsed());
        tokio::time::sleep(left).await;
        let mut errors = vec!["Authentication failed.".to_string()];
        errors.extend(outcome.errors.iter().map(|(name, value)| format!("{name}: {value}")));
        return json!({"result": "failed", "input_errors": errors});
    }
    let mut properties = Map::new();
    let mut sync = None;
    for (key, value) in &outcome.properties {
        if key == "__sync" {
            sync = Some(value.clone());
            continue;
        }
        let shown = match value {
            Value::Array(items) => items.iter().map(value_text).collect::<Vec<_>>().join(","),
            other => value_text(other),
        };
        properties.insert(key.clone(), json!(shown));
    }
    if let Some(sync) = sync {
        sync_groups(app, &username, &sync).await;
    }
    let document = crate::load_config(app).unwrap_or(document);
    let groups = user_groups(&document, &outcome.username);
    let locations: Vec<Value> = user_url_masks(&document, &username).into_iter().map(|(uri, networks)| json!([uri, networks.join(",")])).collect();
    json!({
        "result": "ok",
        "message": format!("User: {username} authenticated successfully."),
        "groups": groups,
        "locations": locations,
        "attributes": properties,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::system::testing::app_with;
    use crate::tests::{fake_configd, send};

    const CONFIG: &str = r#"<opnsense><system><hostname>fw</hostname><domain>lab</domain><group><name>admins</name><gid>1999</gid><member>0</member><priv>page-all</priv></group><group><name>staff</name><gid>2001</gid><member></member><priv>page-system-login-logout</priv><source_networks>10.0.0.0/8</source_networks></group><user><name>root</name><uid>0</uid><password>$6$abcdefgh$x</password></user><webgui><protocol>https</protocol></webgui><dnsserver/></system></opnsense>"#;

    fn ok(_event: &str) -> &'static str {
        "OK"
    }

    fn stored(dir: &std::path::Path) -> String {
        std::fs::read_to_string(dir.join("config.xml")).unwrap()
    }

    /// The XML with the indentation between tags removed.
    fn squeeze(xml: &str) -> String {
        xml.lines().map(str::trim).collect::<Vec<_>>().join("")
    }

    fn authserver_xml(config: &str) -> String {
        let start = config.find("<authserver>").unwrap_or(0);
        let end = config.rfind("</authserver>").map(|end| end + "</authserver>".len()).unwrap_or(0);
        squeeze(&config[start..end])
    }

    #[test]
    fn digests_and_tokens_match_the_standard_vectors() {
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(&sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(&hmac_md5(&[0x0b; 16], b"Hi There")), "9294727a3638bb1c13f48ef8158bfc9d");
        assert_eq!(hex(&hmac_sha1(&[0x0b; 20], b"Hi There")), "b617318655057264e28bc0b6fb378c8ef146be00");
        // RFC 6238 appendix B (SHA1, 8 digits).
        let totp = Totp { window: 30, length: 8, grace: 10, password_first: false };
        assert_eq!(totp.token(59, b"12345678901234567890"), "94287082");
        assert_eq!(totp.token(1111111109, b"12345678901234567890"), "07081804");
        assert_eq!(base32_decode("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"), b"12345678901234567890");
        // timesToCheck(): -10, 0, +10 around now with the defaults.
        let defaults = Totp::from(&BTreeMap::new());
        assert_eq!(defaults.moments(100), vec![90, 100, 110]);
        let seed = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let code = Totp { length: 6, ..defaults }.token(1_000_000, b"12345678901234567890");
        let totp = Totp::from(&BTreeMap::new());
        assert_eq!(totp.check(seed, &format!("{code}secret"), 1_000_000), Some("secret"));
        assert_eq!(totp.check(seed, "000000secret", 1_000_000).filter(|_| code != "000000"), None);
        let reversed = Totp { password_first: true, ..Totp::from(&BTreeMap::new()) };
        assert_eq!(reversed.check(seed, &format!("secret{code}"), 1_000_000), Some("secret"));
    }

    #[test]
    fn ldif_and_client_errors_parse_like_ldap_get_entries() {
        let ldif = "dn: cn=ada,ou=Users,dc=lab\ncn: ada\nmemberOf: cn=admins,ou=Groups,dc=lab\nmemberOf: cn=staff,ou=Groups,dc=lab\ndisplayName:: QWRhIEzDvHZlbGFjZQ==\n\ndn: ou=Users,dc=lab\nou: Users\n";
        let entries = parse_ldif(ldif);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].dn, "cn=ada,ou=Users,dc=lab");
        assert_eq!(entries[0].values("memberof").count(), 2);
        assert_eq!(entries[0].values("displayname").next().map(String::as_str), Some("Ada Lüvelace"));
        assert_eq!(ldap_errors("ldap_bind: Invalid credentials (49)\n\tadditional info: 80090308: LdapErr\n", Some(49)), vec![("error".to_string(), "80090308: LdapErr".to_string()), ("ldap_error".to_string(), "Invalid credentials".to_string())]);
        assert_eq!(ldap_errors("ldap_sasl_bind(SIMPLE): Can't contact LDAP server (-1)\n", Some(255)), vec![("ldap_error".to_string(), "Can't contact LDAP server".to_string())]);
        assert_eq!(ldap_escape_filter("a*(b)\\"), "a\\2a\\28b\\29\\5c");
        let (url, tls, standard) = ldap_url("StartTLS", "fe80::1", "389");
        assert_eq!((url.as_str(), tls, standard), ("ldap://[fe80::1]:389", true, false));
        // The client options PHP's connect() sets: version, StartTLS, TLS policy.
        let server: BTreeMap<String, String> = [("host", "ldap.lab"), ("ldap_port", "389"), ("ldap_urltype", "StartTLS"), ("ldap_protver", "2"), ("ldap_scope", "one")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let ldap = Ldap::from(&server);
        let command = ldap.client("ldapsearch");
        let args: Vec<String> = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert_eq!(args, ["-x", "-H", "ldap://ldap.lab:389", "-P", "2", "-o", "nettimeout=30", "-a", "search", "-ZZ"]);
        let envs: Vec<(String, String)> = command.get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|v| v.to_string_lossy().into_owned()).unwrap_or_default())).collect();
        assert!(envs.contains(&("LDAPTLS_REQCERT".to_string(), "hard".to_string())) && envs.contains(&("LDAPTLS_CACERT".to_string(), "/usr/local/etc/ssl/cert.pem".to_string())));
        let plain = Ldap::from(&[("host".to_string(), "ldap.lab".to_string()), ("ldap_urltype".to_string(), "TCP - Standard".to_string())].into_iter().collect());
        assert!(plain.client("ldapsearch").get_envs().any(|(k, v)| k == "LDAPTLS_REQCERT" && v.is_some_and(|v| v == "never")));
        assert_eq!((plain.version.as_str(), plain.scope.as_str(), plain.attr_memberof.as_str()), ("3", "subtree", "memberOf"));
    }

    #[tokio::test]
    async fn ldap_servers_are_validated_and_written_like_php() {
        let (app, dir) = app_with(CONFIG, std::env::temp_dir().join("no-configd"));
        let new = send(&app, "GET", "/api/auth/server/get", "").await;
        assert_eq!(new["server"]["type"], "ldap", "{new}");
        assert_eq!(new["server"]["ldap_protver"], 3);
        assert_eq!(new["server"]["radius_auth_port"], "1812");
        assert_eq!(new["server"]["otpLength"], "6");
        assert_eq!(new["server"]["radius_protocol"], "PAP");
        assert_eq!(new["server"]["sync_memberof_constraint"], true);
        assert_eq!(new["types"].as_array().unwrap().iter().map(|kind| kind["type"].as_str().unwrap()).collect::<Vec<_>>(), ["ldap", "ldap-totp", "totp", "radius", "voucher"]);
        assert_eq!(new["groups"], json!(["admins", "staff"]));
        // act=edit with an id that names no server: PHP's $pconfig stays blank.
        let blank = send(&app, "GET", "/api/auth/server/get/-", "").await;
        let blank_fields = blank["server"].as_object().unwrap();
        assert_eq!((&blank_fields["sync_memberof_groups"], &blank_fields["sync_default_groups"]), (&json!([]), &json!([])));
        assert!(blank_fields.iter().filter(|(key, _)| !key.starts_with("sync_") || key.as_str() == "sync_memberof_constraint").all(|(_, value)| value.is_null()), "{blank}");
        assert_eq!(blank["id"], Value::Null);

        let bad = send(&app, "POST", "/api/auth/server/set", r#"{"server":{"type":"ldap","name":"a,b","ldap_host":"bad host!","caseInSensitiveUsernames":""}}"#).await;
        assert_eq!(bad["result"], "failed");
        let errors: Vec<String> = bad["input_errors"].as_array().unwrap().iter().map(value_text).collect();
        assert!(errors.contains(&"The field Port value is required.".to_string()), "{bad}");
        assert!(errors.contains(&"The field Authentication container is required.".to_string()), "{bad}");
        assert!(errors.contains(&"The host name contains invalid characters.".to_string()), "{bad}");
        assert!(errors.contains(&"Invalid server name given.".to_string()), "{bad}");
        let local = send(&app, "POST", "/api/auth/server/set", r#"{"server":{"type":"totp","name":"Local Database","otpLength":"7"}}"#).await;
        let errors: Vec<String> = local["input_errors"].as_array().unwrap().iter().map(value_text).collect();
        assert_eq!(errors, ["Only token lengths of 6 or 8 characters are supported", "An authentication server with the same name already exists."]);
        assert!(!stored(&dir).contains("<authserver"));

        let posted = r#"{"server":{"type":"ldap","name":"agent-f1-test","ldap_host":"ldap.lab","ldap_port":"389","ldap_urltype":"TCP - Standard","ldap_protver":"3","ldap_binddn":"cn=bind,dc=lab","ldap_bindpw":"pw","ldap_scope":"subtree","ldap_basedn":"dc=lab","ldapauthcontainers":"ou=Users,dc=lab","ldap_extended_query":"","ldap_attr_user":"cn","ldap_read_properties":"on","sync_memberof":"on","ldap_attr_memberof":"","sync_memberof_constraint":"on","sync_default_groups":["admins","staff"],"caseInSensitiveUsernames":"1"}}"#;
        let saved = send(&app, "POST", "/api/auth/server/set", posted).await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let xml = authserver_xml(&stored(&dir));
        let refid = xml.split("<refid>").nth(1).and_then(|rest| rest.split('<').next()).unwrap().to_string();
        assert_eq!(refid.len(), 13);
        assert_eq!(
            xml,
            format!("<authserver><refid>{refid}</refid><type>ldap</type><name>agent-f1-test</name><host>ldap.lab</host><ldap_port>389</ldap_port><ldap_urltype>TCP - Standard</ldap_urltype><ldap_protver>3</ldap_protver><ldap_scope>subtree</ldap_scope><ldap_basedn>dc=lab</ldap_basedn><ldap_authcn>ou=Users,dc=lab</ldap_authcn><ldap_extended_query/><ldap_attr_user>cn</ldap_attr_user><ldap_binddn>cn=bind,dc=lab</ldap_binddn><ldap_bindpw>pw</ldap_bindpw><ldap_read_properties>1</ldap_read_properties><ldap_attr_memberof/><ldap_sync_memberof>1</ldap_sync_memberof><ldap_sync_memberof_constraint>1</ldap_sync_memberof_constraint><ldap_sync_memberof_groups/><ldap_sync_default_groups>admins,staff</ldap_sync_default_groups><caseInSensitiveUsernames>1</caseInSensitiveUsernames></authserver>")
        );
        // The new server goes after the other <system> children, before nothing else moved.
        assert!(stored(&dir).find("<dnsserver").unwrap() < stored(&dir).find("<authserver>").unwrap());
        let dup = send(&app, "POST", "/api/auth/server/set", posted).await;
        assert_eq!(dup["input_errors"], json!(["An authentication server with the same name already exists."]));

        // Edit keeps refid and order, drops unchecked booleans and the bind credentials.
        let edit = send(&app, "GET", "/api/auth/server/get/0", "").await;
        assert_eq!(edit["server"]["ldap_authcn"], "ou=Users,dc=lab", "{edit}");
        assert_eq!(edit["server"]["sync_default_groups"], json!(["admins", "staff"]));
        assert_eq!(edit["server"]["ldap_read_properties"], true);
        assert_eq!(edit["server"]["caseInSensitiveUsernames"], "1");
        let changed = r#"{"server":{"type":"ldap","name":"agent-f1-test","ldap_host":"10.0.0.5","ldap_port":"636","ldap_urltype":"SSL - Encrypted","ldap_protver":"3","ldap_binddn":"","ldap_bindpw":"","ldap_scope":"one","ldap_basedn":"dc=lab","ldapauthcontainers":"ou=Users,dc=lab","ldap_attr_user":"uid"}}"#;
        let saved = send(&app, "POST", "/api/auth/server/set/0", changed).await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let xml = authserver_xml(&stored(&dir));
        assert!(xml.starts_with(&format!("<authserver><refid>{refid}</refid><type>ldap</type><name>agent-f1-test</name><host>10.0.0.5</host><ldap_port>636</ldap_port>")), "{xml}");
        assert!(!xml.contains("ldap_binddn") && !xml.contains("ldap_read_properties") && !xml.contains("ldap_sync_memberof>"), "{xml}");
        assert!(xml.contains("<ldap_extended_query/>") && xml.contains("<caseInSensitiveUsernames/>"), "{xml}");

        let rows = send(&app, "GET", "/api/auth/server/search", "").await;
        assert_eq!(rows["rows"][0]["type_description"], "LDAP", "{rows}");
        assert_eq!(rows["rows"][0]["host"], "10.0.0.5");
        assert_eq!(rows["rows"][1], json!({"id": "1", "name": "Local Database", "type": "local", "type_description": "Local Database", "host": "fw", "deletable": "0"}));
        let deleted = send(&app, "POST", "/api/auth/server/del/0", "{}").await;
        assert_eq!(deleted["result"], "deleted");
        assert!(!stored(&dir).contains("<authserver"));
    }

    #[tokio::test]
    async fn radius_and_local_policy_follow_the_php_branches() {
        let (app, dir) = app_with(CONFIG, std::env::temp_dir().join("no-configd"));
        let missing = send(&app, "POST", "/api/auth/server/set", r#"{"server":{"type":"radius","name":"rad","radius_host":"192.0.2.9","radius_srvcs":"both","radius_auth_port":"1812","radius_timeout":"-1","radius_protocol":"PAP","radius_nasipaddress":"x","sync_create_local_users":"on"}}"#).await;
        let errors: Vec<String> = missing["input_errors"].as_array().unwrap().iter().map(value_text).collect();
        assert_eq!(errors[0], "The field Shared Secret is required.");
        assert!(errors.contains(&"Invalid NAS IP address specified".to_string()), "{missing}");
        assert!(errors.contains(&"RADIUS Timeout value must be numeric and positive.".to_string()), "{missing}");
        assert!(errors.iter().any(|error| error.starts_with("In order to automatically create users")), "{missing}");
        let saved = send(&app, "POST", "/api/auth/server/set", r#"{"server":{"type":"radius","name":"rad","radius_host":"192.0.2.9","radius_secret":"s3","radius_srvcs":"both","radius_auth_port":"1812","radius_acct_port":"1813","radius_timeout":"","radius_stationid":"","radius_protocol":"PAP","radius_nasipaddress":""}}"#).await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let xml = authserver_xml(&stored(&dir));
        assert!(xml.contains("<host>192.0.2.9</host><radius_secret>s3</radius_secret><radius_timeout>5</radius_timeout><radius_auth_port>1812</radius_auth_port><radius_acct_port>1813</radius_acct_port><sync_memberof_groups/><sync_default_groups/><radius_protocol>PAP</radius_protocol><radius_nasipaddress/></authserver>"), "{xml}");
        let edit = send(&app, "GET", "/api/auth/server/get/0", "").await;
        assert_eq!(edit["server"]["radius_srvcs"], "both");
        let saved = send(&app, "POST", "/api/auth/server/set/0", r#"{"server":{"type":"radius","name":"rad","radius_host":"192.0.2.9","radius_secret":"","radius_srvcs":"auth","radius_auth_port":"1645","radius_timeout":"3","radius_protocol":"PAP","radius_nasipaddress":""}}"#).await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let xml = authserver_xml(&stored(&dir));
        assert!(xml.contains("<radius_secret>s3</radius_secret><radius_timeout>3</radius_timeout><radius_auth_port>1645</radius_auth_port>") && !xml.contains("acct"), "{xml}");
        let edit = send(&app, "GET", "/api/auth/server/get/0", "").await;
        assert_eq!(edit["server"]["radius_srvcs"], "auth");

        // Local Database (the last row) edits the webgui policy instead.
        let saved = send(&app, "POST", "/api/auth/server/set/1", r#"{"server":{"type":"local","name":"Local Database","enable_password_policy_constraints":"on","password_policy_duration":"0","password_policy_length":"10","password_policy_complexity":"on"}}"#).await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let config = squeeze(&stored(&dir));
        assert!(config.contains("<webgui><protocol>https</protocol><enable_password_policy_constraints>on</enable_password_policy_constraints><password_policy_complexity>on</password_policy_complexity><password_policy_length>10</password_policy_length></webgui>"), "{config}");
        assert_eq!(config.matches("<authserver>").count(), 1);
        let policy = send(&app, "GET", "/api/auth/server/get/1", "").await;
        assert_eq!(policy["server"]["password_policy_length"], "10", "{policy}");
        assert_eq!(policy["server"]["password_policy_duration"], Value::Null);
    }

    /// A one-shot RADIUS server: accepts `ada`/`pw` (checking the hidden
    /// password and the Message-Authenticator) and answers with a Class.
    fn radius_server(secret: &'static str) -> (u16, std::thread::JoinHandle<bool>) {
        radius_server_for(secret, "PAP")
    }

    /// The MS-CHAP2-Response check a RADIUS server makes (RFC 2759 8.1 on the
    /// RFC 2548 attributes): recompute the NT-Response from the challenges.
    fn mschap_ok(attrs: &[(u8, Vec<u8>)], username: &[u8], password: &str) -> bool {
        let vendor = |kind: u8| {
            attrs.iter().filter(|(code, _)| *code == 26).find_map(|(_, value)| (value.len() > 6 && value[..4] == 311u32.to_be_bytes() && value[4] == kind && usize::from(value[5]) == value.len() - 4).then(|| value[6..].to_vec()))
        };
        let (Some(challenge), Some(response)) = (vendor(11), vendor(25)) else { return false };
        if challenge.len() != 16 || response.len() != 50 || response[0] != 1 || response[1] != 1 || response[18..26] != [0; 8] {
            return false;
        }
        let chap = super::super::mschap::ChapMsV2 { chapid: 1, peer_challenge: response[2..18].try_into().unwrap(), auth_challenge: challenge.try_into().unwrap() };
        let expected = super::super::mschap::challenge_response(&chap.challenge_hash(std::str::from_utf8(username).unwrap_or_default()), &super::super::mschap::nt_password_hash(password));
        attrs.iter().all(|(code, _)| *code != 2) && response[26..] == expected
    }

    fn radius_server_for(secret: &'static str, protocol: &'static str) -> (u16, std::thread::JoinHandle<bool>) {
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            let Ok((size, peer)) = socket.recv_from(&mut buffer) else { return false };
            let request = buffer[..size].to_vec();
            let mut authenticator = [0u8; 16];
            authenticator.copy_from_slice(&request[4..20]);
            let attrs = radius_attrs(&request[20..]);
            let user = attrs.iter().find(|(kind, _)| *kind == 1).map(|(_, value)| value.clone()).unwrap_or_default();
            let hidden = attrs.iter().find(|(kind, _)| *kind == 2).map(|(_, value)| value.clone()).unwrap_or_default();
            let mut copy = request.clone();
            copy[22..38].fill(0);
            let mac_ok = hmac_md5(secret.as_bytes(), &copy) == request[22..38];
            let credentials = if protocol == "MSCHAPv2" { mschap_ok(&attrs, &user, "pw") } else { hidden == pap_encrypt(b"pw", secret.as_bytes(), &authenticator) };
            let accept = mac_ok && user == b"ada" && credentials;
            let mut response = vec![if accept { 2 } else { 3 }, request[1], 0, 0];
            response.extend_from_slice(&[0; 16]);
            let class = b"cn=staff,ou=Groups,dc=lab";
            response.push(25);
            response.push((class.len() + 2) as u8);
            response.extend_from_slice(class);
            response.extend_from_slice(&[27, 6, 0, 0, 14, 16]);
            let length = response.len() as u16;
            response[2..4].copy_from_slice(&length.to_be_bytes());
            let mut check = response[..4].to_vec();
            check.extend_from_slice(&authenticator);
            check.extend_from_slice(&response[20..]);
            check.extend_from_slice(secret.as_bytes());
            let digest = md5(&check);
            response[4..20].copy_from_slice(&digest);
            socket.send_to(&response, peer).unwrap();
            accept
        });
        (port, handle)
    }

    #[tokio::test]
    async fn the_tester_authenticates_against_radius_and_syncs_groups() {
        let (radius_port, server) = radius_server("s3cret");
        let (socket, seen, thread) = fake_configd(ok, 1);
        let config = CONFIG.replace(
            "<webgui>",
            &format!("<user><name>ada</name><uid>2000</uid></user><authserver><refid>5f00aa</refid><type>radius</type><name>rad</name><host>127.0.0.1</host><radius_secret>s3cret</radius_secret><radius_timeout>2</radius_timeout><radius_auth_port>{radius_port}</radius_auth_port><sync_memberof>1</sync_memberof><sync_memberof_groups/><sync_default_groups/><radius_protocol>PAP</radius_protocol></authserver><webgui>"),
        );
        let (app, dir) = app_with(&config, socket);
        let listed = send(&app, "GET", "/api/auth/server/list", "").await;
        assert_eq!(listed, json!([{"id": "Local Database", "name": "Local Database"}, {"id": "rad", "name": "rad"}]));
        let missing = send(&app, "POST", "/api/auth/server/test", r#"{"authmode":"nope","username":"","password":""}"#).await;
        assert_eq!(missing["input_errors"], json!(["nope is not a valid authentication server", "A username and password must be specified."]));
        let tested = send(&app, "POST", "/api/auth/server/test", r#"{"authmode":"rad","username":"ada","password":"pw"}"#).await;
        assert!(server.join().unwrap(), "the RADIUS server rejected the request");
        assert_eq!(tested["result"], "ok", "{tested}");
        assert_eq!(tested["message"], "User: ada authenticated successfully.");
        assert_eq!(tested["attributes"], json!({"session_timeout": "3600", "class": "cn=staff,ou=Groups,dc=lab"}));
        // setGroupMembership linked ada (uid 2000) to staff (PHP keeps the empty
        // member of `explode(",", "")`) and told configd.
        assert_eq!(tested["groups"], json!(["staff"]));
        let locations = tested["locations"].as_array().unwrap();
        assert!(!locations.is_empty() && locations.iter().all(|item| item[1] == "10.0.0.0/8"), "{tested}");
        assert!(squeeze(&stored(&dir)).contains("<name>staff</name><gid>2001</gid><member>,2000</member>"), "{}", stored(&dir));
        thread.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), vec!["auth user changed 'ada'".to_string()]);
    }

    /// `case 'MSCHAPv2'` of `Radius::authenticate`: MS-CHAP-Challenge and
    /// MS-CHAP2-Response vendor attributes instead of User-Password.
    #[tokio::test]
    async fn the_tester_authenticates_against_radius_with_mschapv2() {
        for (password, expected) in [("pw", json!("ok")), ("wrong", json!("failed"))] {
            let (radius_port, server) = radius_server_for("s3cret", "MSCHAPv2");
            let config = CONFIG.replace(
                "<webgui>",
                &format!("<user><name>ada</name><uid>2000</uid></user><authserver><refid>5f00ab</refid><type>radius</type><name>rad</name><host>127.0.0.1</host><radius_secret>s3cret</radius_secret><radius_timeout>2</radius_timeout><radius_auth_port>{radius_port}</radius_auth_port><sync_memberof_groups/><sync_default_groups/><radius_protocol>MSCHAPv2</radius_protocol></authserver><webgui>"),
            );
            let (app, _dir) = app_with(&config, std::env::temp_dir().join("no-configd"));
            let body = format!(r#"{{"authmode":"rad","username":"ada","password":"{password}"}}"#);
            let tested = send(&app, "POST", "/api/auth/server/test", &body).await;
            assert_eq!(server.join().unwrap(), password == "pw");
            assert_eq!(tested["result"], expected, "{tested}");
            if password == "pw" {
                assert_eq!(tested["message"], "User: ada authenticated successfully.");
                assert_eq!(tested["attributes"], json!({"session_timeout": "3600"}));
            } else {
                // PHP only syslogs RADIUS errors: just "Authentication failed.".
                assert_eq!(tested["input_errors"], json!(["Authentication failed."]));
            }
        }
    }

    #[test]
    fn the_local_api_authenticator_checks_key_secret_and_user_state() {
        let hash = pipe("openssl", &["passwd", "-6", "-salt", "agentapi", "-stdin"], b"s3cret").expect("openssl").trim().to_string();
        let config = |extra: &str| Document::parse(&format!("<opnsense><system><user><name>ada</name>{extra}<apikeys>OTHER|x\nKEY1|{hash}</apikeys></user></system></opnsense>")).unwrap();
        let ok = portal_authenticate(&config(""), "Local API", "KEY1", "s3cret", None).unwrap();
        assert_eq!(ok, (true, vec![("username".to_string(), json!("ada"))]));
        assert!(!portal_authenticate(&config(""), "Local API", "KEY1", "wrong", None).unwrap().0);
        assert!(!portal_authenticate(&config(""), "Local API", "NOPE", "s3cret", None).unwrap().0);
        assert!(!portal_authenticate(&config("<disabled>1</disabled>"), "Local API", "KEY1", "s3cret", None).unwrap().0);
        assert!(!portal_authenticate(&config("<expires>01/01/2000</expires>"), "Local API", "KEY1", "s3cret", None).unwrap().0);
    }

    #[test]
    fn the_mschapv2_request_carries_the_vendor_attributes_in_php_order() {
        let mut server = BTreeMap::new();
        for (key, value) in [("host", "127.0.0.1"), ("radius_secret", "s3cret"), ("radius_protocol", "MSCHAPv2"), ("refid", "abc")] {
            server.insert(key.to_string(), value.to_string());
        }
        let chap = super::super::mschap::ChapMsV2 { chapid: 1, peer_challenge: [0x21; 16], auth_challenge: [0x5b; 16] };
        let packet = Radius::from(&server).request("User", "clientPass", 7, [9; 16], &chap);
        let kinds: Vec<u8> = radius_attrs(&packet[20..]).iter().map(|(kind, _)| *kind).collect();
        // Message-Authenticator, User-Name, Service-Type, Framed-Protocol,
        // NAS-Identifier, NAS-Port, NAS-Port-Type, then the two vendor attributes.
        assert_eq!(kinds, vec![80, 1, 6, 7, 32, 5, 61, 26, 26]);
        // A captive portal login adds the client MAC as Calling-Station-Id (31), after Called-Station-Id.
        let mut portal = Radius::from(&server);
        portal.called_station = "portal".into();
        portal.calling_station = "52:54:00:12:34:56".into();
        let portal_packet = portal.request("User", "clientPass", 7, [9; 16], &chap);
        let portal_attrs = radius_attrs(&portal_packet[20..]);
        let portal_kinds: Vec<u8> = portal_attrs.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(portal_kinds, vec![80, 1, 6, 7, 32, 5, 61, 30, 31, 26, 26]);
        assert_eq!(portal_attrs[8].1, b"52:54:00:12:34:56");
        let attrs = radius_attrs(&packet[20..]);
        assert_eq!(attrs[7].1[..6], [0, 0, 1, 0x37, 11, 18]);
        assert_eq!(attrs[7].1[6..], [0x5b; 16]);
        assert_eq!(attrs[8].1[..6], [0, 0, 1, 0x37, 25, 52]);
        assert!(mschap_ok(&attrs, b"User", "clientPass"));
        assert!(!mschap_ok(&attrs, b"User", "other"));
    }

    #[tokio::test]
    async fn the_tester_checks_local_passwords_and_lists_privileges() {
        let hash = pipe("openssl", &["passwd", "-6", "-salt", "agentf1", "-stdin"], b"secret").expect("openssl").trim().to_string();
        let config = CONFIG.replace("<password>$6$abcdefgh$x</password>", &format!("<password>{hash}</password>"));
        let (app, _dir) = app_with(&config, std::env::temp_dir().join("no-configd"));
        let tested = send(&app, "POST", "/api/auth/server/test", r#"{"authmode":"Local Database","username":"root","password":"secret"}"#).await;
        assert_eq!(tested["result"], "ok", "{tested}");
        assert_eq!(tested["groups"], json!(["admins"]));
        let locations = tested["locations"].as_array().unwrap();
        assert!(locations.iter().any(|item| item[0] == "*" && item[1] == ""), "{tested}");
        assert_eq!(tested["attributes"], json!({}));
        let started = std::time::Instant::now();
        let failed = send(&app, "POST", "/api/auth/server/test", r#"{"authmode":"Local Database","username":"root","password":"wrong"}"#).await;
        assert_eq!(failed["input_errors"], json!(["Authentication failed."]));
        assert!(started.elapsed() >= std::time::Duration::from_millis(1900));
    }
}
