//! `OPNsense\Core\ACL` and the request plumbing around it: page privileges
//! from every module's `ACL/ACL.xml`, `isPageAccessible()` for each API
//! request (GET and POST alike), `hasPrivilege()` for `user-config-readonly`,
//! and PHP's router treatment of empty path segments.

use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use axum::extract::Request;
use axum::http::Uri;
use opn_model::{Document, Element};

/// The request URI as the client sent it (`$_SERVER['REQUEST_URI']`), before
/// [`normalize_api_path`] rewrote it. ACL patterns match against this.
#[derive(Clone, Debug)]
pub(crate) struct RawUri(pub String);

/// `Router::parsePath`: PHP drops empty path elements, so `/api/a/b/c/` and
/// `/api/a//b/c` route like `/api/a/b/c`. Other paths are left alone.
pub(crate) async fn normalize_api_path(mut request: Request) -> Request {
    let raw = request.uri().path_and_query().map(|value| value.as_str().to_string()).unwrap_or_else(|| request.uri().path().to_string());
    request.extensions_mut().insert(RawUri(raw));
    let path = request.uri().path();
    if let Some(rest) = path.strip_prefix("/api/") {
        let clean = format!("/api/{}", rest.split('/').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("/"));
        if clean != path {
            let rebuilt = match request.uri().query() {
                Some(query) => format!("{clean}?{query}"),
                None => clean,
            };
            let mut parts = request.uri().clone().into_parts();
            if let Ok(path_and_query) = rebuilt.parse() {
                parts.path_and_query = Some(path_and_query);
                if let Ok(uri) = Uri::from_parts(parts) {
                    *request.uri_mut() = uri;
                }
            }
        }
    }
    request
}

/// Privilege id → URL patterns (`loadPageMap`), only for privileges with patterns.
type PageMap = BTreeMap<String, Vec<String>>;

fn page_maps() -> &'static Mutex<HashMap<PathBuf, Arc<PageMap>>> {
    static MAPS: OnceLock<Mutex<HashMap<PathBuf, Arc<PageMap>>>> = OnceLock::new();
    MAPS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `mergePluggableACLs` + `loadPageMap` for one models tree, read once per process
/// (PHP caches the merged ACL for an hour).
pub(crate) fn page_map(models: &Path) -> Arc<PageMap> {
    if let Some(found) = page_maps().lock().expect("acl cache").get(models) {
        return found.clone();
    }
    let map = Arc::new(load_page_map(models));
    page_maps().lock().expect("acl cache").insert(models.to_path_buf(), map.clone());
    map
}

fn load_page_map(models: &Path) -> PageMap {
    // glob(models/*) then glob(vendor/*): both sorted, later modules override earlier keys.
    let mut files = Vec::new();
    for vendor in sorted_dirs(models) {
        for module in sorted_dirs(&vendor) {
            let file = module.join("ACL/ACL.xml");
            if file.is_file() {
                files.push(file);
            }
        }
    }
    let mut tags: BTreeMap<String, Option<Vec<String>>> = BTreeMap::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let Ok(document) = Document::parse(&text) else { continue };
        if document.root.name != "acl" {
            continue;
        }
        for node in document.root.element_children() {
            // An acl without a name is skipped.
            if node.child("name").is_none() {
                continue;
            }
            let patterns = node.child("patterns").map(|list| list.children_named("pattern").map(|pattern| pattern.text().trim().to_string()).collect());
            tags.insert(node.name.clone(), patterns);
        }
    }
    let mut map: PageMap = tags.into_iter().filter_map(|(key, patterns)| patterns.map(|patterns| (key, patterns))).collect();
    // Core's ACL.xml defines `page-all` as `*`; keep that even when the models
    // tree at hand (tests, a partial checkout) lacks the Core module.
    map.entry("page-all".into()).or_insert_with(|| vec!["*".into()]);
    map
}

fn sorted_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect())
        .unwrap_or_default();
    dirs.sort();
    dirs
}

/// `ACL::urlMatch`: `.` and `?` are literal, `*` is a wildcard, a trailing
/// `/*`, `&*` or `?*` also matches the bare prefix, a `#fragment` is ignored,
/// and the mask is anchored behind a leading `/`.
pub(crate) fn url_match(url: &str, mask: &str) -> bool {
    let url = url.split('#').next().unwrap_or("");
    let Some(url) = url.strip_prefix('/') else { return false };
    if let Some(base) = mask.strip_suffix('*').and_then(|prefix| prefix.strip_suffix(['/', '&', '?'])) {
        if glob(url, base) {
            return true;
        }
    }
    glob(url, mask)
}

