//! `www/interfaces.php`: an assigned interface's own page ([LAN], [WAN], [OPTn]). The GET is
//! the page's `$pconfig` for `?if=`, the configuration types it offers, the gateways, the
//! device's media and whether it is a physical one, and whether an Apply is pending; an
//! interface that isn't assigned sends the browser to the assignments, as the page does.
//!
//! The POST is one of three, as the page has them: Apply ([`apply`]), the disable path (no
//! `enable`), or the save: the page's checks in its order, `$new_config` as it builds it,
//! `write_config()`, then the running config recorded in `/tmp/.interfaces.apply` (only for
//! an interface not already there, so Apply resets from what really runs) and the
//! interfaces marked dirty. The file is PHP's `serialize()`, read by the stock page and the
//! interfaces helper alike; ferrowall writes it 0600, as it holds the PPP list with its
//! passwords (26.7 leaves it 0644, upstream-php-bugs #11).

mod apply;

use ferrowall_model::interfaces_inc::{
    config_section, get_interface_list, get_real_interfaces, interface_parent_devices,
    interface_ppps_capable, is_ipaddr_configured, legacy_config_get_interfaces, set_config_section,
};
use ferrowall_model::{is_numeric, serialize, sprintf, unserialize, Error};
use serde_json::{json, Map, Value};

use super::interfaces_ppps::ppps;
use super::interfaces_wireless::field;
use super::interfaces_wireless_edit::radios;
use super::legacy::{Page, Saved, Step, Visit, Write};
use super::legacy_util::{
    do_input_validation, empty, gen_subnet, is_hostname, is_ipaddrv4, is_ipaddrv6,
    is_subsystem_dirty, subnet_family, text,
};

pub const PAGE: Page = Page {
    name: "interfaces.php",
    get,
    post,
    prefetch: &[IFCONFIG],
    reads: false,
};

const IFCONFIG: &str = "interface list ifconfig";
const ASSIGNMENTS: &str = "/ui/interfaces/assignment";
pub(super) const PENDING: &str = ".interfaces.apply";

/// The page's `$pconfig`: the interface's settings as the form shows them, or as posted.
pub type Form = Map<String, Value>;

/// The settings the GET copies as they are.
const COPY_FIELDS: &[&str] = &[
    "adv_dhcp6_authentication_statement_algorithm",
    "adv_dhcp6_authentication_statement_authname",
    "adv_dhcp6_authentication_statement_protocol",
    "adv_dhcp6_authentication_statement_rdm",
    "adv_dhcp6_config_advanced",
    "adv_dhcp6_config_file_override",
    "adv_dhcp6_config_file_override_path",
    "adv_dhcp6_id_assoc_statement_address",
    "adv_dhcp6_id_assoc_statement_address_enable",
    "adv_dhcp6_id_assoc_statement_address_id",
    "adv_dhcp6_id_assoc_statement_address_pltime",
    "adv_dhcp6_id_assoc_statement_address_vltime",
    "adv_dhcp6_id_assoc_statement_prefix",
    "adv_dhcp6_id_assoc_statement_prefix_enable",
    "adv_dhcp6_id_assoc_statement_prefix_id",
    "adv_dhcp6_id_assoc_statement_prefix_pltime",
    "adv_dhcp6_id_assoc_statement_prefix_vltime",
    "adv_dhcp6_interface_statement_information_only_enable",
    "adv_dhcp6_interface_statement_request_options",
    "adv_dhcp6_interface_statement_script",
    "adv_dhcp6_interface_statement_send_options",
    "adv_dhcp6_key_info_statement_expire",
    "adv_dhcp6_key_info_statement_keyid",
    "adv_dhcp6_key_info_statement_keyname",
    "adv_dhcp6_key_info_statement_realm",
    "adv_dhcp6_key_info_statement_secret",
    "adv_dhcp6_prefix_interface_statement_sla_len",
    "adv_dhcp_config_advanced",
    "adv_dhcp_config_file_override",
    "adv_dhcp_config_file_override_path",
    "adv_dhcp_option_modifiers",
    "adv_dhcp_pt_backoff_cutoff",
    "adv_dhcp_pt_initial_interval",
    "adv_dhcp_pt_reboot",
    "adv_dhcp_pt_retry",
    "adv_dhcp_pt_select_timeout",
    "adv_dhcp_pt_timeout",
    "adv_dhcp_pt_values",
    "adv_dhcp_request_options",
    "adv_dhcp_required_options",
    "adv_dhcp_send_options",
    "alias-address",
    "alias-subnet",
    "descr",
    "dhcp6-ia-pd-len",
    "dhcp6-prefix-id",
    "dhcp6_ifid",
    "dhcp6_norequest_dns",
    "dhcp6_rapid_commit",
    "dhcp6_assoc_pd",
    "dhcp6vlanprio",
    "dhcphostname",
    "dhcprejectfrom",
    "dhcpvlanprio",
    "disablechecksumoffloading",
    "disablelargereceiveoffloading",
    "disablesegmentationoffloading",
    "disablevlanhwfilter",
    "gateway",
    "gateway-6rd",
    "gatewayv6",
    "hw_settings_overwrite",
    "if",
    "ipaddr",
    "ipaddrv6",
    "media",
    "mediaopt",
    "mss",
    "mtu",
    "prefix-6rd",
    "prefix-6rd-v4addr",
    "prefix-6rd-v4plen",
    "spoofmac",
    "subnet",
    "subnetv6",
    "track6-interface",
    "track6-prefix-id",
    "track6_assoc_pd",
    "track6_ifid",
    "track6_prefix_range",
];

