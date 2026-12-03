//! System: Configuration: Defaults' sections (`ConfigMaintenance.php`) through ferrowall,
//! against what PHP's own class made of the same config on the throwaway VM
//! (`tools/goldens/defaults.php`, recorded in goldens/defaults.php.json): the installed
//! models' map, the sections listed, and each section's reset on its own.

mod common;

use std::path::Path;

use common::{golden, lab_with, testdata, RecordedConfigd};
use ferrowall_model::config_maintenance::ConfigMaintenance;
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::{Context, Document, InstalledModels};
use serde_json::{json, Value};

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The installed models: their XML, and each model's class declaration as PHP has it.
fn models(recorded: &Value) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(&testdata("models"), dir.path());
    for (path, declaration) in recorded["classes"].as_object().unwrap() {
        let file = dir.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            file,
            format!("<?php\n\n{}\n{{\n}}\n", declaration.as_str().unwrap()),
        )
        .unwrap();
    }
    dir
}

fn masked(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(at) = rest.find(" persisted_at=\"") {
        out.push_str(&rest[..at]);
        let after = &rest[at + " persisted_at=\"".len()..];
        let end = after.find('"').unwrap();
        out.push_str(" persisted_at=\"<time>\"");
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn lab() -> Document {
    lab_with(None)
}

#[test]
fn the_installed_models_and_sections_are_phps() {
    let recorded = golden("defaults.php.json");
    let dir = models(&recorded);
    let cm = ConfigMaintenance::load(dir.path());
    let map: serde_json::Map<String, Value> = cm
        .map()
        .iter()
        .map(|(mount, mapped)| {
            (
                mount.clone(),
                json!({"description": mapped.description, "class": mapped.class}),
            )
        })
        .collect();
    assert_eq!(Value::Object(map), recorded["map"]);
    let mut sections = cm.traverse(&lab());
    sections.sort_by(|a, b| {
        a.description
            .to_ascii_lowercase()
            .cmp(&b.description.to_ascii_lowercase())
    });
    let listed: Vec<Value> = sections
        .iter()
        .map(|section| {
            json!({
                "description": section.description,
                "installed": if section.installed { "1" } else { "0" },
                "id": section.id,
            })
        })
        .collect();
    assert_eq!(Value::Array(listed), recorded["sections"]);
}

#[test]
fn defaults_reset_writes_what_php_writes_for_each_section() {
    let recorded = golden("defaults.php.json");
    let dir = models(&recorded);
    let cm = ConfigMaintenance::load(dir.path());
    let system = SystemFiles::at(&testdata("system"));
    let installed = InstalledModels::new(testdata("models"));
    let mut failed = Vec::new();
    let resets = recorded["reset"].as_object().unwrap();
    for (id, expected) in resets {
        let mut doc = lab();
        let before = doc.clone();
        let ctx = Context {
            document: &before,
            system: &system,
            backend: &RecordedConfigd,
            models: &installed,
            catalog: ferrowall_model::gettext::Catalog::english(),
        };
        if let Err(err) = cm.reset(&mut doc, id, &ctx) {
            failed.push(format!("{id}: {err}"));
            continue;
        }
        let found: Vec<String> = doc
            .find(&format!("/{}", id.replace('.', "/")))
            .iter()
            .map(|element| masked(&element.as_xml()))
            .collect();
        let expected: Vec<String> = expected
            .as_array()
            .unwrap()
            .iter()
            .map(|xml| xml.as_str().unwrap().to_string())
            .collect();
        if found != expected {
            failed.push(format!("{id}:\n  ours {found:?}\n  php  {expected:?}"));
        }
    }
    assert_eq!(resets.len(), 50);
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
