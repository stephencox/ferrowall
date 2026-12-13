//! `www/system_general.php`: System: Settings: General. The GET is the page's `$pconfig` and
//! the lists it draws; the POST is its validation, in its order and with its messages, then
//! its writes to `$config`, then its backend steps: stale DNS host routes removed, the time
//! zone and host name applied, the resolver, DNS and DHCP reloaded, and the filter.

use ferrowall_model::gettext::Catalog;
use ferrowall_model::{sprintf, Element, Error};
use serde_json::{json, Map, Value};

use super::legacy::{isset, section, set, set_list, unset, values, Page, Saved, Step, Visit};
use super::legacy_util::{
    do_input_validation, empty, gen_subnet, ip_in_subnet, is_domain, is_hostname, is_ipaddr,
    is_ipaddrv4, is_ipaddrv6, list, subnet_family, text,
};

pub const PAGE: Page = Page {
    name: "system_general.php",
    get,
    post,
    prefetch: &["system list timezones", "interface list ifconfig"],
    reads: false,
};

/// The page's `?getpic=…` (any non-empty value): `system/picture` strictly decoded and sent
/// inline under `picture_filename`, with `image_type_to_mime_type()`'s type, when
/// `getimagesizefromstring()` reads it as a GIF, JPEG or PNG; otherwise the script's bare
/// `exit` (200, empty).
pub fn picture(
    doc: &ferrowall_model::Document,
) -> hyper::Response<http_body_util::Full<bytes::Bytes>> {
    use crate::mvc::response::{response, HTML};
    let empty = || response(hyper::StatusCode::OK, HTML, "");
    let Some(system) = doc.root.child("system") else {
        return empty();
    };
    let field = |name: &str| system.child(name).map(Element::text).unwrap_or_default();
    let picture = field("picture");
    if crate::php::empty_text(&picture) {
        return empty();
    }
    let Some(data) = ferrowall_model::base64_decode_strict(&picture) else {
        return empty();
    };
    let Some(kind) = crate::php::image_type(&data) else {
        return empty();
    };
    let mut answer = response(hyper::StatusCode::OK, kind.mime(), data);
    let disposition = format!("inline; filename=\"{}\"", field("picture_filename"));
    if let Ok(value) = hyper::header::HeaderValue::from_str(&disposition) {
        answer
            .headers_mut()
            .insert(hyper::header::CONTENT_DISPOSITION, value);
    }
    answer
}

/// A gateway as the page lists it (`gatewaysIndexedByName()`): its family and address.
struct Gateway {
    name: String,
    ipprotocol: String,
    gateway: String,
    interface: String,
}

/// `(new Gateways())->gatewaysIndexedByName()`: the enabled, active gateways, read from the
/// config as it now is (configd's gateway list is cached for 20 seconds).
fn gateways(visit: &Visit) -> Vec<Gateway> {
    crate::base::api_mutable_model_controller_base::with_fresh_context(
        visit.state,
        visit.doc,
        visit.catalog,
        |ctx| {
            ferrowall_model::routing::gateways_indexed_by_name(
                ctx,
                ferrowall_model::routing::Included::default(),
            )
        },
    )
    .into_iter()
    .map(|(name, gateway)| {
        let field = |key: &str| gateway.get(key).map(crate::php::string).unwrap_or_default();
        Gateway {
            ipprotocol: field("ipprotocol"),
            gateway: field("gateway"),
            interface: field("interface"),
            name,
        }
    })
    .collect()
}

fn system<'a>(visit: &'a Visit) -> Option<&'a Element> {
    visit.doc.root.child("system")
}

fn system_text(visit: &Visit, key: &str) -> Option<String> {
    system(visit)
        .and_then(|system| system.child(key))
        .map(Element::text)
}

/// A comma-separated setting as a list, empty when unset.
fn split(value: Option<String>) -> Vec<String> {
    value
        .filter(|value| !value.is_empty())
        .map(|value| value.split(',').map(String::from).collect())
        .unwrap_or_default()
}

/// The configured interfaces that are enabled and not virtual
/// (`legacy_config_get_interfaces(['virtual' => false, 'enable' => true])`).
fn interfaces(visit: &Visit) -> Vec<Value> {
    let Some(interfaces) = visit.doc.root.child("interfaces") else {
        return Vec::new();
    };
    interfaces
        .elements()
        .filter(|node| {
            !empty(node.child("enable").map(|e| json!(e.text())).as_ref())
                && empty(node.child("virtual").map(|e| json!(e.text())).as_ref())
        })
        .map(|node| {
            let descr = node.child("descr").map(Element::text).unwrap_or_default();
            let descr = if descr.is_empty() {
                node.name.to_uppercase()
            } else {
                descr
            };
            json!({"name": node.name, "descr": descr})
        })
        .collect()
}