/// core's `*_devices()` (plugins_devices()): each device pattern, and whether an interface
/// on it may take an IP configuration (`configurable`). None sets `spoofmac` to false.
const DEVICES: &[(&str, bool)] = &[
    ("^bridge", true),
    ("^gif", false),
    ("^gre", false),
    ("^lagg", true),
    ("^cua|^l2tp|^ppp|^pptp", true),
    ("_vlan|^vlan|^qinq", true),
    ("_wlan", true),
    ("_stf|^tap|^tun|^ue", true),
    ("^ipsec", false),
    ("^enc", true),
    ("^lo", true),
    ("^ovpn", false),
    ("^vxlan", true),
    ("^wg", false),
];

pub(super) fn interfaces(visit: &Visit) -> Map<String, Value> {
    match config_section(visit.doc, "interfaces") {
        Value::Object(entries) => entries,
        _ => Map::new(),
    }
}

/// `!empty($a_interfaces[$if])`: the interface key, when it names an assigned interface.
fn assigned(visit: &Visit, name: &str) -> Option<String> {
    let all = interfaces(visit);
    all.get(name)
        .filter(|iface| !crate::php::empty(Some(iface)))
        .map(|_| name.to_string())
}

/// `get_real_interface($if, 'both')` as the page records it with a config.
fn devices(visit: &Visit, name: &str) -> Value {
    json!(get_real_interfaces(visit.doc, name))
}

/// `sprintf("%x", $value)`: an integer's hex.
fn hex(value: &Value) -> String {
    format!(
        "{:x}",
        crate::php::sanitized_int(&crate::php::string(value)).max(0)
    )
}

/// `isset($form[$key]) && $form[$key] != '' ? sprintf("%x", …) : ''`.
fn hex_or_empty(p: &Form, key: &str) -> Value {
    match p.get(key).filter(|value| !value.is_null()) {
        Some(value) if !crate::php::string(value).is_empty() => json!(hex(value)),
        _ => json!(""),
    }
}

