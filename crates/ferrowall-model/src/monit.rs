//! `models/OPNsense/Monit/Monit.php`'s own `performValidation()`: for each changed field
//! (every field in full), in the model's order:
//! - an alert's inverted selection (`noton`) without events, on both fields;
//! - a test linked to a service: its type changed away from Custom, or a condition that
//!   would give it another type than Custom or its own; a link up or down condition on a
//!   network service that then has both;
//! - a service's tests: each one's type allowed for the service type, and not both link up
//!   and link down on a network service; a process service with neither pidfile nor match;
//!   a remote host without an address; a network service with neither address nor
//!   interface; a file, fifo, filesystem, directory or custom service without a path.
//!
//! The same pass stores each changed condition's test type in its test (`derive()`), unless
//! a linked test would change type: ferrowall keeps validation pure and stores it when the
//! model is saved, as IPsec's key pairs do. `getTestType()`'s table is PHP's, its spelling
//! kept (`Permisssion`). Since 26.7.11 a custom service needs a path too, and an inverted
//! poll time a cron-style poll time.

use std::sync::LazyLock;

use regex::Regex;

use crate::fields::Context;
use crate::validation::Message;
use crate::{php, Field};

pub const CLASS: &str = r"OPNsense\Monit\Monit";

/// `$serviceTestMapping`: the test types each service type allows.
const SERVICE_TESTS: [(&str, &[&str]); 9] = [
    (
        "process",
        &[
            "Existence",
            "ProcessResource",
            "ProcessDiskIO",
            "UID",
            "GID",
            "PID",
            "PPID",
            "Uptime",
            "Connection",
            "Custom",
        ],
    ),
    (
        "file",
        &[
            "Existence",
            "FileChecksum",
            "Timestamp",
            "FileSize",
            "FileContent",
            "Permisssion",
            "UID",
            "GID",
            "Custom",
        ],
    ),
    (
        "fifo",
        &[
            "Existence",
            "Timestamp",
            "Permisssion",
            "UID",
            "GID",
            "Custom",
        ],
    ),
    (
        "filesystem",
        &[
            "Existence",
            "FilesystemMountFlags",
            "SpaceUsage",
            "InodeUsage",
            "DiskIO",
            "Permisssion",
            "Custom",
        ],
    ),
    (
        "directory",
        &[
            "Existence",
            "Timestamp",
            "Permisssion",
            "UID",
            "GID",
            "Custom",
        ],
    ),
    ("host", &["NetworkPing", "Connection", "Custom"]),
    ("system", &["SystemResource", "Uptime", "Custom"]),
    ("custom", &["ProgramStatus", "Custom"]),
    ("network", &["NetworkInterface", "Custom"]),
];

/// `$conditionPatterns`, in PHP's order: each test type's condition operands.
const CONDITION_PATTERNS: &[(&str, &[&str])] = &[
    ("Existence", &["exist", "not exist"]),
    (
        "SystemResource",
        &[
            "loadavg (1min)",
            "loadavg (5min)",
            "loadavg (15min)",
            "cpu usage",
            "cpu user usage",
            "cpu system usage",
            "cpu wait usage",
            "memory usage",
            "swap usage",
        ],
    ),
    (
        "ProcessResource",
        &[
            "cpu",
            "total cpu",
            "threads",
            "children",
            "memory usage",
            "total memory usage",
        ],
    ),
    ("ProcessDiskIO", &["disk read rate", "disk write rate"]),
    (
        "FileChecksum",
        &[
            "failed md5 checksum",
            "changed md5 checksum",
            "failed checksum expect",
        ],
    ),
    (
        "Timestamp",
        &[
            "access time",
            "modification time",
            "change time",
            "timestamp",
            "changed access time",
            "changed modification time",
            "changed change time",
            "changed timestamp",
        ],
    ),
    ("FileSize", &["size", "changed size"]),
    ("FileContent", &["content =", "content !="]),
    ("FilesystemMountFlags", &["changed fsflags"]),
    ("SpaceUsage", &["space", "space free"]),
    ("InodeUsage", &["inodes", "inodes free"]),
    ("DiskIO", &["read rate", "write rate", "service time"]),
    ("Permisssion", &["failed permission", "changed permission"]),
    ("UID", &["failed uid"]),
    ("GID", &["failed gid"]),
    ("PID", &["changed pid"]),
    ("PPID", &["changed ppid"]),
    ("Uptime", &["uptime"]),
    ("ProgramStatus", &["status", "changed status"]),
    (
        "NetworkInterface",
        &[
            "link down",
            "link up",
            "failed link",
            "changed link capacity",
            "saturation",
            "upload",
            "download",
        ],
    ),
    (
        "NetworkPing",
        &["failed ping", "failed ping4", "failed ping6"],
    ),
    (
        "Connection",
        &["failed host", "failed port", "failed unixsocket"],
    ),
    ("Custom", &[]),
];