fn configd_map(visit: &Visit, action: &str) -> Map<String, Value> {
    match serde_json::from_str(&visit.configd(action)) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// The time zones the page offers and accepts (`get_zoneinfo()`).
fn zones(visit: &Visit) -> Vec<String> {
    configd_map(visit, "system list timezones")
        .keys()
        .cloned()
        .collect()
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let present = |key: &str| system(visit).is_some_and(|system| isset(system, key));
    let filled =
        |key: &str| system_text(visit, key).filter(|value| !value.is_empty() && value != "0");
    let mut pconfig = Map::new();
    pconfig.insert(
        "dnsallowoverride".into(),
        json!(filled("dnsallowoverride").is_some()),
    );
    pconfig.insert(
        "dnsallowoverride_exclude".into(),
        json!(split(system_text(visit, "dnsallowoverride_exclude"))),
    );
    pconfig.insert("dnslocalhost".into(), json!(present("dnslocalhost")));
    pconfig.insert(
        "dnssearchdomain".into(),
        json!(split(system_text(visit, "dnssearchdomain"))),
    );
    pconfig.insert("domain".into(), json!(system_text(visit, "domain")));
    pconfig.insert("hostname".into(), json!(system_text(visit, "hostname")));
    pconfig.insert("language".into(), json!(system_text(visit, "language")));
    pconfig.insert("prefer_ipv4".into(), json!(present("prefer_ipv4")));
    pconfig.insert(
        "theme".into(),
        json!(visit
            .doc
            .root
            .child("theme")
            .map(Element::text)
            .unwrap_or_default()),
    );
    pconfig.insert(
        "timezone".into(),
        json!(filled("timezone").unwrap_or_else(|| "Etc/UTC".into())),
    );
    pconfig.insert("picture".into(), json!(filled("picture")));
    pconfig.insert(
        "gw_switch_default".into(),
        json!(present("gw_switch_default")),
    );
    let servers = system(visit)
        .map(|system| values(system, "dnsserver"))
        .unwrap_or_default();
    for at in 1..9 {
        let server = servers
            .get(at - 1)
            .filter(|server| !server.is_empty() && *server != "0");
        pconfig.insert(format!("dns{at}"), json!(server));
        pconfig.insert(
            format!("dns{at}gw"),
            json!(filled(&format!("dns{at}gw")).unwrap_or_else(|| "none".into())),
        );
    }
    let mut themes: Vec<String> = std::fs::read_dir(&visit.state.themes_dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    themes.sort();
    let gateways: Vec<Value> = gateways(visit)
        .into_iter()
        .map(|gateway| {
            json!({
                "name": gateway.name,
                "label": format!("{} - {} - {}", gateway.name, gateway.interface, gateway.gateway),
            })
        })
        .collect();
    Ok(json!({
        "pconfig": pconfig,
        "timezones": zones(visit),
        "languages": configd_map(visit, "system list locales"),
        "themes": themes,
        "gateways": gateways,
        "interfaces": interfaces(visit),
    }))
}

/// The networks the firewall is on: its interfaces' (`interface list ifconfig`) and the
/// static routes'.
fn direct_networks(visit: &Visit) -> Vec<String> {
    let mut networks = Vec::new();
    let details = configd_map(visit, "interface list ifconfig");
    for interface in details.values() {
        for family in ["ipv4", "ipv6"] {
            for address in interface
                .get(family)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let ip = address
                    .get("ipaddr")
                    .map(crate::php::string)
                    .unwrap_or_default();
                let bits = address
                    .get("subnetbits")
                    .map(crate::php::string)
                    .unwrap_or_default();
                let bits: u32 = bits.parse().unwrap_or(0);
                networks.push(format!("{}/{bits}", gen_subnet(&ip, bits)));
            }
        }
    }
    if let Some(routes) = visit.doc.root.child("staticroutes") {
        for route in routes.children_named("route") {
            let network = route
                .child("network")
                .map(Element::text)
                .unwrap_or_default();
            if subnet_family(&network).is_some() {
                networks.push(network);
            }
        }
    }
    networks
}

/// The page's checks, in its order, with its messages.
/// What the save runs (26.7.10): each stale host route removed by its family, then
/// configd's actions.
fn apply_steps(stale: Vec<String>) -> Vec<Step> {
    let mut steps = Vec::new();
    for host in stale {
        let family = if ferrowall_model::filter_inc::is_ipaddrv4(&host) {
            "ipv4"
        } else {
            "ipv6"
        };
        steps.push(Step::configd("interface route del", &[family, &host]));
    }
    for action in [
        "service restart timezone",
        "service restart hostname",
        "dns reload",
        "plugins configure dns",
        "plugins configure dhcp",
        "filter reload",
    ] {
        steps.push(Step::configd(action, &[]));
    }
    steps
}

/// The posted picture's checks (26.7.10): under 10 MB, and a GIF, JPEG or PNG.
fn picture_errors(catalog: &Catalog, post: &Value) -> Option<String> {
    if empty(post.get("picture")) {
        return None;
    }
    let data = crate::php::base64_decode(&text(post, "picture")).unwrap_or_default();
    if data.len() > 10 * 1024 * 1024 {
        return Some(
            catalog
                .gettext("The image file is too large. Please upload something smaller than 10MB.")
                .into(),
        );
    }
    crate::php::image_type(&data).is_none().then(|| {
        catalog
            .gettext("Only GIF, JPEG, and PNG images are supported.")
            .into()
    })
}

fn validate(visit: &Visit, post: &Value, gateways: &[Gateway]) -> Vec<String> {
    let catalog = visit.catalog;
    let mut errors = Vec::new();
    errors.extend(picture_errors(catalog, post));
    do_input_validation(
        post,
        &[("hostname", "Hostname"), ("domain", "Domain")],
        catalog,
        &mut errors,
    );
    let hostname = text(post, "hostname");
    if !hostname.is_empty() && hostname != "0" && !is_hostname(&hostname) {
        errors.push(
            catalog
                .gettext("The hostname may only contain the characters a-z, 0-9 and '-'.")
                .into(),
        );
    }
    let domain = text(post, "domain");
    if !domain.is_empty() && domain != "0" && !is_domain(&domain, false) {
        errors.push(
            catalog
                .gettext("The domain may only contain the characters a-z, 0-9, '-' and '.'.")
                .into(),
        );
    }
    for search in list(post, "dnssearchdomain") {
        if !is_domain(&search, true) {
            errors.push(
                catalog
                    .gettext(
                        "A search domain may only contain the characters a-z, 0-9, '-' and '.'.",
                    )
                    .into(),
            );
        }
    }
    if !zones(visit).contains(&text(post, "timezone")) {
        errors.push(catalog.gettext("The selected time zone is invalid.").into());
    }
    let networks = direct_networks(visit);
    for at in 1..9 {
        let server = text(post, &format!("dns{at}"));
        let gateway = text(post, &format!("dns{at}gw"));
        let no_address = sprintf(
            catalog.gettext("A valid IP address must be specified for DNS server \"%s\"."),
            &[&at.to_string()],
        );
        if !empty(post.get(format!("dns{at}").as_str())) && !is_ipaddr(&server) {
            errors.push(no_address);
            continue;
        }
        if gateway.is_empty() || gateway == "0" || gateway == "none" {
            continue;
        }
        if !is_ipaddr(&server) {
            errors.push(no_address);
            continue;
        }
        let family = gateways
            .iter()
            .find(|found| found.name == gateway)
            .map_or("", |found| found.ipprotocol.as_str());
        // Interpolated before gettext(), so never translated.
        if is_ipaddrv4(&server) && family != "inet" {
            errors.push(format!(
                "You can not specify IPv6 gateway '{gateway}' for IPv4 DNS server '{server}'"
            ));
            continue;
        }
        if is_ipaddrv6(&server) && family != "inet6" {
            errors.push(format!(
                "You can not specify IPv4 gateway '{gateway}' for IPv6 DNS server '{server}'"
            ));
            continue;
        }
        let want = if is_ipaddrv6(&server) { 6 } else { 4 };
        for network in &networks {
            if subnet_family(network) != Some(want) {
                continue;
            }
            if ip_in_subnet(&server, network) {
                errors.push(sprintf(
                    catalog.gettext(
                        "You can not assign a gateway to DNS server \"%s\" which is on a directly connected network.",
                    ),
                    &[&server],
                ));
                break;
            }
        }
    }
    errors
}

/// `!empty($pconfig[$name])` and `set` it to true ("1"), or unset it.
fn flag(system: &mut Element, post: &Value, name: &str) {
    if empty(post.get(name)) {
        unset(system, name);
    } else {
        set(system, name, "1");
    }
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let gateways = gateways(visit);
    let errors = validate(visit, post, &gateways);
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    {
        let system = section(visit.doc, "system");
        // The picture comes posted as base64 with its file name, or is dropped.
        if !empty(post.get("picture")) && !empty(post.get("picture_filename")) {
            set(system, "picture", &text(post, "picture"));
            set(system, "picture_filename", &text(post, "picture_filename"));
        } else if text(post, "del_picture") == "true" {
            unset(system, "picture");
            unset(system, "picture_filename");
        }
    }
    let mut steps = Vec::new();
    {
        let system = section(visit.doc, "system");
        set(system, "domain", &text(post, "domain"));
        set(system, "hostname", &text(post, "hostname"));
        set(system, "language", &text(post, "language"));
        set(system, "timezone", &text(post, "timezone"));
    }
    set(&mut visit.doc.root, "theme", &text(post, "theme"));
    let system = section(visit.doc, "system");
    flag(system, post, "prefer_ipv4");
    set(
        system,
        "dnsallowoverride",
        if empty(post.get("dnsallowoverride")) {
            "0"
        } else {
            "1"
        },
    );
    set(
        system,
        "dnsallowoverride_exclude",
        &list(post, "dnsallowoverride_exclude").join(","),
    );
    // 26.7.10: any value set (`!empty()`), no longer "yes" only.
    if !empty(post.get("dnslocalhost")) {
        set(system, "dnslocalhost", "1");
    } else {
        unset(system, "dnslocalhost");
    }
    let search = list(post, "dnssearchdomain");
    if search.is_empty() {
        unset(system, "dnssearchdomain");
    } else {
        set(system, "dnssearchdomain", &search.join(","));
    }
    flag(system, post, "gw_switch_default");
    let old_servers = values(system, "dnsserver");
    // `$config['system']['dnsserver'] = []` comes before the gateways are set.
    set_list(system, "dnsserver", &[]);
    let mut servers = Vec::new();
    let mut written = 0;
    let mut stale = Vec::new();
    for at in 1..9 {
        let name = format!("dns{at}gw");
        let old_gateway = system
            .child(&name)
            .map(Element::text)
            .filter(|value| !value.is_empty() && value != "0")
            .unwrap_or_else(|| "none".into());
        let this_gateway = text(post, &name);
        let server = text(post, &format!("dns{at}"));
        if !empty(post.get(format!("dns{at}").as_str())) {
            servers.push(server.clone());
        }
        set(system, &name, "none");
        if !empty(post.get(name.as_str())) {
            written += 1;
            set(system, &format!("dns{written}gw"), &this_gateway);
        }
        let old_server = old_servers.get(at - 1).cloned().unwrap_or_default();
        if old_gateway != "none" && (old_gateway != this_gateway || old_server != server) {
            stale.push(old_server);
        }
    }
    set_list(system, "dnsserver", &servers);
    steps.extend(apply_steps(stale));
    Saved::Done {
        message: "The changes have been applied successfully.",
        args: Vec::new(),
        steps,
        extra: Map::new(),
    }
}

#[cfg(test)]
mod picture_tests {
    use crate::php::image_type;

    fn is_gif_jpeg_or_png(data: &[u8]) -> bool {
        image_type(data).is_some()
    }

    /// A JPEG reads by its start-of-frame segment, after any others; one without is no image.
    #[test]
    fn a_jpeg_needs_its_frame_header() {
        let mut jfif = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10];
        jfif.extend_from_slice(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
        let mut framed = jfif.clone();
        framed.extend_from_slice(&[0xff, 0xc0, 0x00, 0x11, 0x08, 0x00, 0x01, 0x00, 0x01, 0x03]);
        assert!(is_gif_jpeg_or_png(&framed));
        let mut ended = jfif;
        ended.extend_from_slice(&[0xff, 0xd9]);
        assert!(!is_gif_jpeg_or_png(&ended));
        assert!(!is_gif_jpeg_or_png(&[0xff, 0xd8, 0x00]));
        // php_handle_gif() reads five bytes after the version: eleven in all.
        assert!(is_gif_jpeg_or_png(b"GIF87a\x01\0\x01\0\0"));
        assert!(!is_gif_jpeg_or_png(b"GIF87a\x01\0\x01\0"));
    }
}