/// The GET's `$pconfig` for an interface (lines 450-640 of the page).
fn pconfig(visit: &Visit, name: &str) -> Form {
    let iface = interfaces(visit).get(name).cloned().unwrap_or(Value::Null);
    let isset = |key: &str| iface.get(key).is_some_and(|value| !value.is_null());
    let mut p = Form::new();
    for key in COPY_FIELDS {
        let value = iface.get(*key).cloned().unwrap_or(Value::Null);
        p.insert((*key).into(), value);
    }
    p.insert("enable".into(), json!(isset("enable")));
    p.insert("lock".into(), json!(isset("lock")));
    p.insert("blockpriv".into(), json!(!empty(iface.get("blockpriv"))));
    p.insert(
        "blockbogons".into(),
        json!(!empty(iface.get("blockbogons"))),
    );
    p.insert(
        "gateway_interface".into(),
        json!(isset("gateway_interface")),
    );
    p.insert("promisc".into(), json!(isset("promisc")));
    let honour = empty(iface.get("dhcphonourmtu"));
    p.insert(
        "dhcpoverridemtu".into(),
        if honour { json!(true) } else { Value::Null },
    );
    p.insert(
        "dhcp6-ia-pd-send-hint".into(),
        json!(isset("dhcp6-ia-pd-send-hint")),
    );
    p.insert("dhcp6prefixonly".into(), json!(isset("dhcp6prefixonly")));
    let prefix = p.get("track6-prefix-id").cloned().unwrap_or(Value::Null);
    let prefix = if empty(Some(&prefix)) {
        json!(0)
    } else {
        prefix
    };
    p.insert("track6-prefix-id--hex".into(), json!(hex(&prefix)));
    for (key, hexed) in [
        ("track6_ifid", "track6_ifid--hex"),
        ("dhcp6-prefix-id", "dhcp6-prefix-id--hex"),
        ("dhcp6_ifid", "dhcp6_ifid--hex"),
    ] {
        let value = hex_or_empty(&p, key);
        p.insert(hexed.into(), value);
    }
    p.insert(
        "dhcpd6track6allowoverride".into(),
        json!(isset("dhcpd6track6allowoverride")),
    );
    p.insert(
        "dhcp6_request_dns".into(),
        json!(empty(p.get("dhcp6_norequest_dns"))),
    );
    for suffix in [
        "-interface",
        "-prefix-id",
        "-prefix-id--hex",
        "_assoc_pd",
        "_ifid",
        "_ifid--hex",
        "_prefix_range",
    ] {
        // "only for form consistency"
        let value = p
            .get(&format!("track6{suffix}"))
            .cloned()
            .unwrap_or(Value::Null);
        p.insert(format!("idassoc6{suffix}"), value);
    }
    let links = ppps(visit.doc);
    let device = text(&iface, "if");
    let ports = links
        .iter()
        .find(|ppp| field(ppp, "if") == device)
        .and_then(|ppp| ppp.get("ports").cloned())
        .unwrap_or(Value::Null);
    p.insert("ports".into(), ports);
    let ipaddr = text(&Value::Object(p.clone()), "ipaddr");
    if is_ipaddrv4(&ipaddr) {
        p.insert("type".into(), json!("staticv4"));
    } else {
        let kind = if empty(p.get("ipaddr")) {
            json!("none")
        } else {
            json!(ipaddr)
        };
        p.insert("type".into(), kind);
        p.insert("ipaddr".into(), Value::Null);
    }
    let ipaddrv6 = text(&Value::Object(p.clone()), "ipaddrv6");
    if is_ipaddrv6(&ipaddrv6) {
        p.insert("type6".into(), json!("staticv6"));
    } else {
        let kind = if empty(p.get("ipaddrv6")) {
            json!("none")
        } else {
            json!(ipaddrv6)
        };
        p.insert("type6".into(), kind);
        p.insert("ipaddrv6".into(), Value::Null);
    }
    p
}

/// A select's options: each value and its caption.
type Choices = Vec<(String, String)>;

/// `$types4` and `$types6`, by whether a PPP link uses the interface's device.
fn types(visit: &Visit, name: &str) -> (Choices, Choices) {
    let t = |text: &str| visit.catalog.gettext(text).to_string();
    let iface = interfaces(visit).get(name).cloned().unwrap_or(Value::Null);
    let links = ppps(visit.doc);
    let mut types4 = vec![("none".to_string(), t("None"))];
    let mut types6 = vec![
        ("none".to_string(), t("None")),
        ("staticv6".to_string(), t("Static IPv6")),
        ("dhcp6".to_string(), t("DHCPv6")),
        ("linklocal".to_string(), t("Link-local")),
        ("slaac".to_string(), t("SLAAC")),
    ];
    if interface_ppps_capable(&iface, &Value::Array(links.clone())) {
        let device = text(&iface, "if");
        let kind = links
            .iter()
            .find(|ppp| field(ppp, "if") == device)
            .map(|ppp| field(ppp, "type"))
            .unwrap_or_default();
        match kind.as_str() {
            "ppp" => types4.push(("ppp".into(), t("PPP"))),
            "pppoe" => {
                types4.push(("pppoe".into(), t("PPPoE")));
                types6.push(("pppoev6".into(), t("PPPoEv6")));
            }
            "pptp" => types4.push(("pptp".into(), t("PPTP"))),
            "l2tp" => types4.push(("l2tp".into(), t("L2TP"))),
            _ => {}
        }
    } else {
        // "do not offer these raw types as a transition back from PPP"
        types4.push(("staticv4".into(), t("Static IPv4")));
        types4.push(("dhcp".into(), t("DHCP")));
    }
    types6.push(("6rd".into(), t("6rd Tunnel")));
    types6.push(("6to4".into(), t("6to4 Tunnel")));
    types6.push(("idassoc6".into(), t("Identity association")));
    types6.push(("track6".into(), t("Track Interface (legacy)")));
    (types4, types6)
}

