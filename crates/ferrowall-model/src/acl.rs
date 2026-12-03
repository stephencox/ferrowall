//! `ACL::mergePluggableACLs()`: the privileges of every `<vendor>/<module>/ACL/ACL.xml` under
//! the models directory, in glob order. An entry needs a `name`; a later module's entry
//! replaces an earlier one with the same id where the earlier one stood. Read here so both
//! the server's ACL and `Auth\FieldTypes\PrivField` take the same list.

use std::path::{Path, PathBuf};

use crate::Document;

/// One privilege: its id, its (untranslated) name, the URL patterns it grants, if any, and
/// its authority: how much of the system it puts in the user's hands (`limited`,
/// `administrative`, the default, or `unrestricted`).
#[derive(Debug, Clone)]
pub struct AclEntry {
    pub id: String,
    pub name: String,
    pub patterns: Option<Vec<String>>,
    pub authority: String,
}

/// `ACL::$authority_opts`.
const AUTHORITIES: [&str; 3] = ["limited", "administrative", "unrestricted"];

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

fn module_entries(module: &Path) -> Vec<AclEntry> {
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
        .filter_map(|entry| {
            let name = entry.child("name")?.text();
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
            let authority = entry
                .child("authority")
                .map(crate::Element::text)
                .filter(|authority| AUTHORITIES.contains(&authority.as_str()))
                .unwrap_or_else(|| "administrative".to_string());
            Some(AclEntry {
                id: entry.name.clone(),
                name,
                patterns,
                authority,
            })
        })
        .collect()
}

/// Every privilege of the installed modules, in `ACLtags` order.
pub fn entries(models_dir: &Path) -> Vec<AclEntry> {
    let mut entries: Vec<AclEntry> = Vec::new();
    for vendor in sorted_dirs(models_dir) {
        for module in sorted_dirs(&vendor) {
            for entry in module_entries(&module) {
                match entries.iter_mut().find(|existing| existing.id == entry.id) {
                    Some(existing) => *existing = entry,
                    None => entries.push(entry),
                }
            }
        }
    }
    entries
}