static LINK_UP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:the )?link (?:(?:is|was) )?up(\b|$)").expect("a valid pattern")
});
static LINK_DOWN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:the )?link (?:(?:is|was) )?down|failed (?:the )?link)(\b|$)")
        .expect("a valid pattern")
});
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").expect("a valid pattern"));
static RUNS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s\s+").expect("a valid pattern"));
static PERCENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^.*\spercent|%\s*$").expect("a valid pattern"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    Up,
    Down,
}

/// `getLinkDirection()`: a link up or link down condition.
fn link_direction(condition: &str) -> Option<Link> {
    // PHP's trim(): spaces, tabs, line ends, NUL and vertical tab.
    let condition = SPACES.replace_all(
        condition.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b']),
        " ",
    );
    if LINK_UP.is_match(&condition) {
        Some(Link::Up)
    } else if LINK_DOWN.is_match(&condition) {
        Some(Link::Down)
    } else {
        None
    }
}

/// `getTestType()`: the type of the longest operand the condition starts with (the first
/// type listing it on a tie), `memory usage` told apart by a percent unit; Custom when none.
pub fn test_type(condition: &str) -> &'static str {
    if link_direction(condition).is_some() {
        return "NetworkInterface";
    }
    let condition = RUNS.replace_all(condition, " ");
    let mut longest = 0;
    let mut operand_found = "";
    let mut found = "Custom";
    for (kind, operands) in CONDITION_PATTERNS.iter().copied() {
        for operand in operands {
            if condition.as_bytes().starts_with(operand.as_bytes()) && operand.len() > longest {
                longest = operand.len();
                operand_found = operand;
                found = kind;
            }
        }
    }
    if operand_found == "memory usage" {
        found = if PERCENT.is_match(&condition) {
            "SystemResource"
        } else {
            "ProcessResource"
        };
    }
    found
}

fn text(item: &Field, tag: &str) -> String {
    item.child(tag)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

/// The tests a service lists (`explode(',', tests)`).
fn listed(service: &Field) -> Vec<String> {
    text(service, "tests")
        .split(',')
        .map(String::from)
        .collect()
}

/// `isTestServiceRelated()`: a service lists the test.
fn is_linked(root: &Field, uuid: &str) -> bool {
    root.child("service").is_some_and(|services| {
        services
            .items()
            .any(|(_, service)| listed(service).iter().any(|test| test == uuid))
    })
}

fn test<'a>(root: &'a Field, uuid: &str) -> Option<&'a Field> {
    root.child("test")?
        .items()
        .find(|(key, _)| *key == uuid)
        .map(|(_, test)| test)
}

/// `hasConflictingLinkTests()`: a network service listing both a link up and a link down
/// test.
fn conflicting_links(root: &Field, service: &Field) -> bool {
    if text(service, "type") != "network" {
        return false;
    }
    let directions: Vec<Option<Link>> = listed(service)
        .iter()
        .filter_map(|uuid| test(root, uuid))
        .map(|test| link_direction(&text(test, "condition")))
        .collect();
    directions.contains(&Some(Link::Up)) && directions.contains(&Some(Link::Down))
}