/// `(new Gateways())->gatewayIterator()`.
fn gateways(visit: &Visit) -> Vec<Map<String, Value>> {
    crate::base::api_mutable_model_controller_base::with_context(
        visit.state,
        visit.doc,
        visit.catalog,
        ferrowall_model::routing::gateway_iterator,
    )
}

fn details(visit: &Visit) -> Value {
    serde_json::from_str(&visit.configd(IFCONFIG)).unwrap_or(Value::Null)
}

/// "Insert my currently connected MAC address": the client's ARP entry. The page greps
/// `arp -an` for the address, which also matches a longer one (upstream-php-bugs #17);
/// ferrowall takes only the entry of that address.
fn client_mac(visit: &Visit) -> Option<String> {
    let remote = visit.remote?.to_string();
    let table: Value = serde_json::from_str(&visit.configd("interface list arp json")).ok()?;
    table
        .as_array()?
        .iter()
        .find(|entry| text(entry, "ip") == remote)
        .map(|entry| text(entry, "mac"))
        .filter(|mac| !mac.is_empty())
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let asked = text(&visit.query, "if");
    let Some(name) = assigned(visit, &asked).filter(|_| !asked.is_empty()) else {
        return Ok(json!({ "redirect": ASSIGNMENTS }));
    };
    let p = pconfig(visit, &name);
    let device = text(&Value::Object(p.clone()), "if");
    let details = details(visit);
    let media = details
        .get(&device)
        .and_then(|info| info.get("supported_media"))
        .cloned()
        .unwrap_or_else(|| json!([]));
    let hardware = get_interface_list(&details, &radios(visit)).contains_key(&device);
    let (types4, types6) = types(visit, &name);
    let pairs = |list: Choices| -> Vec<Value> {
        list.into_iter()
            .map(|(key, label)| json!([key, label]))
            .collect()
    };
    let choices = |v6: bool| -> Vec<Value> {
        gateways(visit)
            .iter()
            .filter(|gateway| text(&Value::Object((*gateway).clone()), "interface") == name)
            .filter(|gateway| {
                let address = crate::php::string(&gateway["gateway"]);
                if v6 {
                    is_ipaddrv6(&address)
                } else {
                    is_ipaddrv4(&address)
                }
            })
            .map(|gateway| {
                let gateway_name = crate::php::string(&gateway["name"]);
                let address = crate::php::string(&gateway["gateway"]);
                json!([gateway_name, format!("{gateway_name} - {address}")])
            })
            .collect()
    };
    let links = ppps(visit.doc);
    let pppid = links
        .iter()
        .position(|ppp| field(ppp, "if") == device)
        .unwrap_or(links.len());
    Ok(json!({
        "if": name,
        "pconfig": p,
        "types4": pairs(types4),
        "types6": pairs(types6),
        "gateways4": choices(false),
        "gateways6": choices(true),
        "media": media,
        "hardware": hardware,
        "mymac": client_mac(visit),
        "pppid": pppid,
        "dirty": is_subsystem_dirty(visit.state.system.tmp_dir(), "interfaces"),
    }))
}

/// `header(url_safe('Location: /interfaces.php?if=%s[&group=%s]', …))`.
pub(super) fn location(visit: &Visit, name: &str) -> String {
    let group = text(&visit.query, "group");
    let mut url = format!("/interfaces.php?if={}", crate::php::urlencode(name));
    if !group.is_empty() {
        url.push_str(&format!("&group={}", crate::php::urlencode(&group)));
    }
    url
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let asked = text(post, "if");
    // 26.7 goes on with `$if` unset and records a pending Apply for an interface named ""
    // (upstream-php-bugs #19); ferrowall sends the browser to the assignments, as its GET.
    let Some(name) = assigned(visit, &asked).filter(|_| !asked.is_empty()) else {
        return Saved::Page {
            answer: json!({ "redirect": ASSIGNMENTS }),
            write: None,
            steps: Vec::new(),
        };
    };
    let mut form = match post {
        Value::Object(fields) => fields.clone(),
        _ => Form::new(),
    };
    // "read physical interface name from config.xml"
    let device = interfaces(visit)[name.as_str()]
        .get("if")
        .cloned()
        .unwrap_or(Value::Null);
    form.insert("if".into(), device);
    if !empty(form.get("apply")) {
        return apply::apply(visit, &name);
    }
    if empty(form.get("enable")) {
        return disable(visit, &name, &form);
    }
    let errors = validate(visit, &name, &form);
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    save(visit, &name, &form)
}

