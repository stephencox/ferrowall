//! `www/system_authservers.php`: System: Access: Servers. The GET is the page's list (the
//! configured servers, then Local Database), each server's edit values as its `act=edit`
//! branch reads them, the `act=new` defaults, the types with their options
//! (`listConfigOptions()`) and the local groups; the React page picks among them by `act`
//! and `id`. The POST is the page's save (validated in its order, written as its config array
//! writes) or its delete.
//!
//! `www/system_usermanager_settings_ldapacpicker.php`, the container picker, is a reading
//! POST: Task 4's LDAP connector lists the directory's containers.

use ferrowall_model::{Document, Element, Error};
use serde_json::{json, Map, Value};

use super::legacy::{set, set_list, unset, Page, Saved, Visit, Write};
use super::legacy_util::{do_input_validation, empty, is_hostname, is_ipaddr, list, text};
use crate::auth::authentication_factory::{server, Server};
use crate::auth::ldap::Ldap;
use crate::php::loose_eq;

pub const PAGE: Page = Page {
    name: "system_authservers.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

pub const PICKER: Page = Page {
    name: "system_usermanager_settings_ldapacpicker.php",
    get: picker_get,
    post: picker,
    prefetch: &[],
    reads: true,
};

/// How an option is edited.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Dropdown,
    Checkbox,
}

/// One of a type's options (`getConfigurationOptions()`).
struct Field {
    key: &'static str,
    label: &'static str,
    kind: Kind,
    help: Option<&'static str>,
    default: Option<Value>,
    options: &'static [&'static str],
    validate: fn(&str) -> Option<&'static str>,
}

fn none(_: &str) -> Option<&'static str> {
    None
}

/// `filter_var($value, FILTER_SANITIZE_NUMBER_INT)`: digits, `+` and `-`.
fn sanitize_int(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+' || *c == '-')
        .collect()
}

fn php_number(value: &str) -> Option<f64> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}

fn otp_length(value: &str) -> Option<&'static str> {
    (!(loose_eq(value, "6") || loose_eq(value, "8")))
        .then_some("Only token lengths of 6 or 8 characters are supported")
}

fn seconds(value: &str, message: &'static str) -> Option<&'static str> {
    (!php_empty(value) && !loose_eq(&sanitize_int(value), value)).then_some(message)
}

fn time_window(value: &str) -> Option<&'static str> {
    seconds(value, "Please enter a valid time window in seconds")
}

fn grace_period(value: &str) -> Option<&'static str> {
    seconds(value, "Please enter a valid grace period in seconds")
}

fn protocol(value: &str) -> Option<&'static str> {
    (!["PAP", "MSCHAPv2"].contains(&value)).then_some("Invalid protocol specified")
}

fn nas_ip(value: &str) -> Option<&'static str> {
    (!php_empty(value) && !is_ipaddr(value)).then_some("Invalid NAS IP address specified")
}

/// `$value != '' && (filter_var(...) != $value || $value < $least)`.
fn length(value: &str, least: f64, message: &'static str) -> Option<&'static str> {
    let below = php_number(value).is_some_and(|number| number < least);
    (!value.is_empty() && (!loose_eq(&sanitize_int(value), value) || below)).then_some(message)
}

fn username_length(value: &str) -> Option<&'static str> {
    length(
        value,
        1.0,
        "Username length must be a number or empty for default.",
    )
}

fn password_length(value: &str) -> Option<&'static str> {
    length(
        value,
        0.0,
        "Password length must be a number or empty for default.",
    )
}

fn case_insensitive() -> Field {
    Field {
        key: "caseInSensitiveUsernames",
        label: "Match case insensitive",
        kind: Kind::Checkbox,
        help: Some("Allow mixed case input when gathering local user settings."),
        default: None,
        options: &[],
        validate: none,
    }
}