/// Whether a changed condition (or every one with `full`) stores its type: not for a
/// linked test whose type it would change to another than Custom.
fn derives_type(root: &Field, uuid: &str, item: &Field) -> Option<&'static str> {
    let kind = test_type(&text(item, "condition"));
    if kind != "Custom" && text(item, "type") != kind && is_linked(root, uuid) {
        None
    } else {
        Some(kind)
    }
}

pub fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    alert_messages(root, ctx, full, &mut messages);
    service_messages(root, ctx, full, &mut messages);
    test_messages(root, ctx, full, &mut messages);
    poll_time_messages(root, ctx, full, &mut messages);
    messages
}

/// 26.7.11: an inverted poll time needs a cron-style poll time (not empty, not `n cycles`),
/// checked after every other message, on `polltime`.
fn poll_time_messages(root: &Field, ctx: &Context, full: bool, messages: &mut Vec<Message>) {
    let Some(services) = root.child("service") else {
        return;
    };
    for (_, service) in services.items() {
        let (Some(polltime), Some(invert)) =
            (service.child("polltime"), service.child("invertpolltime"))
        else {
            continue;
        };
        if (full || polltime.is_changed() || invert.is_changed())
            && !php::empty(invert.value())
            && (php::empty(polltime.value()) || polltime.value().to_lowercase().contains("cycles"))
        {
            messages.push(message(
                polltime,
                ctx.catalog
                    .gettext("Invert Poll Time requires a cron-style Poll Time.")
                    .into(),
            ));
        }
    }
}

fn message(field: &Field, message: String) -> Message {
    Message {
        field: field.state.reference.clone(),
        message,
    }
}

/// An alert's inverted selection without events, on `noton` and on `events`.
fn alert_messages(root: &Field, ctx: &Context, full: bool, messages: &mut Vec<Message>) {
    let Some(alerts) = root.child("alert") else {
        return;
    };
    for (_, alert) in alerts.items() {
        for (tag, field) in &alert.children {
            if !matches!(tag.as_str(), "noton" | "events") || !(full || field.is_changed()) {
                continue;
            }
            if !php::empty(&text(alert, "noton")) && php::empty(&text(alert, "events")) {
                messages.push(message(
                    field,
                    ctx.catalog
                        .gettext("At least one event should be selected when using an inverted selection.")
                        .into(),
                ));
            }
        }
    }
}

fn service_messages(root: &Field, ctx: &Context, full: bool, messages: &mut Vec<Message>) {
    let Some(services) = root.child("service") else {
        return;
    };
    for (_, service) in services.items() {
        for (tag, field) in &service.children {
            if full || field.is_changed() {
                for text in service_field(root, ctx, service, tag, field) {
                    messages.push(message(field, text));
                }
            }
        }
    }
}

/// The tests a service lists: each one's type allowed for the service type, and not both
/// link up and link down.
fn service_tests(root: &Field, ctx: &Context, service: &Field) -> Vec<String> {
    let mut found = Vec::new();
    let kind = text(service, "type");
    let allowed = SERVICE_TESTS
        .iter()
        .find(|(service_type, _)| *service_type == kind)
        .map(|(_, allowed)| *allowed);
    for uuid in listed(service) {
        let (Some(test), Some(allowed)) = (test(root, &uuid), allowed) else {
            continue;
        };
        let test_kind = text(test, "type");
        if !allowed.contains(&test_kind.as_str()) {
            let label = test
                .child("type")
                .map(|field| field.node_data(ctx))
                .and_then(|data| {
                    data.get(&test_kind)
                        .and_then(|option| option.get("value"))
                        .map(php_string)
                })
                .unwrap_or_default();
            found.push(php::sprintf(
                ctx.catalog
                    .gettext("Test %s with type %s not allowed for this service type"),
                &[&text(test, "name"), &label],
            ));
        }
    }
    if conflicting_links(root, service) {
        found.push(
            ctx.catalog
                .gettext(
                    "Cannot combine 'link up' and 'link down' tests on the same network service.",
                )
                .into(),
        );
    }
    found
}

