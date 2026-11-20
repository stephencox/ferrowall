//! `Auth/Base.php`'s `setGroupMembership()`: after an LDAP or RADIUS sign-in, the user's
//! local groups follow what the server says they are a member of (`memberOf`, or RADIUS
//! `Class`), within the groups the server may set; the local user is first created when the
//! server asks for that and they have no account yet.

use std::path::Path;

use ferrowall_model::syslog::{log, Facility, Severity};
use ferrowall_model::{Backend, Config, Document, Element};

use super::text;
use crate::backend::{configdp, Configd};

/// Where the sync writes: the config, and configd for `auth add user` and
/// `auth user changed`.
pub struct Target<'a> {
    pub config_path: &'a Path,
    pub configd: &'a Configd,
    pub revision: &'a ferrowall_model::Revision,
}

/// `getUser($username)`: the local user, compared case-insensitively when the server says so.
pub fn local_user<'a>(
    doc: &'a Document,
    name: &str,
    case_insensitive: bool,
) -> Option<&'a Element> {
    super::users(doc).find(|user| {
        let stored = text(user, "name");
        !stored.is_empty()
            && (stored == name
                || (case_insensitive && stored.to_lowercase() == name.to_lowercase()))
    })
}

fn groups(doc: &Document) -> impl Iterator<Item = &Element> {
    doc.root
        .child("system")
        .into_iter()
        .flat_map(|system| system.children_named("group"))
}

/// A group's members, every `<member>` split at commas.
fn members(group: &Element) -> Vec<String> {
    group
        .children_named("member")
        .flat_map(|member| {
            member
                .text()
                .split(',')
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn notice(message: &str) {
    log(Facility::Auth, Severity::Notice, "audit", message);
}

/// What the sync was asked: the server's answer and its settings.
pub struct Sync<'a> {
    pub user: &'a str,
    pub memberof: &'a str,
    /// The groups the server may set (lower case); all known groups when empty.
    pub scope: &'a [String],
    pub create_user: bool,
    pub default_groups: &'a [String],
    pub case_insensitive: bool,
}

/// `setGroupMembership()`.
pub fn set_group_membership(target: &Target, sync: &Sync) -> Result<(), ferrowall_model::Error> {
    let mut doc = Config::open(target.config_path)?.document;
    let uid_of = |doc: &Document| {
        local_user(doc, sync.user, sync.case_insensitive).map(|user| text(user, "uid"))
    };
    let mut uid = uid_of(&doc);
    let known: Vec<String> = groups(&doc)
        .map(|group| text(group, "name").to_lowercase())
        .collect();
    let mine: Vec<String> = uid
        .as_ref()
        .map(|uid| {
            groups(&doc)
                .filter(|group| members(group).contains(uid))
                .map(|group| text(group, "name").to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let server = server_groups(sync);
    let sync_groups: Vec<String> = if sync.scope.is_empty() {
        known
    } else {
        sync.scope
            .iter()
            .chain(sync.default_groups)
            .cloned()
            .collect()
    };
    // array_intersect() with sync_groups first: equal when the same groups are picked.
    let local_picked: Vec<bool> = sync_groups
        .iter()
        .map(|group| mine.contains(group))
        .collect();
    let server_picked: Vec<bool> = sync_groups
        .iter()
        .map(|group| server.iter().any(|(key, _)| key == group))
        .collect();
    if local_picked == server_picked {
        return Ok(());
    }
    if uid.is_none() && sync.create_user && create_user(target, sync.user) {
        doc = Config::open(target.config_path)?.document;
        uid = uid_of(&doc);
    }
    let Some(uid) = uid else {
        return Ok(());
    };
    let mut config = Config::open(target.config_path)?;
    config.lock()?;
    relink(&mut config.document, sync.user, &uid, &sync_groups, &server);
    config.save(target.revision)?;
    let _ = target
        .configd
        .configd_run(&configdp("auth user changed", &[sync.user]));
    Ok(())
}

/// The server's groups, by lower-cased name with where each came from: the defaults, then
/// each `cn=` at the start of a memberOf line.
fn server_groups(sync: &Sync) -> Vec<(String, String)> {
    let mut server: Vec<(String, String)> = sync
        .default_groups
        .iter()
        .map(|group| (group.clone(), group.clone()))
        .collect();
    for member in sync.memberof.split('\n') {
        // `strncasecmp($member, "cn=", 3)`: by bytes, so a line starting with wider
        // characters is simply no match.
        let Some(rest) = member
            .get(..3)
            .filter(|start| start.eq_ignore_ascii_case("cn="))
            .and(member.get(3..))
        else {
            continue;
        };
        let name = rest.split(',').next().unwrap_or_default().to_lowercase();
        match server.iter_mut().find(|(key, _)| *key == name) {
            Some(entry) => entry.1 = member.to_string(),
            None => server.push((name, member.to_string())),
        }
    }
    server
}

fn has(server: &[(String, String)], name: &str) -> bool {
    server
        .iter()
        .any(|(key, value)| key == name && !value.is_empty())
}

/// configd's `auth add user`: whether it answered `{"status": "ok"}`.
fn create_user(target: &Target, user: &str) -> bool {
    let added = target
        .configd
        .configd_run(&configdp("auth add user", &[user]))
        .unwrap_or_default();
    serde_json::from_str::<serde_json::Value>(added.trim())
        .ok()
        .is_some_and(|answer| {
            answer.get("status").and_then(serde_json::Value::as_str) == Some("ok")
        })
}

/// Each group the sync may set links or unlinks `uid` as the server says, logged as PHP does.
fn relink(
    document: &mut Document,
    user: &str,
    uid: &str,
    sync_groups: &[String],
    server: &[(String, String)],
) {
    let uid = uid.to_string();
    let system = document.root.child_mut("system");
    for group in system.into_iter().flat_map(|system| system.elements_mut()) {
        if group.name != "group" {
            continue;
        }
        let name = text(group, "name");
        let lower = name.to_lowercase();
        if !sync_groups.contains(&lower) {
            continue;
        }
        let mut list = members(group);
        let updated = if list.contains(&uid) && !has(server, &lower) {
            list.retain(|member| *member != uid);
            notice(&format!(
                "User: policy change for {} unlink group {name}",
                user
            ));
            Some(list.join(","))
        } else if !list.contains(&uid) && has(server, &lower) {
            let source = server
                .iter()
                .find(|(key, _)| *key == lower)
                .map(|(_, value)| value.clone())
                .unwrap_or_default();
            notice(&format!(
                "User: policy change for {} link group {name} [{source}]",
                user
            ));
            list.push(uid.clone());
            Some(list.join(","))
        } else {
            None
        };
        if let Some(updated) = updated {
            // `$group->member = …` sets the first <member>.
            match group.child_mut("member") {
                Some(member) => member.set_text(&updated),
                None => group.append_element("member").set_text(&updated),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{server_groups, Sync};

    /// A memberOf line is read whatever its first characters are: one starting with letters
    /// beyond ASCII is no group, and doesn't stop the others.
    #[test]
    fn a_group_line_with_wide_characters_is_skipped() {
        let sync = Sync {
            user: "lisa",
            memberof: "ÄÖgruppe\nCN=Admins,ou=groups,dc=lab\nÄ",
            scope: &[],
            create_user: false,
            default_groups: &[],
            case_insensitive: false,
        };
        let groups: Vec<String> = server_groups(&sync)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(groups, ["admins"]);
    }
}