fn totp_fields() -> Vec<Field> {
    vec![
        Field {
            key: "otpLength",
            label: "Token length",
            kind: Kind::Dropdown,
            help: Some("Token length to use"),
            default: Some(json!(6)),
            options: &["6", "8"],
            validate: otp_length,
        },
        Field {
            key: "timeWindow",
            label: "Time window",
            kind: Kind::Text,
            help: Some("The time period in which the token will be valid, default is 30 seconds."),
            default: Some(Value::Null),
            options: &[],
            validate: time_window,
        },
        Field {
            key: "graceperiod",
            label: "Grace period",
            kind: Kind::Text,
            help: Some("Time in seconds in which this server and the token may differ, default is 10 seconds. Set higher for a less secure easier match."),
            default: Some(Value::Null),
            options: &[],
            validate: grace_period,
        },
        Field {
            key: "passwordFirst",
            label: "Reverse token order",
            kind: Kind::Checkbox,
            help: Some("Checking this box requires the token after the password. Default requires the token before the password."),
            default: None,
            options: &[],
            validate: none,
        },
    ]
}

/// `listConfigOptions()`: each type with its description and options, in the factory's order.
fn types() -> Vec<(&'static str, &'static str, Vec<Field>)> {
    let mut ldap_totp = totp_fields();
    ldap_totp.push(case_insensitive());
    vec![
        ("ldap", "LDAP", vec![case_insensitive()]),
        ("ldap-totp", "LDAP + Timebased One Time Password", ldap_totp),
        ("totp", "Local + Timebased One Time Password", totp_fields()),
        (
            "radius",
            "Radius",
            vec![
                Field {
                    key: "radius_protocol",
                    label: "Protocol",
                    kind: Kind::Dropdown,
                    help: None,
                    default: Some(json!("PAP")),
                    options: &["PAP", "MSCHAPv2"],
                    validate: protocol,
                },
                Field {
                    key: "radius_nasipaddress",
                    label: "NAS IP address",
                    kind: Kind::Text,
                    help: None,
                    default: Some(json!("")),
                    options: &[],
                    validate: nas_ip,
                },
            ],
        ),
        (
            "voucher",
            "Voucher",
            vec![
                Field {
                    key: "simplePasswords",
                    label: "Use simple passwords (less secure)",
                    kind: Kind::Checkbox,
                    help: Some("Use simple (less secure) passwords, which are easier to read"),
                    default: None,
                    options: &[],
                    validate: none,
                },
                Field {
                    key: "usernameLength",
                    label: "Username length",
                    kind: Kind::Text,
                    help: Some("Specify alternative username length for generating vouchers"),
                    default: Some(Value::Null),
                    options: &[],
                    validate: username_length,
                },
                Field {
                    key: "passwordLength",
                    label: "Password length",
                    kind: Kind::Text,
                    help: Some("Specify alternative password length for generating vouchers"),
                    default: Some(Value::Null),
                    options: &[],
                    validate: password_length,
                },
            ],
        ),
    ]
}

fn fields_of(kind: &str) -> Vec<Field> {
    types()
        .into_iter()
        .find(|(name, ..)| *name == kind)
        .map(|(_, _, fields)| fields)
        .unwrap_or_default()
}

/// The local Database's password policy, kept in `system/webgui`.
const POLICY: [&str; 5] = [
    "password_policy_duration",
    "enable_password_policy_constraints",
    "password_policy_complexity",
    "password_policy_compliance",
    "password_policy_length",
];

fn php_empty(value: &str) -> bool {
    value.is_empty() || value == "0"
}

/// `config_read_array('system', 'authserver')`: the configured servers (an empty
/// `<authserver/>` is the empty list PHP wrote).
fn servers(doc: &Document) -> Vec<&Element> {
    doc.root
        .child("system")
        .into_iter()
        .flat_map(|system| system.children_named("authserver"))
        .filter(|server| server.elements().next().is_some())
        .collect()
}

/// A server's setting as PHP's config array has it: its text, or null when it has none.
fn value(server: &Element, key: &str) -> Value {
    server
        .child(key)
        .map_or(Value::Null, |found| json!(found.text()))
}

fn setting(server: &Element, key: &str) -> String {
    server.child(key).map(Element::text).unwrap_or_default()
}

fn flag(server: &Element, key: &str) -> bool {
    !php_empty(&setting(server, key))
}

fn split(server: &Element, key: &str) -> Value {
    let found = setting(server, key);
    if php_empty(&found) {
        json!([])
    } else {
        json!(found.split(',').collect::<Vec<_>>())
    }
}

