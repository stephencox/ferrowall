//! `www/system_advanced_firewall.php`: Firewall: Settings: Advanced. The GET is the page's
//! `$pconfig` (each setting as the page reads it, the logging ones from `<syslog>`), the
//! default state table and table entry sizes from the system's memory
//! (`filter_default_state_size()`, `filter_default_table_entries()`: `hw.physmem`), and the
//! interface the anti-lockout help names. The POST is the page's checks in its order, its
//! writes, then its steps: `system_cron_configure()` (configd's `cron restart`),
//! `system_sysctl_configure()` (the `sysctl` service's restart) and `filter_configure()`.
//! A syncookies or debug value the page doesn't know is a fatal error in PHP before anything
//! is saved (upstream-php-bugs.md #52); ferrowall answers its own error and saves nothing.

use ferrowall_model::{Element, Error};
use serde_json::{json, Map, Value};

use super::legacy::{isset, section, set, unset, Page, Saved, Step, Visit};
use super::legacy_util::{empty, text};
use super::system_advanced_admin::std_save_message;

pub const PAGE: Page = Page {
    name: "system_advanced_firewall.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

fn child_text(element: Option<&Element>, name: &str) -> Option<String> {
    element
        .and_then(|element| element.child(name))
        .map(Element::text)
}

/// `hw.physmem` in MiB, as `(int)(get_single_sysctl('hw.physmem') / 1048576)`.
fn physmem_mib(visit: &Visit) -> i64 {
    let answer: Value =
        serde_json::from_str(&visit.configd("system sysctl values hw.physmem")).unwrap_or_default();
    let bytes = answer["hw.physmem"]
        .as_str()
        .and_then(|text| text.trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    (bytes / 1_048_576.0) as i64
}

/// The page's `$pconfig`, each setting as the page reads it.
fn pconfig(doc: &ferrowall_model::Document) -> Map<String, Value> {
    let system = doc.root.child("system");
    let syslog = doc.root.child("syslog");
    let has = |name: &str| system.is_some_and(|system| isset(system, name));
    let filled = |name: &str| child_text(system, name).filter(|text| !crate::php::empty_text(text));
    let given = |name: &str| child_text(system, name).map_or(Value::Null, Value::String);
    let logged =
        |name: &str| child_text(syslog, name).is_none_or(|text| crate::php::empty_text(&text));
    let mut pconfig = Map::new();
    pconfig.insert(
        "disablefilter".into(),
        json!(filled("disablefilter").is_some()),
    );
    pconfig.insert(
        "optimization".into(),
        json!(child_text(system, "optimization").unwrap_or_else(|| "normal".into())),
    );
    pconfig.insert("state-policy".into(), json!(has("state-policy")));
    for name in [
        "maximumstates",
        "maximumfrags",
        "adaptivestart",
        "adaptiveend",
        "aliasesresolveinterval",
    ] {
        pconfig.insert(name.into(), given(name));
    }
    let webgui = system.and_then(|system| system.child("webgui"));
    pconfig.insert(
        "noantilockout".into(),
        json!(webgui.is_some_and(|webgui| isset(webgui, "noantilockout"))),
    );
    pconfig.insert(
        "checkaliasesurlcert".into(),
        json!(has("checkaliasesurlcert")),
    );
    pconfig.insert(
        "maximumtableentries".into(),
        json!(filled("maximumtableentries")),
    );
    pconfig.insert("disablereplyto".into(), json!(has("disablereplyto")));
    let bogons = child_text(system.and_then(|system| system.child("bogons")), "interval")
        .filter(|text| !crate::php::empty_text(text));
    pconfig.insert("bogonsinterval".into(), json!(bogons));
    for name in [
        "schedule_states",
        "skip_rules_gw_down",
        "lb_use_sticky",
        "pf_share_forward",
        "pf_disable_force_gw",
    ] {
        pconfig.insert(name.into(), json!(has(name)));
    }
    pconfig.insert("srctrack".into(), json!(filled("srctrack")));
    pconfig.insert(
        "natreflection".into(),
        json!(filled("disablenatreflection").is_none()),
    );
    pconfig.insert(
        "enablebinatreflection".into(),
        json!(filled("enablebinatreflection").is_some()),
    );
    pconfig.insert(
        "enablenatreflectionhelper".into(),
        given("enablenatreflectionhelper"),
    );
    let filter = doc.root.child("filter");
    pconfig.insert(
        "bypassstaticroutes".into(),
        json!(filter.is_some_and(|filter| isset(filter, "bypassstaticroutes"))),
    );
    for name in ["syncookies", "syncookies_adaptstart", "syncookies_adaptend"] {
        pconfig.insert(name.into(), given(name));
    }
    pconfig.insert(
        "keepcounters".into(),
        json!(filled("keepcounters").is_some()),
    );
    pconfig.insert(
        "pfdebug".into(),
        json!(filled("pfdebug").unwrap_or_else(|| "urgent".into())),
    );
    for name in [
        "no_ipv6_rfc4890_req",
        "no_port0_block",
        "no_sshlockout",
        "no_virusprot",
    ] {
        pconfig.insert(name.into(), json!(has(name)));
    }
    pconfig.insert("logdefaultblock".into(), json!(logged("nologdefaultblock")));
    pconfig.insert("logdefaultpass".into(), json!(logged("nologdefaultpass")));
    pconfig.insert("logoutboundnat".into(), json!(!logged("logoutboundnat")));
    pconfig.insert("logbogons".into(), json!(logged("nologbogons")));
    pconfig.insert("logprivatenets".into(), json!(logged("nologprivatenets")));
    pconfig
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let doc = &*visit.doc;
    let pconfig = pconfig(doc);
    let mib = physmem_mib(visit);
    // The anti-lockout help names WAN on a box with only a WAN.
    let interfaces = doc.root.child("interfaces");
    let only_wan = interfaces.is_some_and(|interfaces| interfaces.elements().count() == 1)
        && child_text(
            interfaces.and_then(|interfaces| interfaces.child("wan")),
            "if",
        )
        .is_some_and(|device| !crate::php::empty_text(&device));
    Ok(json!({
        "pconfig": pconfig,
        "default_state_size": mib * 100,
        "default_table_entries": (mib * 1500).clamp(1_000_000, 10_000_000),
        "lockout_interface": visit.catalog.gettext(if only_wan { "WAN" } else { "LAN" }),
    }))
}

/// `is_numericint()` of a posted text.
fn numericint(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// PHP 8's `$a < $b` of two strings: as numbers when both are numeric, else byte by byte.
fn less_than(a: &str, b: &str) -> bool {
    let number = |text: &str| {
        ferrowall_model::is_numeric(text)
            .then(|| text.trim().parse::<f64>().ok())
            .flatten()
    };
    match (number(a), number(b)) {
        (Some(a), Some(b)) => a < b,
        _ => a < b,
    }
}

/// The page's checks, in its order; `None` for the values PHP dies on.
fn validate(visit: &Visit, post: &Value) -> Option<Vec<String>> {
    let gettext = |msgid| visit.catalog.gettext(msgid).to_string();
    let given = |name: &str| !empty(post.get(name));
    let value = |name: &str| text(post, name);
    let mut errors = Vec::new();
    if given("adaptivestart") != given("adaptiveend") {
        errors.push(gettext(
            "The Firewall Adaptive values must be set together.",
        ));
    }
    for (name, message) in [
        (
            "adaptivestart",
            "The Firewall Adaptive Start value must be an integer.",
        ),
        (
            "adaptiveend",
            "The Firewall Adaptive End value must be an integer.",
        ),
        (
            "maximumstates",
            "The Firewall Maximum States value must be an integer.",
        ),
        (
            "maximumfrags",
            "The Firewall Maximum Frags value must be an integer.",
        ),
        (
            "aliasesresolveinterval",
            "The Aliases Hostname Resolve Interval value must be an integer.",
        ),
        (
            "maximumtableentries",
            "The Firewall Maximum Table Entries value must be an integer.",
        ),
    ] {
        if given(name) && !numericint(&value(name)) {
            errors.push(gettext(message));
        }
    }
    if given("syncookies") {
        let kind = value("syncookies");
        if !["always", "adaptive"].contains(&kind.as_str()) {
            return None;
        }
        if kind == "adaptive" && (!given("syncookies_adaptstart") || !given("syncookies_adaptend"))
        {
            errors.push(gettext("Syncookie Adaptive values must be set together."));
        }
        if given("syncookies_adaptstart") && !numericint(&value("syncookies_adaptstart")) {
            errors.push(gettext(
                "Syncookie Adaptive Start value must be an integer.",
            ));
        }
        if given("syncookies_adaptend") && !numericint(&value("syncookies_adaptend")) {
            errors.push(gettext("Syncookie Adaptive End value must be an integer."));
        }
        if given("syncookies_adaptend")
            && given("syncookies_adaptstart")
            && less_than(
                &value("syncookies_adaptstart"),
                &value("syncookies_adaptend"),
            )
        {
            errors.push(gettext(
                "Syncookie Adaptive Start must be a higher value than End.",
            ));
        }
    }
    if given("pfdebug") && !["none", "urgent", "misc", "loud"].contains(&value("pfdebug").as_str())
    {
        return None;
    }
    Some(errors)
}

/// `if (!empty($pconfig[$name])) $config[...][$key] = $value; elseif (isset(...)) unset(...)`.
fn flag(element: &mut Element, post: &Value, name: &str, key: &str, value: Option<&str>) {
    if empty(post.get(name)) {
        unset(element, key);
    } else {
        let posted = text(post, name);
        set(element, key, value.unwrap_or(&posted));
    }
}

/// `$config[...][$key] = $value` of a PHP boolean: true as `1`, false not written.
fn boolean(element: &mut Element, key: &str, on: bool) {
    if on {
        set(element, key, "1");
    } else {
        unset(element, key);
    }
}

fn write(visit: &mut Visit, post: &Value) {
    let system = section(visit.doc, "system");
    for name in ["pf_share_forward", "pf_disable_force_gw", "lb_use_sticky"] {
        flag(system, post, name, name, Some("1"));
    }
    if !empty(post.get("noantilockout")) && system.child("webgui").is_none() {
        system.append_element("webgui");
    }
    if let Some(webgui) = system.child_mut("webgui") {
        flag(webgui, post, "noantilockout", "noantilockout", Some("1"));
    }
    for name in [
        "no_ipv6_rfc4890_req",
        "no_port0_block",
        "no_sshlockout",
        "no_virusprot",
    ] {
        flag(system, post, name, name, Some("1"));
    }
    flag(system, post, "srctrack", "srctrack", None);
    flag(
        system,
        post,
        "disablefilter",
        "disablefilter",
        Some("enabled"),
    );
    flag(system, post, "adaptiveend", "adaptiveend", None);
    flag(system, post, "adaptivestart", "adaptivestart", None);
    flag(
        system,
        post,
        "checkaliasesurlcert",
        "checkaliasesurlcert",
        Some("1"),
    );
    // The page shows reflection on; it stores it off.
    if empty(post.get("natreflection")) {
        set(system, "disablenatreflection", "yes");
    } else {
        unset(system, "disablenatreflection");
    }
    flag(
        system,
        post,
        "enablebinatreflection",
        "enablebinatreflection",
        Some("yes"),
    );
    flag(system, post, "disablereplyto", "disablereplyto", None);
    flag(
        system,
        post,
        "enablenatreflectionhelper",
        "enablenatreflectionhelper",
        Some("yes"),
    );
    if !empty(post.get("state-policy")) {
        set(system, "state-policy", "1");
    } else if system
        .child("state-policy")
        .is_some_and(|node| !crate::php::empty_text(&node.text()))
    {
        unset(system, "state-policy");
    }
    write_rest(visit, post);
}

/// The page's writes from the optimization on: the sizes, the bogons interval, schedules
/// and gateways, syncookies, counters and debug, static routes, then the logging settings.
fn write_rest(visit: &mut Visit, post: &Value) {
    let value = |name: &str| text(post, name);
    let system = section(visit.doc, "system");
    for name in [
        "optimization",
        "maximumstates",
        "maximumfrags",
        "aliasesresolveinterval",
        "maximumtableentries",
    ] {
        set(system, name, &value(name));
    }
    let interval = system
        .child("bogons")
        .and_then(|bogons| bogons.child("interval"))
        .map(Element::text);
    if !crate::php::loose_eq(&value("bogonsinterval"), &interval.unwrap_or_default()) {
        if system.child("bogons").is_none() {
            system.append_element("bogons");
        }
        if let Some(bogons) = system.child_mut("bogons") {
            set(bogons, "interval", &value("bogonsinterval"));
        }
    }
    for name in ["schedule_states", "skip_rules_gw_down"] {
        flag(system, post, name, name, Some("1"));
    }
    if empty(post.get("syncookies")) {
        for name in ["syncookies", "syncookies_adaptstart", "syncookies_adaptend"] {
            unset(system, name);
        }
    } else {
        for name in ["syncookies", "syncookies_adaptstart", "syncookies_adaptend"] {
            set(system, name, &value(name));
        }
    }
    boolean(system, "keepcounters", !empty(post.get("keepcounters")));
    set(
        system,
        "pfdebug",
        &if empty(post.get("pfdebug")) {
            String::new()
        } else {
            value("pfdebug")
        },
    );
    let filter = section(visit.doc, "filter");
    flag(
        filter,
        post,
        "bypassstaticroutes",
        "bypassstaticroutes",
        None,
    );
    let syslog = section(visit.doc, "syslog");
    boolean(
        syslog,
        "nologdefaultblock",
        empty(post.get("logdefaultblock")),
    );
    boolean(
        syslog,
        "nologdefaultpass",
        empty(post.get("logdefaultpass")),
    );
    boolean(syslog, "nologbogons", empty(post.get("logbogons")));
    boolean(
        syslog,
        "nologprivatenets",
        empty(post.get("logprivatenets")),
    );
    boolean(syslog, "logoutboundnat", !empty(post.get("logoutboundnat")));
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let Some(errors) = validate(visit, post) else {
        return Saved::Custom(Box::new(|_, _, _| {
            Err(Error::Model(
                "system_advanced_firewall.php: an unknown syncookies or debug value (PHP's fatal ArgumentCountError)".into(),
            ))
        }));
    };
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    write(visit, post);
    let (message, args) = std_save_message(visit.doc);
    Saved::Done {
        message,
        args,
        steps: vec![
            Step::configd("cron restart", &[]),
            Step::configd("service restart", &["sysctl"]),
            Step::configd("filter reload", &[]),
        ],
        extra: Map::new(),
    }
}