/// The disable path: `enable` and (unless posted) `lock` removed, the description cleaned,
/// saved, and the interface as it now is recorded for Apply.
fn disable(visit: &mut Visit, name: &str, form: &Form) -> Saved {
    let mut all = interfaces(visit);
    let mut iface = match all.get(name) {
        Some(Value::Object(entries)) => entries.clone(),
        _ => Map::new(),
    };
    iface.shift_remove("enable");
    if empty(form.get("lock")) {
        iface.shift_remove("lock");
    } else {
        iface.insert("lock".into(), json!(true));
    }
    iface.insert("descr".into(), json!(clean_descr(form)));
    all.insert(name.into(), Value::Object(iface.clone()));
    set_config_section(visit.doc, "interfaces", &Value::Object(all));
    let mut running = iface;
    running.insert("devices".into(), devices(visit, name));
    let posted = text(&Value::Object(form.clone()), "descr");
    Saved::Page {
        answer: json!({ "result": "saved", "location": location(visit, name) }),
        write: Some(Write::Described(format!(
            "Interface {posted}({name}) is now disabled."
        ))),
        steps: pending_steps(visit, name, Value::Object(running)),
    }
}

/// `preg_replace('/[^a-z_0-9]/i', '', $pconfig['descr'])`.
fn clean_descr(form: &Form) -> String {
    text(&Value::Object(form.clone()), "descr")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}

/// The pending Apply after a save: the interface's running config recorded unless it
/// already is (`empty($toapplylist[$if])`), with the PPP links, then the dirty marker.
fn pending_steps(visit: &Visit, name: &str, running: Value) -> Vec<Step> {
    let tmp = visit.state.system.tmp_dir();
    let path = tmp.join(PENDING);
    let mut list = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| unserialize(&text))
        .and_then(|value| match value {
            Value::Object(entries) => Some(entries),
            Value::Array(items) => Some(
                items
                    .into_iter()
                    .enumerate()
                    .map(|(at, item)| (at.to_string(), item))
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    let mut steps = Vec::new();
    if empty(list.get(name)) {
        list.insert(
            name.into(),
            json!({ "ifcfg": running, "ppps": Value::Array(ppps(visit.doc)) }),
        );
        steps.push(Step::file(path, serialize(&Value::Object(list)), 0o600));
    }
    steps.push(Step::file(
        tmp.join("interfaces.dirty"),
        String::new(),
        0o644,
    ));
    steps
}

/// PHP 8's `$text < $number`: as numbers when the string is numeric, else as strings.
fn below(text: &str, number: i64) -> bool {
    if is_numeric(text) {
        text.trim()
            .parse::<f64>()
            .is_ok_and(|value| value < number as f64)
    } else {
        text < number.to_string().as_str()
    }
}

fn above(text: &str, number: i64) -> bool {
    if is_numeric(text) {
        text.trim()
            .parse::<f64>()
            .is_ok_and(|value| value > number as f64)
    } else {
        text > number.to_string().as_str()
    }
}

/// PHP 8's `$a < $b` of two strings: as numbers when both are numeric, else byte by byte.
fn less_than(a: &str, b: &str) -> bool {
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(left), Ok(right)) if is_numeric(a) && is_numeric(b) => left < right,
        _ => a < b,
    }
}

/// `get_staticroutes(true)`: the networks of the static routes.
fn static_routes(visit: &Visit) -> Vec<String> {
    let routes = config_section(visit.doc, "staticroutes");
    let list = match routes.get("route") {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Object(entries)) => entries.values().cloned().collect(),
        _ => Vec::new(),
    };
    list.iter()
        .map(|route| text(route, "network"))
        .filter(|network| subnet_family(network).is_some())
        .collect()
}

/// PHP's `==` of a posted value and one of a gateway's settings.
fn loose_eq(posted: Option<&Value>, setting: &Value) -> bool {
    match (posted.filter(|value| !value.is_null()), setting) {
        (None, other) => {
            crate::php::empty(Some(other)) && !matches!(other, Value::String(text) if text == "0")
        }
        (Some(value), Value::Bool(flag)) => !crate::php::empty(Some(value)) == *flag,
        (Some(value), other) => {
            crate::php::loose_eq(&crate::php::string(value), &crate::php::string(other))
        }
    }
}