/// `$all_authfields`: each is null unless the branch set it.
const ALL_FIELDS: [&str; 30] = [
    "enable_password_policy_constraints",
    "ldap_attr_user",
    "ldap_authcn",
    "ldap_basedn",
    "ldap_binddn",
    "ldap_bindpw",
    "ldap_extended_query",
    "ldap_host",
    "ldap_port",
    "ldap_protver",
    "ldap_read_properties",
    "ldap_scope",
    "ldap_urltype",
    "name",
    "password_policy_complexity",
    "password_policy_compliance",
    "password_policy_duration",
    "password_policy_length",
    "radius_acct_port",
    "radius_auth_port",
    "radius_host",
    "radius_secret",
    "radius_srvcs",
    "radius_timeout",
    "radius_stationid",
    "sync_create_local_users",
    "sync_memberof",
    "ldap_attr_memberof",
    "sync_memberof_constraint",
    "type",
];

fn fill(mut p: Map<String, Value>) -> Value {
    for key in ALL_FIELDS {
        p.entry(key).or_insert(Value::Null);
    }
    Value::Object(p)
}

/// The `act=new` branch's defaults.
fn new_pconfig() -> Value {
    let mut p = Map::new();
    p.insert("sync_memberof_groups".into(), json!([]));
    p.insert("sync_default_groups".into(), json!([]));
    p.insert("ldap_protver".into(), json!(3));
    p.insert("radius_srvcs".into(), json!("both"));
    p.insert("radius_auth_port".into(), json!("1812"));
    p.insert("radius_acct_port".into(), json!("1813"));
    p.insert("type".into(), json!("ldap"));
    p.insert("sync_memberof_constraint".into(), json!(true));
    for (_, _, fields) in types() {
        for field in fields {
            let filled = p
                .get(field.key)
                .is_some_and(|found| !matches!(found, Value::Null) && found != "" && found != "0");
            if let Some(default) = field.default.filter(|default| {
                !matches!(default, Value::Null) && default != "" && default != "0"
            }) {
                if !filled {
                    p.insert(field.key.into(), default);
                }
            }
        }
    }
    fill(p)
}

/// The `act=edit` branch for one server (`webgui` for Local Database's policy).
/// The `act=edit` branch's LDAP settings.
fn ldap_edit(p: &mut Map<String, Value>, server: &Element) {
    let put = |p: &mut Map<String, Value>, key: &str, found: Value| {
        p.insert(key.into(), found);
    };
    put(p, "ldap_host", value(server, "host"));
    for key in [
        "ldap_port",
        "ldap_urltype",
        "ldap_protver",
        "ldap_scope",
        "ldap_basedn",
        "ldap_authcn",
        "ldap_extended_query",
        "ldap_attr_user",
    ] {
        put(p, key, value(server, key));
    }
    put(p, "ldap_binddn", json!(setting(server, "ldap_binddn")));
    put(p, "ldap_bindpw", json!(setting(server, "ldap_bindpw")));
    put(
        p,
        "ldap_read_properties",
        json!(flag(server, "ldap_read_properties")),
    );
    put(
        p,
        "sync_memberof",
        json!(flag(server, "ldap_sync_memberof")),
    );
    put(
        p,
        "ldap_attr_memberof",
        json!(setting(server, "ldap_attr_memberof")),
    );
    put(
        p,
        "sync_memberof_constraint",
        json!(flag(server, "ldap_sync_memberof_constraint")),
    );
    put(
        p,
        "sync_create_local_users",
        json!(flag(server, "ldap_sync_create_local_users")),
    );
    put(
        p,
        "sync_memberof_groups",
        split(server, "ldap_sync_memberof_groups"),
    );
    put(
        p,
        "sync_default_groups",
        split(server, "ldap_sync_default_groups"),
    );
}