/// Full match where `*` matches any run of characters (including none).
fn glob(text: &str, pattern: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return text == pattern;
    }
    let Some(mut rest) = text.strip_prefix(parts[0]) else { return false };
    let last = parts[parts.len() - 1];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

fn split_privs(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(',').filter(|name| !name.is_empty()).map(str::to_string)
}

/// One user's privilege names: own `<priv>` plus those of groups listing the
/// user's uid as member (`hasPrivilege`), each with the group's source networks.
fn user_grants(document: &Document, username: &str) -> Option<Vec<(String, Vec<String>)>> {
    let system = document.root.child("system")?;
    let user = system.children_named("user").find(|user| user.child("name").map(Element::text).as_deref() == Some(username))?;
    let uid = user.child("uid").map(Element::text).unwrap_or_default();
    let mut grants = Vec::new();
    for node in user.children_named("priv") {
        grants.extend(split_privs(&node.text()).map(|name| (name, Vec::new())));
    }
    for group in system.children_named("group") {
        let member = group.children_named("member").any(|node| node.text().split(',').any(|member| member == uid));
        if !member {
            continue;
        }
        let networks: Vec<String> = group.child("source_networks").map(|node| split_privs(&node.text()).collect()).unwrap_or_default();
        for node in group.children_named("priv") {
            grants.extend(split_privs(&node.text()).map(|name| (name, networks.clone())));
        }
    }
    Some(grants)
}

/// `ACL::hasPrivilege`.
pub(crate) fn has_privilege(document: &Document, username: &str, privilege: &str) -> bool {
    user_grants(document, username).is_some_and(|grants| grants.iter().any(|(name, _)| name == privilege))
}

/// `isAddressAllowed`: no networks means any address.
fn address_allowed(networks: &[String], remote: Option<IpAddr>) -> bool {
    if networks.is_empty() {
        return true;
    }
    let Some(remote) = remote else { return false };
    networks.iter().any(|net| in_cidr(remote, net))
}

fn in_cidr(address: IpAddr, net: &str) -> bool {
    let (base, bits) = match net.split_once('/') {
        Some((base, bits)) => (base, bits.parse::<u32>().ok()),
        None => (net, None),
    };
    let Ok(base) = base.trim().parse::<IpAddr>() else { return false };
    match (address, base) {
        (IpAddr::V4(address), IpAddr::V4(base)) => {
            let bits = bits.unwrap_or(32).min(32);
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
            u32::from(address) & mask == u32::from(base) & mask
        }
        (IpAddr::V6(address), IpAddr::V6(base)) => {
            let bits = bits.unwrap_or(128).min(128);
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
            u128::from(address) & mask == u128::from(base) & mask
        }
        _ => false,
    }
}

/// `ACL::urlMasks`: patterns of the user's own privileges, then of the
/// groups the client address may use, then the always-allowed logout and menu.
pub(crate) fn url_masks(document: &Document, map: &PageMap, username: &str, remote: Option<IpAddr>) -> Vec<String> {
    let mut masks = Vec::new();
    if let Some(grants) = user_grants(document, username) {
        for (name, networks) in grants {
            if !address_allowed(&networks, remote) {
                continue;
            }
            if let Some(patterns) = map.get(&name) {
                masks.extend(patterns.iter().cloned());
            }
        }
    }
    masks.push("index.php?logout".into());
    masks.push("api/core/menu/*".into());
    masks
}