/// `validate_type4`: the checks of the IPv4 configuration type.
pub fn validate_type4(visit: &Visit, _name: &str, form: &Form, errors: &mut Vec<String>) {
    let posted = Value::Object(form.clone());
    if text(&posted, "type") == "staticv4" {
        do_input_validation(
            &posted,
            &[
                ("ipaddr", "IPv4 address"),
                ("subnet", "Subnet bit count"),
                ("gateway", "Gateway"),
            ],
            visit.catalog,
            errors,
        );
    }
}

/// `validate_type6`: the checks of the IPv6 configuration type.
pub fn validate_type6(visit: &Visit, _name: &str, form: &Form, errors: &mut Vec<String>) {
    let posted = Value::Object(form.clone());
    if text(&posted, "type6") == "staticv6" {
        do_input_validation(
            &posted,
            &[
                ("ipaddrv6", "IPv6 address"),
                ("subnetv6", "Subnet bit count"),
                ("gatewayv6", "Gateway"),
            ],
            visit.catalog,
            errors,
        );
    }
}

/// The page's checks, in its order (lines 722-1055).
fn validate(visit: &Visit, name: &str, form: &Form) -> Vec<String> {
    let t = |text: &str| visit.catalog.gettext(text).to_string();
    let posted = Value::Object(form.clone());
    let get = |key: &str| text(&posted, key);
    let mut errors = Vec::new();
    for (other, ifcfg) in legacy_config_get_interfaces(visit.doc, Some(false)) {
        if other != name && field(&ifcfg, "descr") == get("descr") {
            errors.push(t(
                "An interface with the specified description already exists.",
            ));
            break;
        }
    }
    let dhcpd = config_section(visit.doc, "dhcpd");
    let served = dhcpd.get(name).and_then(|server| server.get("enable"));
    if served.is_some_and(|enable| !enable.is_null()) && !get("type").starts_with("staticv4") {
        errors.push(t("The DHCP Server is active on this interface and it can be used only with a static IP configuration. Please disable the DHCP Server service on this interface first, then change the interface configuration."));
    }
    let dhcpdv6 = config_section(visit.doc, "dhcpdv6");
    let served6 = dhcpdv6.get(name).and_then(|server| server.get("enable"));
    if served6.is_some_and(|enable| !enable.is_null() && crate::php::string(enable) != "-1")
        && !get("type6").starts_with("staticv6")
        && form
            .get("dhcpd6track6allowoverride")
            .is_none_or(Value::is_null)
    {
        errors.push(t("The DHCPv6 Server is active on this interface and it can be used only with a static IPv6 configuration. Please disable the DHCPv6 Server service on this interface first, then change the interface configuration."));
    }
    let device = get("if");
    for (pattern, configurable) in DEVICES {
        let matched = regex::Regex::new(pattern).is_ok_and(|found| found.is_match(&device));
        if matched && !configurable && (get("type") != "none" || get("type6") != "none") {
            errors.push(t(
                "Cannot assign an IP configuration type to a tunnel interface.",
            ));
        }
    }
    validate_type4(visit, name, form, &mut errors);
    validate_type6(visit, name, form, &mut errors);
    validate_addresses(visit, name, form, &mut errors);
    validate_generic(visit, name, form, &mut errors);
    errors
}