/// The `act=edit` branch's RADIUS settings.
fn radius_edit(p: &mut Map<String, Value>, server: &Element) {
    let put = |p: &mut Map<String, Value>, key: &str, found: Value| {
        p.insert(key.into(), found);
    };
    put(p, "radius_host", json!(setting(server, "host")));
    for key in [
        "radius_auth_port",
        "radius_acct_port",
        "radius_secret",
        "radius_timeout",
        "radius_stationid",
    ] {
        put(p, key, json!(setting(server, key)));
    }
    let both = !php_empty(&setting(server, "radius_auth_port"))
        && !php_empty(&setting(server, "radius_acct_port"));
    put(p, "radius_srvcs", json!(if both { "both" } else { "auth" }));
    if php_empty(&setting(server, "radius_auth_port")) {
        put(p, "radius_auth_port", json!(1812));
    }
    put(p, "sync_memberof", json!(flag(server, "sync_memberof")));
    put(
        p,
        "ldap_attr_memberof",
        json!(setting(server, "ldap_attr_memberof")),
    );
    put(
        p,
        "sync_create_local_users",
        json!(flag(server, "sync_create_local_users")),
    );
    put(
        p,
        "sync_memberof_groups",
        split(server, "sync_memberof_groups"),
    );
    put(
        p,
        "sync_default_groups",
        split(server, "sync_default_groups"),
    );
}

/// The `act=edit` branch's password policy, from `system/webgui`.
fn local_edit(p: &mut Map<String, Value>, webgui: Option<&Element>) {
    let put = |p: &mut Map<String, Value>, key: &str, found: Value| {
        p.insert(key.into(), found);
    };
    for key in POLICY {
        let found = webgui
            .map(|webgui| setting(webgui, key))
            .unwrap_or_default();
        put(
            p,
            key,
            if php_empty(&found) {
                Value::Null
            } else {
                json!(found)
            },
        );
    }
}

fn edit_pconfig(server: &Element, webgui: Option<&Element>) -> Value {
    let kind = setting(server, "type");
    let mut p = Map::new();
    p.insert("sync_memberof_groups".into(), json!([]));
    p.insert("sync_default_groups".into(), json!([]));
    p.insert("type".into(), json!(kind));
    p.insert("name".into(), value(server, "name"));
    if kind == "ldap" || kind == "ldap-totp" {
        ldap_edit(&mut p, server);
    } else if kind == "radius" {
        radius_edit(&mut p, server);
    } else if kind == "local" {
        local_edit(&mut p, webgui);
    }
    for field in fields_of(&kind) {
        p.insert(field.key.into(), value(server, field.key));
    }
    fill(p)
}

