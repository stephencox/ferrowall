//! `www/firewall_scrub_edit.php`: a Normalization rule. The GET is the rule (`?id=`), a copy
//! of one placed after it (`?dup=`) or a new one, with the page's choices: the enabled
//! interfaces, the protocols, the network and port aliases, the well-known ports and the ToS
//! values. The POST is the page's checks, in its order, then the rule written (a new one after
//! `after` when that is a rule, else at the end), stamped `updated` (and `created` when new),
//! and the filter marked dirty.

use ferrowall_model::filter_inc::{
    is_ipaddrv4, is_ipaddrv6, is_portoralias, is_portrange, list_aliases, protocols, tos_values,
    wkports,
};
use ferrowall_model::interfaces_inc::legacy_config_get_enabled_interfaces;
use ferrowall_model::{sprintf, Error};
use serde_json::{json, Map, Value};

use super::firewall_scrub::{field, list_key, put_scrub_rules, saved_dirty, scrub_rules};
use super::legacy::{Page, Saved, Visit};
use super::legacy_util::{
    above, below, empty, make_config_revision_entry, sanitized_differs, text,
};

pub const PAGE: Page = Page {
    name: "firewall_scrub_edit.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `$config_fields`: what the form edits, in the page's order.
const FIELDS: [&str; 19] = [
    "interface",
    "proto",
    "srcnot",
    "src",
    "srcmask",
    "dstnot",
    "dst",
    "dstmask",
    "dstport",
    "no-df",
    "random-id",
    "max-mss",
    "min-ttl",
    "set-tos",
    "descr",
    "disabled",
    "direction",
    "srcport",
    "noscrub",
];

/// The page's choices, as its selects list them.
pub(super) fn choices(visit: &Visit) -> Value {
    let doc = &*visit.doc;
    let catalog = visit.catalog;
    crate::base::api_mutable_model_controller_base::with_fresh_context(
        visit.state,
        doc,
        catalog,
        |ctx| {
            let names = |kind: &str| -> Vec<String> {
                list_aliases(ctx, kind)
                    .into_iter()
                    .map(|(name, _)| name)
                    .collect()
            };
            let interfaces: Vec<Value> = legacy_config_get_enabled_interfaces(doc)
                .iter()
                .map(|(name, iface)| json!([name, field(iface, "descr")]))
                .collect();
            let pairs = |list: Vec<(String, String)>| -> Vec<Value> {
                list.into_iter()
                    .map(|(key, label)| json!([key, label]))
                    .collect()
            };
            json!({
                "interfaces": interfaces,
                "protocols": protocols(ctx.system),
                "network_aliases": names("network"),
                "port_aliases": names("port"),
                "networks": [["any", catalog.gettext("any")]],
                "wkports": pairs(wkports()),
                "tos": pairs(tos_values(catalog, catalog.gettext("Do not change"))),
            })
        },
    )
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let rules = scrub_rules(visit.doc);
    let query = |key: &str| list_key(&text(&visit.query, key), rules.len());
    let (id, after, from) = match (query("dup"), query("id")) {
        (Some(dup), _) => (None, Some(dup), Some(dup)),
        (None, Some(id)) => (Some(id), None, Some(id)),
        (None, None) => (None, None, None),
    };
    let mut pconfig = Map::new();
    match from {
        Some(at) => {
            for name in FIELDS {
                if let Some(value) = rules[at].get(name).filter(|value| !value.is_null()) {
                    pconfig.insert(name.into(), value.clone());
                }
            }
        }
        None => {
            pconfig.insert("src".into(), json!("any"));
            pconfig.insert("dst".into(), json!("any"));
            pconfig.insert("direction".into(), json!("in"));
        }
    }
    for name in FIELDS {
        pconfig.entry(name).or_insert(Value::Null);
    }
    // The edited rule's revision stamps, as the page's Rule Information shows them.
    let zone = crate::php::config_timezone(visit.doc);
    let stamp = |key: &str| -> Value {
        match id
            .and_then(|id| rules[id].get(key))
            .filter(|stamp| stamp.is_object())
        {
            Some(found) => json!({
                "time": crate::php::date_format(
                    visit.catalog.gettext("n/j/y H:i:s"),
                    crate::php::number(found.get("time")) as i64,
                    &zone,
                ),
                "username": field(found, "username"),
            }),
            None => Value::Null,
        }
    };
    Ok(json!({
        "id": id,
        "after": after,
        "pconfig": pconfig,
        "created": stamp("created"),
        "updated": stamp("updated"),
        "choices": choices(visit),
    }))
}

/// The page's checks, in its order.
fn validate(visit: &Visit, post: &Value) -> Vec<String> {
    let gettext = |msgid| visit.catalog.gettext(msgid).to_string();
    let mut errors = Vec::new();
    crate::base::api_mutable_model_controller_base::with_fresh_context(
        visit.state,
        visit.doc,
        visit.catalog,
        |ctx| {
            for name in ["dstport", "srcport"] {
                let port = text(post, name);
                if !empty(post.get(name))
                    && port != "any"
                    && !is_portoralias(ctx, &port)
                    && !is_portrange(ctx.system, &port)
                {
                    errors.push(sprintf(
                        &gettext("%s doesn't appear to be a valid port number, alias or range"),
                        &[&port],
                    ));
                }
            }
        },
    );
    let (src, dst) = (text(post, "src"), text(post, "dst"));
    if is_ipaddrv4(&src) && is_ipaddrv6(&dst) {
        errors.push(gettext("You can not use IPv6 addresses in IPv4 rules."));
    }
    if is_ipaddrv6(&src) && is_ipaddrv4(&dst) {
        errors.push(gettext("You can not use IPv4 addresses in IPv6 rules."));
    }
    if is_ipaddrv4(&src) && above(&text(post, "srcmask"), 32) {
        errors.push(gettext("Invalid subnet mask on IPv4 source"));
    }
    if is_ipaddrv4(&dst) && above(&text(post, "dstmask"), 32) {
        errors.push(gettext("Invalid subnet mask on IPv4 destination"));
    }
    if empty(post.get("interface")) {
        errors.push(gettext("No interface(s) selected."));
    }
    let mss = text(post, "max-mss");
    if !empty(post.get("max-mss")) && sanitized_differs(&mss) {
        errors.push(gettext("Please specify a valid number for max mss."));
    }
    let ttl = text(post, "min-ttl");
    if !empty(post.get("min-ttl"))
        && (sanitized_differs(&ttl) || below(&ttl, 0) || above(&ttl, 255))
    {
        errors.push(gettext(
            "Please specify a valid number for min ttl (0-255).",
        ));
    }
    errors
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let errors = validate(visit, post);
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let mut rules = scrub_rules(visit.doc);
    let id = list_key(&text(post, "id"), rules.len());
    let after = list_key(&text(post, "after"), rules.len());
    let mut rule = Map::new();
    for name in FIELDS {
        match post.get(name) {
            Some(Value::Array(items)) if !items.is_empty() => {
                let joined: Vec<String> = items.iter().map(crate::php::string).collect();
                rule.insert(name.into(), json!(joined.join(",")));
            }
            value if !empty(value) => {
                rule.insert(name.into(), json!(crate::php::trim(&text(post, name))));
            }
            _ => {}
        }
    }
    rule.insert("noscrub".into(), json!(!empty(post.get("noscrub"))));
    rule.insert("updated".into(), make_config_revision_entry(visit));
    match id {
        Some(id) => {
            if let Some(created) = rules[id]
                .get("created")
                .filter(|created| created.is_object())
            {
                rule.insert("created".into(), created.clone());
            }
            rules[id] = Value::Object(rule);
        }
        None => {
            rule.insert("created".into(), make_config_revision_entry(visit));
            let at = after.map_or(rules.len(), |after| after + 1);
            rules.insert(at, Value::Object(rule));
        }
    }
    put_scrub_rules(visit.doc, rules);
    saved_dirty(visit, "/firewall_scrub.php", "filter")
}
