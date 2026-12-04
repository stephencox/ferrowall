//! `www/services_opendns.php`: Services: OpenDNS. The GET is the page's `$pconfig` (the
//! saved password too, as the stock page writes it into its form); the POST is its
//! validation in the page's order, then either Test/Update, which sends the posted account
//! to OpenDNS through the port's helper (port/files/ferrowall-opendns.php, the password in
//! a 0600 input file, never a configd argument) and shows its answer lines, or the save:
//! the account, and the system's DNS servers as the page sets them (OpenDNS's own when
//! enabled, none when disabled, untouched when standalone), then `dns reload` and the DHCP
//! configuration.

use ferrowall_model::{Element, Error};
use serde_json::{json, Map, Value};

use super::legacy::{isset, section, set, set_list, unset, Page, Saved, Step, Visit, Write};
use super::legacy_util::{do_input_validation, empty, is_domain, text};
use super::system_advanced_admin::std_save_message;

pub const PAGE: Page = Page {
    name: "services_opendns.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// OpenDNS's resolvers, as the page lists them.
const V4: [&str; 2] = ["208.67.222.222", "208.67.220.220"];
const V6: [&str; 2] = ["2620:119:35::35", "2620:119:53::53"];

fn get(visit: &Visit) -> Result<Value, Error> {
    let opendns = visit.doc.root.child("opendns");
    let filled = |key: &str| {
        opendns
            .and_then(|section| section.child(key))
            .map(Element::text)
            .filter(|value| !crate::php::empty_text(value))
    };
    let isset_in = |key: &str| opendns.is_some_and(|section| isset(section, key));
    Ok(json!({
        "pconfig": {
            "enable": isset_in("enable"),
            "standalone": isset_in("standalone"),
            "username": filled("username"),
            "password": filled("password"),
            "host": filled("host"),
        }
    }))
}

fn validate(visit: &Visit, post: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    let required: &[(&str, &str)] = if empty(post.get("enable")) {
        &[]
    } else {
        &[
            ("host", "Network"),
            ("username", "Username"),
            ("password", "Password"),
        ]
    };
    do_input_validation(post, required, visit.catalog, &mut errors);
    let host = text(post, "host");
    if !empty(post.get("host")) && !is_domain(&host, false) {
        // The page's own messages here are not translated.
        errors.push("The host name contains invalid characters.".into());
    }
    if empty(post.get("username")) {
        errors.push("The username cannot be empty.".into());
    }
    errors
}

/// `explode("\r\n", opendns_register($pconfig))`, through the port's helper: its answer's
/// lines, none when it failed (curl's `false`, or the helper's own failure).
fn register(visit: &Visit, post: &Value) -> Vec<String> {
    let input = json!({
        "username": text(post, "username"),
        "password": text(post, "password"),
        "host": text(post, "host"),
    });
    let answer = ferrowall_model::trust::helper(
        &visit.state.configd,
        visit.state.system.trust_dir(),
        "opendns",
        "register",
        &input,
    );
    match answer {
        Ok(found) => match &found["result"] {
            Value::String(output) => output.split("\r\n").map(String::from).collect(),
            _ => vec![String::new()],
        },
        Err(_) => vec![String::new()],
    }
}

/// `$config[...][$key] = !empty($value)`: true writes 1, false leaves nothing.
fn flag(opendns: &mut Element, post: &Value, key: &str) -> bool {
    let on = !empty(post.get(key));
    if on {
        set(opendns, key, "1");
    } else {
        unset(opendns, key);
    }
    on
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let errors = validate(visit, post);
    if !empty(post.get("test")) {
        // Test/Update runs whatever the form held, errors or not, and saves nothing.
        let results = register(visit, post);
        return Saved::Page {
            answer: json!({"result": "tested", "input_errors": errors, "test_results": results}),
            write: None,
            steps: Vec::new(),
        };
    }
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let prefer_v4 = visit
        .doc
        .root
        .child("system")
        .is_some_and(|system| isset(system, "prefer_ipv4"));
    let ipv6_allowed = visit
        .doc
        .find("OPNsense/Interfaces/settings/disableipv6")
        .first()
        .is_none_or(|element| crate::php::empty_text(&element.text()));
    let opendns = section(visit.doc, "opendns");
    let enabled = flag(opendns, post, "enable");
    let standalone = flag(opendns, post, "standalone");
    for key in ["username", "password", "host"] {
        set(opendns, key, &text(post, key));
    }
    if !standalone {
        let system = section(visit.doc, "system");
        if enabled {
            let mut servers: Vec<String> = Vec::new();
            let v4 = V4.iter().map(|server| (*server).to_string());
            let v6 = V6.iter().map(|server| (*server).to_string());
            if prefer_v4 {
                servers.extend(v4);
                if ipv6_allowed {
                    servers.extend(v6);
                }
            } else {
                if ipv6_allowed {
                    servers.extend(v6);
                }
                servers.extend(v4);
            }
            set_list(system, "dnsserver", &servers);
            set(system, "dnsallowoverride", "0");
        } else {
            set_list(system, "dnsserver", &[String::new()]);
            set(system, "dnsallowoverride", "1");
        }
    }
    let (message, args) = std_save_message(visit.doc);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let savemsg = ferrowall_model::sprintf(visit.catalog.gettext(message), &args);
    Saved::Page {
        answer: Value::Object(Map::from_iter([
            ("result".to_string(), json!("saved")),
            ("savemsg".to_string(), json!(savemsg)),
        ])),
        write: Some(Write::Described(
            "OpenDNS filter configuration change".into(),
        )),
        steps: vec![
            Step::configd("dns reload", &[]),
            Step::configd("plugins configure dhcp", &[]),
        ],
    }
}