/// The addresses' checks: valid, not another interface's, not the network or broadcast,
/// not a static route's.
fn validate_addresses(visit: &Visit, name: &str, form: &Form, errors: &mut Vec<String>) {
    let t = |text: &str| visit.catalog.gettext(text).to_string();
    let posted = Value::Object(form.clone());
    let get = |key: &str| text(&posted, key);
    let routes = static_routes(visit);
    let details = details(visit);
    let conflicts = |address: &str, bits: &str| {
        routes.iter().any(|route| {
            let (network, subnet) = route.split_once('/').unwrap_or((route, ""));
            let bits_number = bits.trim().parse::<u32>();
            crate::php::loose_eq(bits, subnet)
                && bits_number.is_ok_and(|bits| network == gen_subnet(address, bits))
        })
    };
    if !empty(form.get("ipaddr")) {
        let address = get("ipaddr");
        if !is_ipaddrv4(&address) {
            errors.push(t("A valid IPv4 address must be specified."));
        } else {
            if is_ipaddr_configured(visit.doc, &details, &address, name) {
                errors.push(t(
                    "This IPv4 address is being used by another interface or VIP.",
                ));
            }
            // "Do not accept network or broadcast address, except if subnet is 31 or 32"
            let subnet = get("subnet");
            if below(&subnet, 31) {
                if let Ok(bits) = subnet.trim().parse::<u32>().map(|bits| bits.min(32)) {
                    let mask = u32::MAX.checked_shl(32 - bits).unwrap_or(0);
                    let ip = address
                        .parse::<std::net::Ipv4Addr>()
                        .map(u32::from)
                        .unwrap_or(0);
                    let broadcast = std::net::Ipv4Addr::from(ip | !mask).to_string();
                    if address == gen_subnet(&address, bits) {
                        errors.push(t(
                            "This IPv4 address is the network address and cannot be used",
                        ));
                    } else if address == broadcast {
                        errors.push(t(
                            "This IPv4 address is the broadcast address and cannot be used",
                        ));
                    }
                }
            }
            if conflicts(&address, &subnet) {
                errors.push(t("This IPv4 address conflicts with a Static Route."));
            }
        }
    }
    if !empty(form.get("ipaddrv6")) {
        let address = get("ipaddrv6");
        if !is_ipaddrv6(&address) {
            errors.push(t("A valid IPv6 address must be specified."));
        } else {
            if is_ipaddr_configured(visit.doc, &details, &address, name) {
                errors.push(t(
                    "This IPv6 address is being used by another interface or VIP.",
                ));
            }
            if conflicts(&address, &get("subnetv6")) {
                errors.push(t("This IPv6 address conflicts with a Static Route."));
            }
        }
    }
    for key in ["subnet", "subnetv6"] {
        if !empty(form.get(key)) && !is_numeric(&get(key)) {
            errors.push(t("A valid subnet bit count must be specified."));
        }
    }
    if !empty(form.get("alias-address")) && !is_ipaddrv4(&get("alias-address")) {
        errors.push(t("A valid alias IP address must be specified."));
    }
    if !empty(form.get("alias-subnet")) && !is_numeric(&get("alias-subnet")) {
        errors.push(t("A valid alias subnet bit count must be specified."));
    }
    if !empty(form.get("dhcphostname")) && !is_hostname(&get("dhcphostname")) {
        errors.push(t(
            "The DHCP hostname may only contain the characters a-z, 0-9 and '-'.",
        ));
    }
    if !empty(form.get("dhcprejectfrom"))
        && get("dhcprejectfrom")
            .split(',')
            .any(|address| !is_ipaddrv4(address))
    {
        errors.push(t(
            "A valid IP address list must be specified to reject DHCP leases from.",
        ));
    }
}

/// The gateway, MAC, MTU and MSS checks.
fn validate_generic(visit: &Visit, name: &str, form: &Form, errors: &mut Vec<String>) {
    let t = |text: &str| visit.catalog.gettext(text).to_string();
    let posted = Value::Object(form.clone());
    let get = |key: &str| text(&posted, key);
    let none = |key: &str| {
        form.get(key)
            .is_some_and(|value| crate::php::string(value) == "none")
    };
    if !none("gateway") || !none("gatewayv6") {
        // `in_array()` over every setting of each gateway, not just its name
        // (upstream-php-bugs #18).
        let matched = gateways(visit).iter().any(|gateway| {
            gateway.values().any(|setting| {
                loose_eq(form.get("gateway"), setting) || loose_eq(form.get("gatewayv6"), setting)
            })
        });
        if !matched {
            errors.push(t("A valid gateway must be specified."));
        }
    }
    let mac = get("spoofmac");
    let is_mac = mac.len() == 17
        && mac.split(':').count() == 6
        && mac
            .split(':')
            .all(|part| part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_hexdigit()));
    if !empty(form.get("spoofmac")) && !is_mac {
        errors.push(t("A valid MAC address must be specified."));
    }
    if !empty(form.get("mtu")) {
        let mtu = get("mtu");
        if below(&mtu, 576) || above(&mtu, 65535) {
            errors.push(sprintf(
                visit
                    .catalog
                    .gettext("The MTU must be greater than %s bytes and less than %s."),
                &["576", "65535"],
            ));
        }
        let all = interfaces(visit);
        let device = text(&all[name], "if");
        if device.contains("vlan") || device.contains("qinq") {
            let parent = interface_parent_devices(visit.doc, &device)
                .into_iter()
                .next();
            let parent_mtu = parent
                .and_then(|parent| {
                    details(visit)
                        .get(&parent)
                        .and_then(|info| info.get("mtu"))
                        .cloned()
                })
                .map(|value| crate::php::string(&value))
                .unwrap_or_default();
            // `$intf_details['mtu'] < $pconfig['mtu']`: a parent ifconfig doesn't know reads
            // as null, which is "", less than any MTU.
            if less_than(&parent_mtu, &mtu) {
                errors.push(t(
                    "MTU of a VLAN should not be bigger than parent interface.",
                ));
            }
        }
        // The page's check of the VLANs on this device never runs: it skips any device
        // lacking "vlan" or lacking "qinq", which is every one (upstream-php-bugs #16).
    }
    if !empty(form.get("mss")) && below(&get("mss"), 576) {
        errors.push(t("The MSS must be greater than 576 bytes."));
    }
}

