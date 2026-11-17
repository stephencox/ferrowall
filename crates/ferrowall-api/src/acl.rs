//! `models/OPNsense/Core/ACL.php`: which URLs a user may open, from the privileges in the
//! installed `ACL/ACL.xml` files and the users and groups in `config.xml`.

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use ferrowall_model::{Document, Element};
use regex::Regex;

/// What every user may open, after their own privileges (`urlMasks()`).
const ALWAYS: [&str; 2] = ["index.php?logout", "api/core/menu/*"];
/// All a user who must change their password may open (`isPageAccessible()`).
const PASSWORD_CHANGE: [&str; 3] = [
    "system_usermanager_passwordmg.php*",
    "ui/user_portal",
    "api/user_portal/user/*",
];

/// The privileges of the installed modules, each id with its URL patterns.
#[derive(Debug)]
pub struct Acl {
    pages: Vec<(String, Vec<String>)>,
    compiled: HashMap<String, Option<Regex>>,
}

/// One user as `loadUserGroupRights()` keeps them.
#[derive(Default)]
struct UserRights {
    uid: String,
    privileges: Vec<String>,
    landing_page: Option<String>,
    groups: Vec<String>,
}

/// One group: its privileges and the networks it applies from.
struct GroupRights {
    name: String,
    privileges: Vec<String>,
    source_networks: Vec<String>,
}

impl Acl {
    /// `mergePluggableACLs()`: every `models/<vendor>/<module>/ACL/ACL.xml` in glob order. An
    /// entry needs a `name`; a later module's entry replaces an earlier one with the same id,
    /// where the earlier one stood. Only entries with patterns grant anything.
    pub fn load(app_dir: &Path) -> Acl {
        let mut tags: Vec<(String, Option<Vec<String>>)> = Vec::new();
        for vendor in sorted_dirs(&app_dir.join("models")) {
            for module in sorted_dirs(&vendor) {
                for (id, patterns) in module_entries(&module) {
                    match tags.iter_mut().find(|(existing, _)| *existing == id) {
                        Some(entry) => entry.1 = patterns,
                        None => tags.push((id, patterns)),
                    }
                }
            }
        }
        let pages: Vec<(String, Vec<String>)> = tags
            .into_iter()
            .filter_map(|(id, patterns)| Some((id, patterns?)))
            .collect();
        let compiled = pages
            .iter()
            .flat_map(|(_, patterns)| patterns.iter().map(String::as_str))
            .chain(ALWAYS)
            .chain(PASSWORD_CHANGE)
            .map(|mask| (mask.to_string(), compile(mask)))
            .collect();
        Acl { pages, compiled }
    }

    fn page(&self, id: &str) -> Option<&[String]> {
        self.pages
            .iter()
            .find(|(page, _)| page == id)
            .map(|(_, patterns)| patterns.as_slice())
    }

    fn matches(&self, mask: &str, uri: &str) -> bool {
        match self.compiled.get(mask) {
            Some(regex) => regex
                .as_ref()
                .is_some_and(|regex| regex.is_match(strip_fragment(uri))),
            None => url_match(mask, uri),
        }
    }

    /// `urlMasks()`: the user's own patterns, then those of each of their groups whose
    /// `source_networks` holds `remote` (or is empty), then the two everyone may open.
    fn url_masks(&self, doc: &Document, user: &str, remote: IpAddr) -> Vec<String> {
        let (users, groups) = rights(doc);
        let mut masks = Vec::new();
        if let Some(rights) = users.get(user) {
            let patterns = |privileges: &[String]| -> Vec<String> {
                privileges
                    .iter()
                    .filter_map(|id| self.page(id))
                    .flat_map(|patterns| patterns.iter().cloned())
                    .collect()
            };
            masks.extend(patterns(&rights.privileges));
            for name in &rights.groups {
                let Some(group) = groups.iter().find(|group| group.name == *name) else {
                    continue;
                };
                let allowed = group.source_networks.is_empty()
                    || group
                        .source_networks
                        .iter()
                        .any(|network| in_cidr(remote, network));
                if allowed {
                    masks.extend(patterns(&group.privileges));
                }
            }
        }
        masks.extend(ALWAYS.iter().map(|mask| mask.to_string()));
        masks
    }

    /// `isPageAccessible()`. `should_change_password` is the session's
    /// `user_shouldChangePassword`.
    pub fn is_page_accessible(
        &self,
        doc: &Document,
        user: &str,
        remote: IpAddr,
        uri: &str,
        should_change_password: bool,
    ) -> bool {
        if should_change_password {
            return PASSWORD_CHANGE.iter().any(|mask| self.matches(mask, uri));
        }
        self.url_masks(doc, user, remote)
            .iter()
            .any(|mask| self.matches(mask, uri))
    }