/// `ACL::isPageAccessible`.
pub(crate) fn is_page_accessible(document: &Document, models: &Path, username: &str, url: &str, remote: Option<IpAddr>) -> bool {
    let map = page_map(models);
    url_masks(document, &map, username, remote).iter().any(|mask| url_match(url, mask))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_match_follows_php_regex_conversion() {
        assert!(url_match("/api/core/dashboard", "api/core/dashboard/*"), "a trailing /* also matches the bare path");
        assert!(url_match("/api/core/dashboard/save_widgets", "api/core/dashboard/*"));
        assert!(!url_match("/api/core/dashboardx", "api/core/dashboard/*"));
        assert!(url_match("/system_usermanager_passwordmg.php?x=1", "system_usermanager_passwordmg.php*"));
        assert!(url_match("/firewall_rules.php", "firewall_rules.php?*"));
        assert!(url_match("/firewall_rules.php?if=lan", "firewall_rules.php?*"));
        assert!(!url_match("/firewall_rulesXphp", "firewall_rules.php"), "a dot is literal");
        assert!(url_match("/ui/interfaces/overview#x", "ui/interfaces/overview"));
        assert!(url_match("/anything/at/all", "*"));
        assert!(url_match("/api/diagnostics/interface/get_arp", "api/diagnostics/interface/get_arp*"));
        assert!(url_match("/api/a/x/b", "api/a/*/b"));
        assert!(!url_match("/api/a/x/c", "api/a/*/b"));
        assert!(!url_match("api/core/dashboard", "api/core/dashboard"), "the url carries a leading slash");
    }

    #[test]
    fn cidr_checks_both_families() {
        assert!(in_cidr("10.0.2.2".parse().unwrap(), "10.0.2.0/24"));
        assert!(!in_cidr("10.0.3.2".parse().unwrap(), "10.0.2.0/24"));
        assert!(in_cidr("2001:db8::5".parse().unwrap(), "2001:db8::/64"));
        assert!(in_cidr("192.0.2.1".parse().unwrap(), "192.0.2.1"));
        assert!(!in_cidr("192.0.2.1".parse().unwrap(), "2001:db8::/64"));
    }

    #[test]
    fn masks_come_from_user_and_member_groups_with_source_networks() {
        let models = std::env::temp_dir().join(format!("opn-acl-map-{}", crate::tests::uuid_nonce()));
        std::fs::create_dir_all(models.join("OPNsense/Core/ACL")).unwrap();
        std::fs::create_dir_all(models.join("OPNsense/Zzz/ACL")).unwrap();
        std::fs::write(
            models.join("OPNsense/Core/ACL/ACL.xml"),
            "<acl><user-config-readonly><name>ro</name></user-config-readonly><page-system-login-logout><name>Lobby: Dashboard</name><patterns><pattern>ui/core/dashboard</pattern><pattern> api/core/dashboard/* </pattern></patterns></page-system-login-logout><page-all><name>All</name><patterns><pattern>*</pattern></patterns></page-all><page-x><name>X</name><patterns><pattern>old</pattern></patterns></page-x><nameless><patterns><pattern>*</pattern></patterns></nameless></acl>",
        )
        .unwrap();
        // A later module overrides an earlier key.
        std::fs::write(models.join("OPNsense/Zzz/ACL/ACL.xml"), "<acl><page-x><name>X</name><patterns><pattern>api/x/*</pattern></patterns></page-x></acl>").unwrap();
        let map = load_page_map(&models);
        assert_eq!(map.get("page-system-login-logout").unwrap(), &["ui/core/dashboard", "api/core/dashboard/*"]);
        assert_eq!(map.get("page-x").unwrap(), &["api/x/*"]);
        assert!(!map.contains_key("user-config-readonly"), "no patterns, no page map entry");
        assert!(!map.contains_key("nameless"));

        let document = Document::parse(r#"<opnsense><system><group><name>ops</name><member>1000,1001</member><priv>page-x</priv></group><group><name>office</name><member>1000</member><source_networks>192.0.2.0/24</source_networks><priv>page-all</priv></group><user><uid>1000</uid><name>ada</name><priv>page-system-login-logout,user-config-readonly</priv></user><user><uid>2000</uid><name>bob</name></user></system></opnsense>"#).unwrap();
        let outside = url_masks(&document, &map, "ada", Some("10.0.0.1".parse().unwrap()));
        assert_eq!(outside, ["ui/core/dashboard", "api/core/dashboard/*", "api/x/*", "index.php?logout", "api/core/menu/*"]);
        let inside = url_masks(&document, &map, "ada", Some("192.0.2.9".parse().unwrap()));
        assert!(inside.contains(&"*".to_string()), "{inside:?}");
        assert!(has_privilege(&document, "ada", "user-config-readonly"));
        assert!(has_privilege(&document, "ada", "page-all"), "hasPrivilege ignores source networks");
        assert!(!has_privilege(&document, "bob", "page-x"));
        assert_eq!(url_masks(&document, &map, "nobody", None), ["index.php?logout", "api/core/menu/*"]);
        let _ = std::fs::remove_dir_all(&models);
    }
}