/// `store_type4`: the IPv4 configuration type's settings in `$new_config`.
pub fn store_type4(form: &Form, new_config: &mut Map<String, Value>) {
    let posted = Value::Object(form.clone());
    if text(&posted, "type") == "staticv4" {
        new_config.insert("ipaddr".into(), posted["ipaddr"].clone());
        new_config.insert("subnet".into(), posted["subnet"].clone());
        if text(&posted, "gateway") != "none" {
            new_config.insert("gateway".into(), posted["gateway"].clone());
        }
    }
}

/// `store_type6`: the IPv6 configuration type's settings in `$new_config`.
pub fn store_type6(form: &Form, new_config: &mut Map<String, Value>) {
    let posted = Value::Object(form.clone());
    if text(&posted, "type6") == "staticv6" {
        new_config.insert("ipaddrv6".into(), posted["ipaddrv6"].clone());
        new_config.insert("subnetv6".into(), posted["subnetv6"].clone());
        if text(&posted, "gatewayv6") != "none" {
            new_config.insert("gatewayv6".into(), posted["gatewayv6"].clone());
        }
    }
}

/// `$new_config` as the page builds it (lines 1058-1350), saved, and Apply's record.
fn save(visit: &mut Visit, name: &str, form: &Form) -> Saved {
    let all = interfaces(visit);
    let old = match all.get(name) {
        Some(Value::Object(entries)) => entries.clone(),
        _ => Map::new(),
    };
    let flag = |key: &str| json!(!empty(form.get(key)));
    let posted = Value::Object(form.clone());
    let mut new_config = Map::new();
    new_config.insert("if".into(), old.get("if").cloned().unwrap_or(Value::Null));
    if let Some(wireless) = old.get("wireless") {
        new_config.insert("wireless".into(), wireless.clone());
    }
    new_config.insert("descr".into(), json!(clean_descr(form)));
    new_config.insert("enable".into(), flag("enable"));
    new_config.insert("lock".into(), flag("lock"));
    new_config.insert(
        "spoofmac".into(),
        form.get("spoofmac").cloned().unwrap_or(Value::Null),
    );
    for key in ["blockpriv", "blockbogons", "gateway_interface", "promisc"] {
        new_config.insert(key.into(), flag(key));
    }
    for key in ["mtu", "mss"] {
        if !empty(form.get(key)) {
            new_config.insert(key.into(), posted[key].clone());
        }
    }
    if !empty(form.get("mediaopt")) {
        let options = text(&posted, "mediaopt");
        let mut parts = options.split(' ');
        if let Some(media) = parts.next() {
            new_config.insert("media".into(), json!(media));
        }
        if let Some(option) = parts.next() {
            new_config.insert("mediaopt".into(), json!(option));
        }
    }
    store_type4(form, &mut new_config);
    store_type6(form, &mut new_config);
    if !empty(form.get("hw_settings_overwrite")) {
        new_config.insert("hw_settings_overwrite".into(), json!(true));
        for key in [
            "disablechecksumoffloading",
            "disablesegmentationoffloading",
            "disablelargereceiveoffloading",
        ] {
            if !empty(form.get(key)) {
                new_config.insert(key.into(), json!(true));
            }
        }
        if !empty(form.get("disablevlanhwfilter")) {
            new_config.insert(
                "disablevlanhwfilter".into(),
                posted["disablevlanhwfilter"].clone(),
            );
        }
    }
    let mut running = old;
    running.insert("devices".into(), devices(visit, name));
    let mut all = all;
    all.insert(name.into(), Value::Object(new_config));
    set_config_section(visit.doc, "interfaces", &Value::Object(all));
    Saved::Page {
        answer: json!({ "result": "saved", "location": location(visit, name) }),
        write: Some(Write::Default),
        steps: pending_steps(visit, name, Value::Object(running)),
    }
}