    /// `hasPrivilege()`: whether the user, or a group listing their uid, holds the privilege.
    /// Networks don't count here.
    pub fn has_privilege(&self, doc: &Document, user: &str, privilege: &str) -> bool {
        let system = doc.root.child("system");
        let elements = || system.into_iter().flat_map(Element::elements);
        let mut privileges: Vec<String> = Vec::new();
        let mut uid: Option<String> = None;
        for node in elements().filter(|node| node.name == "user" && text(node, "name") == user) {
            privileges.extend(split_filtered(node, "priv"));
            uid = Some(text(node, "uid"));
        }
        for group in elements().filter(|node| node.name == "group") {
            // in_array($uid, explode(',', $member)): a missing user's null equals an empty entry.
            let member = group
                .elements()
                .filter(|node| node.name == "member")
                .any(|member| {
                    member.text().split(',').any(|candidate| match &uid {
                        Some(uid) => loose_eq(uid, candidate),
                        None => candidate.is_empty(),
                    })
                });
            if member {
                privileges.extend(split_filtered(group, "priv"));
            }
        }
        privileges.iter().any(|held| held == privilege)
    }

    /// `getLandingPage()`: the password page when a change is due; the user's own
    /// `landing_page` if they may open it; `index.php` if they may open `/`; else the first of
    /// their patterns without its trailing wildcard. PHP skips patterns with
    /// `str_starts_with('api', $pattern)`, its arguments reversed, so only `*` and the
    /// prefixes of `api` are skipped; that is kept.
    pub fn landing_page(
        &self,
        doc: &Document,
        user: &str,
        remote: IpAddr,
        should_change_password: bool,
    ) -> Option<String> {
        if should_change_password {
            return Some("ui/user_portal".to_string());
        }
        let (users, _) = rights(doc);
        let rights = users.get(user)?;
        if let Some(page) = &rights.landing_page {
            let page = percent_decode(page.trim());
            let page = page.trim_start_matches(['/', '\\']);
            if !page.is_empty()
                && self.is_page_accessible(doc, user, remote, &format!("/{page}"), false)
            {
                return Some(page.to_string());
            }
        }
        if self.is_page_accessible(doc, user, remote, "/", false) {
            return Some("index.php".to_string());
        }
        let first = self
            .url_masks(doc, user, remote)
            .into_iter()
            .find(|pattern| !("api".starts_with(pattern.as_str()) || pattern == "*"))?;
        Some(trim_wildcard(&first))
    }
}

/// The ACL entries of one module: `(id, patterns)`, patterns `None` when the entry has none.
fn module_entries(module: &Path) -> Vec<(String, Option<Vec<String>>)> {
    let Ok(text) = std::fs::read_to_string(module.join("ACL/ACL.xml")) else {
        return Vec::new();
    };
    let Ok(document) = Document::parse_keeping_blanks(&text) else {
        return Vec::new();
    };
    if document.root.name != "acl" {
        return Vec::new();
    }
    document
        .root
        .elements()
        .filter(|entry| entry.child("name").is_some())
        .map(|entry| {
            let patterns = entry
                .child("patterns")
                .filter(|patterns| patterns.child("pattern").is_some())
                .map(|patterns| {
                    patterns
                        .elements()
                        .filter(|pattern| pattern.name == "pattern")
                        .map(|pattern| pattern.text().trim().to_string())
                        .collect()
                });
            (entry.name.clone(), patterns)
        })
        .collect()
}