/// One changed field of a service: its own check, in PHP's switch.
fn service_field(
    root: &Field,
    ctx: &Context,
    service: &Field,
    tag: &str,
    field: &Field,
) -> Vec<String> {
    let kind = text(service, "type");
    let empty = php::empty(field.value());
    let say = |msgid: &str| vec![ctx.catalog.gettext(msgid).to_string()];
    match tag {
        "tests" => service_tests(root, ctx, service),
        "pidfile" | "match" => {
            let other = if tag == "pidfile" { "match" } else { "pidfile" };
            if empty && kind == "process" && php::empty(&text(service, other)) {
                say("Please set at least one of Pidfile or Match.")
            } else {
                Vec::new()
            }
        }
        "address" if empty && kind == "host" => {
            say("Address is mandatory for 'Remote Host' checks.")
        }
        "address" | "interface" => {
            let other = if tag == "address" {
                "interface"
            } else {
                "address"
            };
            if empty && kind == "network" && php::empty(&text(service, other)) {
                say("Please set at least one of Address or Interface.")
            } else {
                Vec::new()
            }
        }
        "path"
            if empty
                && matches!(
                    kind.as_str(),
                    "file" | "fifo" | "filesystem" | "directory" | "custom"
                ) =>
        {
            say("Path is mandatory.")
        }
        _ => Vec::new(),
    }
}

/// A linked test's type change and condition change, and a link condition that leaves a
/// network service with both link up and link down.
fn test_messages(root: &Field, ctx: &Context, full: bool, messages: &mut Vec<Message>) {
    let Some(tests) = root.child("test") else {
        return;
    };
    for (uuid, item) in tests.items() {
        for (tag, field) in &item.children {
            if !(full || field.is_changed()) {
                continue;
            }
            match tag.as_str() {
                "type" => {
                    if field.value() != "Custom" && field.is_changed() && is_linked(root, uuid) {
                        messages.push(message(
                            field,
                            php::sprintf(
                                ctx.catalog.gettext(
                                    "Cannot change the test type to '%s'. Test '%s' is linked to a service.",
                                ),
                                &[field.value(), &text(item, "name")],
                            ),
                        ));
                    }
                }
                "condition" => condition_messages(root, ctx, uuid, item, field, messages),
                _ => {}
            }
        }
    }
}

fn condition_messages(
    root: &Field,
    ctx: &Context,
    uuid: &str,
    item: &Field,
    field: &Field,
    messages: &mut Vec<Message>,
) {
    if derives_type(root, uuid, item).is_none() {
        messages.push(message(
            field,
            php::sprintf(
                ctx.catalog.gettext(
                    "Condition '%s' would change the type of the test '%s' but it is linked to a service.",
                ),
                &[field.value(), &text(item, "name")],
            ),
        ));
    }
    if link_direction(field.value()).is_none() {
        return;
    }
    let Some(services) = root.child("service") else {
        return;
    };
    for (_, service) in services.items() {
        if listed(service).iter().any(|test| test == uuid) && conflicting_links(root, service) {
            messages.push(message(
                field,
                php::sprintf(
                    ctx.catalog.gettext(
                        "Cannot combine 'link up' and 'link down' tests on network service '%s'.",
                    ),
                    &[&text(service, "name")],
                ),
            ));
        }
    }
}

/// `(string)` of a JSON value from `getNodeData()`.
fn php_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// What the same pass stores: each changed condition's (every one's with `full`) test type
/// in its test, unless it is refused above.
pub fn derive(root: &mut Field, full: bool) {
    let snapshot = root.clone();
    let Some(tests) = snapshot.child("test") else {
        return;
    };
    let mut stored: Vec<(String, &'static str)> = Vec::new();
    for (uuid, item) in tests.items() {
        let changed = item.child("condition").is_some_and(Field::is_changed);
        if !full && !changed {
            continue;
        }
        if let Some(kind) = derives_type(&snapshot, uuid, item) {
            stored.push((uuid.to_string(), kind));
        }
    }
    for (uuid, kind) in stored {
        if let Some(field) = root.find_mut(&format!("test.{uuid}.type")) {
            if field.value() != kind {
                field.set_value(kind);
            }
        }
    }
}