/// Local Database, as the page appends it to the list.
fn local_database(name: &str) -> Element {
    let mut local = Element::new("authserver");
    local.append_element("name").set_text(name);
    local.append_element("type").set_text("local");
    local
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let doc = &*visit.doc;
    let catalog = visit.catalog;
    let system = doc.root.child("system");
    let webgui = system.and_then(|system| system.child("webgui"));
    let hostname = system
        .map(|system| setting(system, "hostname"))
        .unwrap_or_default();
    let described = types();
    let local = local_database(catalog.gettext("Local Database"));
    let mut list: Vec<&Element> = servers(doc);
    list.push(&local);
    let rows: Vec<Value> = list
        .iter()
        .enumerate()
        .map(|(id, found)| {
            let kind = setting(found, "type");
            let name = setting(found, "name");
            let description = described
                .iter()
                .find(|(known, ..)| *known == kind)
                .map_or(name.clone(), |(_, description, _)| {
                    catalog.gettext(description).to_string()
                });
            let host = setting(found, "host");
            json!({
                "id": id,
                "name": name,
                "type": kind,
                "description": description,
                "host": if php_empty(&host) { hostname.clone() } else { host },
                "pconfig": edit_pconfig(found, webgui),
            })
        })
        .collect();
    let kinds: Vec<Value> = described
        .iter()
        .map(|(kind, description, fields)| {
            json!({
                "type": kind,
                "description": catalog.gettext(description),
                "fields": fields.iter().map(|field| json!({
                    "name": field.key,
                    "label": catalog.gettext(field.label),
                    "type": match field.kind {
                        Kind::Text => "text",
                        Kind::Dropdown => "dropdown",
                        Kind::Checkbox => "checkbox",
                    },
                    "help": field.help.map(|help| catalog.gettext(help)),
                    "default": field.default.clone().unwrap_or(Value::Null),
                    "options": field.options,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let groups: Vec<String> = system
        .into_iter()
        .flat_map(|system| system.children_named("group"))
        .map(|group| setting(group, "name"))
        .collect();
    Ok(json!({
        "servers": rows,
        "new": new_pconfig(),
        "types": kinds,
        "groups": groups,
    }))
}

/// `isset($a_server[$_POST['id']])`: the list index, Local Database last.
fn posted_id(post: &Value, count: usize) -> Option<usize> {
    let id = text(post, "id");
    id.parse::<usize>()
        .ok()
        .filter(|index| index.to_string() == id && *index <= count)
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let count = servers(visit.doc).len();
    let id = posted_id(post, count);
    if post.get("save").is_some() {
        let errors = validate(visit, post, id);
        if !errors.is_empty() {
            return Saved::Invalid(errors);
        }
        save(visit, post, id);
        return saved(Write::Default);
    }
    if text(post, "act") == "del" {
        if let Some(id) = id {
            let name = if id == count {
                visit.catalog.gettext("Local Database").to_string()
            } else {
                setting(servers(visit.doc)[id], "name")
            };
            if let Some(system) = visit.doc.root.child_mut("system") {
                system.children.retain(|node| {
                    !matches!(node, ferrowall_model::Node::Element(found)
                        if found.name == "authserver" && found.elements().next().is_some() && setting(found, "name") == name)
                });
            }
            keep_list(visit.doc);
            return saved(Write::Described(format!(
                "Authentication server \"{name}\" deleted."
            )));
        }
    }
    Saved::Page {
        answer: json!({"result": "unchanged"}),
        write: None,
        steps: Vec::new(),
    }
}

/// The page sends the browser back to the list, with no message.
fn saved(write: Write) -> Saved {
    Saved::Page {
        answer: json!({"result": "saved", "savemsg": null}),
        write: Some(write),
        steps: Vec::new(),
    }
}

/// The page's checks, in its order.
fn validate(visit: &Visit, post: &Value, id: Option<usize>) -> Vec<String> {
    let catalog = visit.catalog;
    let mut errors = Vec::new();
    let kind = text(post, "type");
    if kind == "ldap" || kind == "ldap-totp" {
        let mut required = vec![
            ("name", "Descriptive name"),
            ("type", "Type"),
            ("ldap_host", "Hostname or IP"),
            ("ldap_port", "Port value"),
            ("ldap_urltype", "Transport"),
            ("ldap_protver", "Protocol version"),
            ("ldap_scope", "Search level"),
            ("ldap_attr_user", "User naming Attribute"),
            ("ldapauthcontainers", "Authentication container"),
        ];
        if !empty(post.get("ldap_binddn")) && !empty(post.get("ldap_bindpw")) {
            required.push(("ldap_binddn", "Bind user DN"));
            required.push(("ldap_bindpw", "Bind Password"));
        }
        do_input_validation(post, &required, catalog, &mut errors);
    } else if kind == "radius" {
        let mut required = vec![
            ("name", "Descriptive name"),
            ("type", "Type"),
            ("radius_host", "Hostname or IP"),
            ("radius_srvcs", "Services"),
        ];
        let services = text(post, "radius_srvcs");
        if services == "both" || services == "auth" {
            required.push(("radius_auth_port", "Authentication port value"));
        }
        // `$id == null`: a new server ("0" == null is false, null comparing as "").
        if id.is_none() {
            required.push(("radius_secret", "Shared Secret"));
        }
        do_input_validation(post, &required, catalog, &mut errors);
    }
    for field in fields_of(&kind) {
        if let Some(message) = (field.validate)(&text(post, field.key)) {
            errors.push(catalog.gettext(message).to_string());
        }
    }
    for key in ["ldap_host", "radius_host"] {
        let host = text(post, key);
        if !php_empty(&host) && !(is_hostname(&host) || is_ipaddr(&host)) {
            errors.push(
                catalog
                    .gettext("The host name contains invalid characters.")
                    .into(),
            );
        }
    }
    let name = text(post, "name");
    if id.is_none() && !matches!(server(visit.doc, &name), Server::Unknown) {
        errors.push(
            catalog
                .gettext("An authentication server with the same name already exists.")
                .into(),
        );
    }
    let timeout = text(post, "radius_timeout");
    if kind == "radius"
        && post.get("radius_timeout").is_some()
        && !php_empty(&timeout)
        && php_number(&timeout).is_none_or(|number| number <= 0.0)
    {
        errors.push(
            catalog
                .gettext("RADIUS Timeout value must be numeric and positive.")
                .into(),
        );
    }
    if php_empty(&name) {
        errors.push(catalog.gettext("A server name must be provided.").into());
    } else if name.contains(',') {
        errors.push(catalog.gettext("Invalid server name given.").into());
    }
    if !empty(post.get("sync_create_local_users"))
        && empty(post.get("sync_default_groups"))
        && empty(post.get("sync_memberof"))
    {
        errors.push(catalog.gettext("In order to automatically create users, a group policy needs to be configured (either choosing default groups and/or fetching the ones from the provider with the Synchronize groups option) otherwise you will end up with empty users.").into());
    }
    errors
}

/// `uniqid()`: the time as 8 + 5 hex digits.
fn uniqid() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:08x}{:05x}", now.as_secs(), now.subsec_micros())
}

/// `$server[$key] = true|false`: true is `1`, false is left out of the config.
fn put_flag(server: &mut Element, key: &str, on: bool) {
    if on {
        set(server, key, "1");
    } else {
        unset(server, key);
    }
}

/// `!empty($list) ? implode(",", $list) : []`.
fn put_groups(server: &mut Element, key: &str, post: &Value, name: &str) {
    let groups = list(post, name);
    if groups.is_empty() {
        set_list(server, key, &[]);
    } else {
        set(server, key, &groups.join(","));
    }
}

/// The save's LDAP settings.
fn ldap_save(server: &mut Element, post: &Value) {
    let flagged = |name: &str| !empty(post.get(name));
    let put = |server: &mut Element, key: &str, name: &str| set(server, key, &text(post, name));
    put(server, "host", "ldap_host");
    for key in [
        "ldap_port",
        "ldap_urltype",
        "ldap_protver",
        "ldap_scope",
        "ldap_basedn",
    ] {
        put(server, key, key);
    }
    put(server, "ldap_authcn", "ldapauthcontainers");
    put(server, "ldap_extended_query", "ldap_extended_query");
    put(server, "ldap_attr_user", "ldap_attr_user");
    if flagged("ldap_binddn") && flagged("ldap_bindpw") {
        put(server, "ldap_binddn", "ldap_binddn");
        put(server, "ldap_bindpw", "ldap_bindpw");
    } else {
        unset(server, "ldap_binddn");
        unset(server, "ldap_bindpw");
    }
    put_flag(
        server,
        "ldap_read_properties",
        flagged("ldap_read_properties"),
    );
    put(server, "ldap_attr_memberof", "ldap_attr_memberof");
    put_flag(server, "ldap_sync_memberof", flagged("sync_memberof"));
    put_flag(
        server,
        "ldap_sync_memberof_constraint",
        flagged("sync_memberof_constraint"),
    );
    put_groups(
        server,
        "ldap_sync_memberof_groups",
        post,
        "sync_memberof_groups",
    );
    put_groups(
        server,
        "ldap_sync_default_groups",
        post,
        "sync_default_groups",
    );
    put_flag(
        server,
        "ldap_sync_create_local_users",
        flagged("sync_create_local_users"),
    );
}

/// The save's RADIUS settings.
fn radius_save(server: &mut Element, post: &Value) {
    let flagged = |name: &str| !empty(post.get(name));
    let put = |server: &mut Element, key: &str, name: &str| set(server, key, &text(post, name));
    put(server, "host", "radius_host");
    if flagged("radius_secret") {
        put(server, "radius_secret", "radius_secret");
    }
    if flagged("radius_timeout") {
        put(server, "radius_timeout", "radius_timeout");
    } else {
        set(server, "radius_timeout", "5");
    }
    if flagged("radius_stationid") {
        put(server, "radius_stationid", "radius_stationid");
    } else {
        unset(server, "radius_stationid");
    }
    match text(post, "radius_srvcs").as_str() {
        "both" => {
            put(server, "radius_auth_port", "radius_auth_port");
            put(server, "radius_acct_port", "radius_acct_port");
        }
        "auth" => {
            put(server, "radius_auth_port", "radius_auth_port");
            unset(server, "radius_acct_port");
        }
        _ => {}
    }
    put_flag(server, "sync_memberof", flagged("sync_memberof"));
    put_groups(server, "sync_memberof_groups", post, "sync_memberof_groups");
    put_groups(server, "sync_default_groups", post, "sync_default_groups");
    put_flag(
        server,
        "sync_create_local_users",
        flagged("sync_create_local_users"),
    );
}

/// The save's password policy, into `system/webgui`.
fn local_save(visit: &mut Visit, post: &Value) {
    let flagged = |name: &str| !empty(post.get(name));
    let system = super::legacy::section(visit.doc, "system");
    if system.child("webgui").is_none() {
        system.append_element("webgui");
    }
    if let Some(webgui) = system.child_mut("webgui") {
        for key in POLICY {
            if flagged(key) {
                set(webgui, key, &text(post, key));
            } else {
                unset(webgui, key);
            }
        }
    }
}

/// The save: the server as the page builds it, put back in its place or appended.
fn save(visit: &mut Visit, post: &Value, id: Option<usize>) {
    let count = servers(visit.doc).len();
    let mut server = match id {
        Some(id) if id < count => servers(visit.doc)[id].clone(),
        Some(_) => local_database("Local Database"),
        None => {
            let mut fresh = Element::new("authserver");
            set(&mut fresh, "refid", &uniqid());
            set(&mut fresh, "type", &text(post, "type"));
            set(&mut fresh, "name", &text(post, "name"));
            fresh
        }
    };
    let kind = setting(&server, "type");
    if kind == "ldap" || kind == "ldap-totp" {
        ldap_save(&mut server, post);
    } else if kind == "radius" {
        radius_save(&mut server, post);
    } else if kind == "local" {
        local_save(visit, post);
    }
    for field in fields_of(&kind) {
        set(&mut server, field.key, &text(post, field.key));
    }
    if kind != "local" {
        let system = super::legacy::section(visit.doc, "system");
        match id.filter(|id| *id < count) {
            Some(id) => {
                if let Some(slot) = system
                    .children
                    .iter_mut()
                    .filter_map(|node| match node {
                        ferrowall_model::Node::Element(found)
                            if found.name == "authserver" && found.elements().next().is_some() =>
                        {
                            Some(found)
                        }
                        _ => None,
                    })
                    .nth(id)
                {
                    *slot = server;
                }
            }
            None => {
                // An empty `<authserver/>` was PHP's empty list; it is the list no more.
                drop_empty(system);
                system.children.push(ferrowall_model::Node::Element(server));
            }
        }
    }
    keep_list(visit.doc);
}

fn drop_empty(system: &mut Element) {
    system.children.retain(|node| {
        !matches!(node, ferrowall_model::Node::Element(found)
            if found.name == "authserver" && found.elements().next().is_none())
    });
}

/// `config_read_array('system', 'authserver')` made the list: with no server left it is
/// written as one empty `<authserver/>`.
fn keep_list(doc: &mut Document) {
    let system = super::legacy::section(doc, "system");
    if system.child("authserver").is_none() {
        system.append_element("authserver");
    }
}

fn picker_get(_: &Visit) -> Result<Value, Error> {
    Ok(json!([]))
}

/// The picker: the directory's containers, each marked when the form already names it.
fn picker(_: &mut Visit, post: &Value) -> Saved {
    let field = |name: &str| text(post, name);
    let mut answer = Vec::new();
    if post.get("basedn").is_some() && post.get("host").is_some() {
        let chosen: Vec<String> = if post.get("authcn").is_some() {
            field("authcn").split(';').map(String::from).collect()
        } else {
            Vec::new()
        };
        let ldap = Ldap::picker(
            &field("host"),
            &field("port"),
            &field("urltype"),
            &field("basedn"),
            &field("binddn"),
            &field("bindpw"),
        );
        if let Ok(found) = ldap.list_containers() {
            for container in found {
                let selected = chosen.contains(&container);
                answer.push(json!({"value": container, "selected": selected}));
            }
        }
    }
    Saved::Page {
        answer: Value::Array(answer),
        write: None,
        steps: Vec::new(),
    }
}