/// `loadUserGroupRights()`: users by name (a later one with the same name replaces the
/// earlier), and groups by name in the order first seen. A user is in a group whose `member`
/// lists their uid.
fn rights(doc: &Document) -> (HashMap<String, UserRights>, Vec<GroupRights>) {
    let mut users: HashMap<String, UserRights> = HashMap::new();
    let mut uid_names: HashMap<String, String> = HashMap::new();
    let mut group_nodes: Vec<(String, &Element)> = Vec::new();
    for node in doc
        .root
        .child("system")
        .into_iter()
        .flat_map(Element::elements)
    {
        if node.name == "user" {
            let name = text(node, "name");
            let uid = text(node, "uid");
            uid_names.insert(uid.clone(), name.clone());
            users.insert(
                name,
                UserRights {
                    uid,
                    privileges: split_filtered(node, "priv"),
                    landing_page: Some(text(node, "landing_page")).filter(|page| !php_empty(page)),
                    groups: Vec::new(),
                },
            );
        } else if node.name == "group" {
            let name = text(node, "name");
            match group_nodes
                .iter_mut()
                .find(|(existing, _)| *existing == name)
            {
                Some(entry) => entry.1 = node,
                None => group_nodes.push((name, node)),
            }
        }
    }
    let mut groups = Vec::new();
    for (name, node) in group_nodes {
        for member in node.elements().filter(|child| child.name == "member") {
            let members = member.text();
            if members.is_empty() {
                continue;
            }
            for uid in members.split(',') {
                let Some(user) = uid_names.get(uid) else {
                    continue;
                };
                if let Some(rights) = users.get_mut(user) {
                    if loose_eq(&rights.uid, uid) {
                        rights.groups.push(name.clone());
                    }
                }
            }
        }
        groups.push(GroupRights {
            name,
            privileges: split_filtered(node, "priv"),
            source_networks: text(node, "source_networks")
                .split(',')
                .filter(|network| !php_empty(network))
                .map(str::to_string)
                .collect(),
        });
    }
    (users, groups)
}

/// `urlMatch()`: `.` and `?` are literal and `*` is a wildcard; a mask ending in `/*`, `&*`
/// or `?*` also matches without that ending. The rest of the mask is a regular expression,
/// as in PHP: a mask that doesn't compile matches nothing. Any `#…` is dropped from the URL.
pub fn url_match(mask: &str, uri: &str) -> bool {
    compile(mask).is_some_and(|regex| regex.is_match(strip_fragment(uri)))
}

fn compile(mask: &str) -> Option<Regex> {
    let mut pattern = mask
        .replace('.', "\\.")
        .replace('*', ".*")
        .replace('?', "\\?");
    // preg_replace('@([/&?])\.\*$@', '($1.*)?'): the `?` has become `\?` by now, so its
    // `\` stays in front and the result doesn't compile, as in PHP.
    if let Some(head) = pattern.strip_suffix(".*") {
        if let Some(marker) = head.chars().last().filter(|c| matches!(c, '/' | '&' | '?')) {
            pattern = format!("{}({marker}.*)?", &head[..head.len() - marker.len_utf8()]);
        }
    }
    Regex::new(&format!("^/{pattern}$")).ok()
}

fn strip_fragment(uri: &str) -> &str {
    uri.split('#').next().unwrap_or("")
}

/// `preg_replace('@[/&?]?\*$@', '', $pattern)`.
fn trim_wildcard(pattern: &str) -> String {
    match pattern.strip_suffix('*') {
        Some(head) => head
            .strip_suffix(['/', '&', '?'])
            .unwrap_or(head)
            .to_string(),
        None => pattern.to_string(),
    }
}

/// `Util::isIPInCIDR()`: the address in `network/bits`, of the same family. An IPv4 client
/// reaching a dual-stack listener counts as its IPv4 address.
fn in_cidr(remote: IpAddr, network: &str) -> bool {
    let Some((address, bits)) = network.trim().split_once('/') else {
        return false;
    };
    let (Ok(network), Ok(bits)) = (address.parse::<IpAddr>(), bits.parse::<u32>()) else {
        return false;
    };
    match (remote.to_canonical(), network) {
        (IpAddr::V4(remote), IpAddr::V4(network)) if bits <= 32 => {
            let mask = u32::MAX.checked_shl(32 - bits).unwrap_or(0);
            u32::from(remote) & mask == u32::from(network) & mask
        }
        (IpAddr::V6(remote), IpAddr::V6(network)) if bits <= 128 => {
            let mask = u128::MAX.checked_shl(128 - bits).unwrap_or(0);
            u128::from(remote) & mask == u128::from(network) & mask
        }
        _ => false,
    }
}

/// `array_filter(explode(',', …))` over every `name` child: empty and `0` entries dropped.
fn split_filtered(node: &Element, name: &str) -> Vec<String> {
    node.elements()
        .filter(|child| child.name == name)
        .flat_map(|child| {
            child
                .text()
                .split(',')
                .filter(|item| !php_empty(item))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn text(node: &Element, name: &str) -> String {
    node.child(name).map(Element::text).unwrap_or_default()
}

fn php_empty(text: &str) -> bool {
    text.is_empty() || text == "0"
}

/// PHP's `==` between two strings: numerically when both are integers, else exactly.
fn loose_eq(a: &str, b: &str) -> bool {
    match (a.trim().parse::<i64>(), b.trim().parse::<i64>()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = text
            .get(at + 1..at + 3)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The directories in `dir`, sorted by name as `glob()` sorts them.
fn sorted_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    dirs
}
