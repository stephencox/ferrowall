//! `www/diag_backup.php`: System: Configuration: Backups. The GET is the page's `$pconfig`
//! with the restore areas, the backup providers and the space the history uses; the POST is
//! one of its modes: the config downloaded (with or without RRD data, encrypted or not), a
//! file restored whole or by area (under the config lock, then the config migrated, the
//! history flushed and the system rebooted when asked), a provider's settings tested, or the
//! history's revision count saved.
//!
//! OPNsense's own code does what Rust doesn't: `pluginctl` lists the sync areas and migrates
//! the config, and the backup helper (port/files/ferrowall-backup.php) runs the providers
//! (plugins' PHP) and rrdtool's export and import, and checks the interfaces after a restore.

use std::path::Path;
use std::process::Command;

use ferrowall_model::{sprintf, strnatcasecmp, Config, Document, Element, Error, Node};
use serde_json::{json, Map, Value};

use super::legacy::{regroup, section, set, Custom, Page, Saved, Visit};
use super::legacy_util::{empty, text};
use crate::backup::crypt;
use crate::AppState;

pub const PAGE: Page = Page {
    name: "diag_backup.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// "config areas that are not suitable for config sync live here" (untranslated).
const AREAS: [(&str, &str); 8] = [
    ("bridges", "Bridge Devices"),
    ("gifs", "GIF Devices"),
    ("interfaces", "Interfaces"),
    ("laggs", "LAGG Devices"),
    ("ppps", "Point-to-Point Devices"),
    ("rrddata", "RRD Data"),
    ("vlans", "VLAN Devices"),
    ("wireless", "Wireless Devices"),
];

/// The console settings a full restore keeps (`$cfieldnames`).
const CONSOLE: [&str; 6] = [
    "usevirtualterminal",
    "primaryconsole",
    "secondaryconsole",
    "serialspeed",
    "serialusb",
    "disableconsolemenu",
];

/// `convert_config()`'s programs, after a restore is written.
const REGISTER: &str = "/usr/local/opnsense/scripts/firmware/register.php";

fn helper(state: &AppState, step: &str, input: &Value) -> Result<Value, Error> {
    ferrowall_model::trust::helper(
        &state.configd,
        state.system.trust_dir(),
        "backup",
        step,
        input,
    )
}

/// The restore areas: the static ones, and each sync area's sections (`plugins_xmlrpc_sync()`,
/// as `pluginctl -X` lists it), by description (`natcasesort()`).
fn areas(visit: &Visit) -> Vec<(String, String)> {
    let mut areas: Vec<(String, String)> = AREAS
        .iter()
        .map(|(id, name)| ((*id).to_string(), visit.catalog.gettext(name).to_string()))
        .collect();
    let listed = Command::new(&visit.state.pluginctl)
        .arg("-X")
        .output()
        .ok()
        .and_then(|output| serde_json::from_slice::<Value>(&output.stdout).ok());
    for (_, area) in listed
        .as_ref()
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let section = text(area, "section");
        if section.is_empty() || section == "0" {
            continue;
        }
        let description = text(area, "description");
        match areas.iter_mut().find(|(id, _)| *id == section) {
            Some(found) => found.1 = description,
            None => areas.push((section, description)),
        }
    }
    areas.sort_by(|a, b| strnatcasecmp(&a.1, &b.1));
    areas
}

/// The backup providers and their settings, as the helper lists them.
fn providers(state: &AppState) -> Vec<Value> {
    match helper(state, "providers", &json!({})) {
        Ok(Value::Array(found)) => found,
        _ => Vec::new(),
    }
}

/// `du -hs /conf/backup`'s first column, as the page splits it (`%4s`, so a short size
/// leaves the column empty): the directory's blocks, hard links once, humanized.
fn space_used(dir: &Path) -> String {
    fn walk(path: &Path, seen: &mut Vec<(u64, u64)>) -> u64 {
        use std::os::unix::fs::MetadataExt;
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return 0;
        };
        if meta.nlink() > 1 && !meta.is_dir() {
            if seen.contains(&(meta.dev(), meta.ino())) {
                return 0;
            }
            seen.push((meta.dev(), meta.ino()));
        }
        let mut blocks = meta.blocks();
        if meta.is_dir() {
            for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
                blocks += walk(&entry.path(), seen);
            }
        }
        blocks
    }
    let bytes = walk(dir, &mut Vec::new()) * 512;
    let shown = format!("{:>4}", humanize_number(bytes));
    shown
        .split_whitespace()
        .next()
        .filter(|_| !shown.starts_with(' '))
        .unwrap_or("")
        .to_string()
}

/// `humanize_number(buf, 5, bytes, "", HN_AUTOSCALE, HN_B | HN_NOSPACE | HN_DECIMAL)`.
fn humanize_number(bytes: u64) -> String {
    const PREFIXES: [&str; 7] = ["B", "K", "M", "G", "T", "P", "E"];
    let (divisor, cut) = (1024u64, 973u64);
    // len 5, a digit and a prefix: three more columns.
    let max = 10u64.pow(3);
    let (mut quotient, mut remainder, mut scale) = (bytes, 0u64, 0usize);
    while (quotient >= max
        || (quotient == max - 1 && (remainder >= cut || remainder >= divisor / 2)))
        && scale < 6
    {
        remainder = quotient % divisor;
        quotient /= divisor;
        scale += 1;
    }
    if ((quotient == 9 && remainder < cut) || quotient < 9) && scale > 0 {
        let s1 = quotient + (remainder * 10 + divisor / 2) / divisor / 10;
        let s2 = ((remainder * 10 + divisor / 2) / divisor) % 10;
        format!("{s1}.{s2}{}", PREFIXES[scale])
    } else {
        format!(
            "{}{}",
            quotient + (remainder + divisor / 2) / divisor,
            PREFIXES[scale]
        )
    }
}

fn backup_dir(state: &AppState) -> std::path::PathBuf {
    state
        .config_path
        .parent()
        .unwrap_or(Path::new("/"))
        .join("backup")
}

fn has_backups(state: &AppState) -> bool {
    std::fs::read_dir(backup_dir(state))
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with("config-") && name.ends_with(".xml")
        })
}

fn system_text(doc: &Document, name: &str) -> Option<String> {
    doc.root
        .child("system")
        .and_then(|system| system.child(name))
        .map(Element::text)
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let mut pconfig = Map::new();
    pconfig.insert(
        "backupcount".into(),
        system_text(visit.doc, "backupcount").map_or(Value::Null, Value::String),
    );
    for flag in ["rebootafterrestore", "keepconsole", "flush_history"] {
        pconfig.insert(flag.into(), json!(true));
    }
    pconfig.insert("decrypt".into(), json!(false));
    let providers = providers(visit.state);
    for provider in &providers {
        let id = text(provider, "id");
        for field in provider["fields"].as_array().into_iter().flatten() {
            pconfig.insert(
                format!("{id}_{}", text(field, "name")),
                field["value"].clone(),
            );
        }
    }
    let areas: Vec<Value> = areas(visit)
        .into_iter()
        .map(|(id, name)| json!({"id": id, "name": name}))
        .collect();
    let space = has_backups(visit.state).then(|| space_used(&backup_dir(visit.state)));
    Ok(json!({
        "pconfig": pconfig,
        "areas": areas,
        "providers": providers,
        "space_used": space,
    }))
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let providers = providers(visit.state);
    let setup = providers
        .iter()
        .map(|provider| text(provider, "id"))
        .find(|id| !empty(post.get(format!("setup_{id}").as_str())));
    if let Some(id) = setup {
        let provider = providers
            .iter()
            .find(|provider| text(provider, "id") == id)
            .cloned()
            .unwrap_or(Value::Null);
        return setup_provider(visit, &provider, post);
    }
    if !empty(post.get("restore")) {
        restore(visit, post)
    } else if !empty(post.get("download")) {
        download(visit, post)
    } else if !empty(post.get("save")) {
        save(visit, post)
    } else {
        Saved::Page {
            answer: json!({"result": "saved"}),
            write: None,
            steps: Vec::new(),
        }
    }
}

/// The download: config.xml as it is on disk, the RRD data before its closing tag unless
/// left out, encrypted when asked, as `config-<host>-<YmdHis>.xml`.
fn download(visit: &mut Visit, post: &Value) -> Saved {
    let catalog = visit.catalog;
    let encrypt = !empty(post.get("encrypt"));
    let (password, confirmed) = (
        text(post, "encrypt_password"),
        text(post, "encrypt_passconf"),
    );
    if encrypt && (crate::php::empty_text(&password) || crate::php::empty_text(&confirmed)) {
        return Saved::Invalid(vec![catalog
            .gettext("You must supply and confirm the password for encryption.")
            .into()]);
    }
    if encrypt && password != confirmed {
        return Saved::Invalid(vec![catalog.gettext("The passwords do not match.").into()]);
    }
    let host = format!(
        "{}.{}",
        system_text(visit.doc, "hostname").unwrap_or_default(),
        system_text(visit.doc, "domain").unwrap_or_default()
    );
    let stamp = jiff::Zoned::now()
        .with_time_zone(visit.state.zone.clone())
        .strftime("%Y%m%d%H%M%S")
        .to_string();
    let name = format!("config-{host}-{stamp}.xml");
    let mut data = std::fs::read_to_string(&visit.state.config_path).unwrap_or_default();
    if empty(post.get("donotbackuprrd")) {
        let rrd = helper(visit.state, "rrd_export", &json!({}))
            .map(|answer| text(&answer, "xml"))
            .unwrap_or_default();
        data = data.replace("</opnsense>", &format!("{rrd}</opnsense>"));
    }
    if encrypt {
        // "XXX this *could* fail, not handled": the download is then empty.
        data =
            crypt::encrypt(data.as_bytes(), &password, &version(visit.state)).unwrap_or_default();
    }
    Saved::Page {
        answer: json!({"result": "download", "name": name, "content": data}),
        write: None,
        steps: Vec::new(),
    }
}

/// `opnsense-version -Nv`: the product's name and version.
fn version(state: &AppState) -> String {
    let core: Value = std::fs::read_to_string(&state.version_file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    format!(
        "{} {}",
        text(&core, "product_name"),
        text(&core, "product_version")
    )
}

/// What a restore says, translated before the config is touched.
struct Said {
    restored: String,
    area_restored: String,
    not_restored: String,
    not_parsed: String,
    missing_area: String,
    mismatch: String,
    postponing: String,
    rebooting: String,
}

impl Said {
    fn new(catalog: &ferrowall_model::gettext::Catalog) -> Said {
        Said {
            restored: catalog.gettext("The configuration has been restored.").into(),
            area_restored: catalog.gettext("The configuration area has been restored.").into(),
            not_restored: catalog.gettext("The configuration could not be restored.").into(),
            not_parsed: catalog.gettext("The selected config file could not be parsed.").into(),
            missing_area: catalog
                .gettext("At least one requested restore area could not be found: %s.")
                .into(),
            mismatch: sprintf(
                catalog.gettext(
                    "Interfaces do not seem to match, please check the %sassignments%s now for missing devices.",
                ),
                &["<a href=\"/ui/interfaces/assignment\">", "</a>"],
            ),
            postponing: catalog.gettext("Postponing reboot.").into(),
            rebooting: catalog
                .gettext("The system is rebooting now. This may take one minute.")
                .into(),
        }
    }
}

/// How the restore runs: the page's checkboxes and areas.
struct Restoring {
    data: String,
    areas: Vec<String>,
    names: Vec<(String, String)>,
    reboot: bool,
    keep_console: bool,
    flush_history: bool,
    said: Said,
}

fn restore(visit: &mut Visit, post: &Value) -> Saved {
    let catalog = visit.catalog;
    let mut errors: Vec<String> = Vec::new();
    let decrypt = !empty(post.get("decrypt"));
    let password = text(post, "decrypt_password");
    if decrypt && crate::php::empty_text(&password) {
        errors.push(
            catalog
                .gettext("You must supply the password for decryption.")
                .into(),
        );
    }
    if readonly(visit) {
        errors.push(
            catalog
                .gettext("You do not have the permission to perform this action.")
                .into(),
        );
    }
    let mut data = None;
    match post.get("conffile").and_then(Value::as_str) {
        Some(file) if !file.is_empty() => data = Some(file.to_string()),
        Some(_) => errors.push(sprintf(
            catalog.gettext("Warning, could not read file %s"),
            &[&text(post, "conffile_name")],
        )),
        None => errors.push(
            catalog
                .gettext("The configuration could not be restored (file upload error).")
                .into(),
        ),
    }
    if decrypt {
        data = data
            .and_then(|file| crypt::decrypt(&file, &password))
            .map(|plain| String::from_utf8_lossy(&plain).into_owned())
            .filter(|plain| !plain.is_empty());
        if data.is_none() {
            errors.push(
                catalog
                    .gettext("The uploaded file could not be decrypted.")
                    .into(),
            );
        }
    }
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let restoring = Restoring {
        data: data.unwrap_or_default(),
        areas: super::legacy_util::list(post, "restorearea"),
        names: areas(visit),
        reboot: !empty(post.get("rebootafterrestore")),
        keep_console: !empty(post.get("keepconsole")),
        flush_history: !empty(post.get("flush_history")),
        said: Said::new(catalog),
    };
    let work: Custom =
        Box::new(move |config, state, revision| restoring.run(config, state, revision));
    Saved::Custom(work)
}

/// `convert_config()`: the model migrations, the interfaces' registration and the release
/// type, each by its own program (failures ignored, as `mwexecf()` ignores them).
fn convert_config(state: &AppState) {
    let _ = Command::new(&state.pluginctl).arg("-M").status();
    let _ = Command::new(&state.pluginctl).arg("-i").status();
    let _ = Command::new(REGISTER).arg("sync").status();
}

/// The element at a dotted path (`system.user`), and its parent.
fn parent_of<'a>(root: &'a Element, path: &[&str]) -> Option<&'a Element> {
    path.iter()
        .try_fold(root, |element, name| element.child(name))
}

fn element_at_mut<'a>(element: &'a mut Element, path: &[&str]) -> Option<&'a mut Element> {
    match path.split_first() {
        None => Some(element),
        Some((first, rest)) => element_at_mut(element.child_mut(first)?, rest),
    }
}

/// `restore_config_section()` over the config: for each area (a set of sections), the
/// sections the file has replace the config's, those it lacks go; an area the file has none
/// of fails. Answers the sections restored and the areas that failed.
fn restore_sections(
    old: &mut Element,
    new: &Element,
    areas: &[String],
) -> (Vec<String>, Vec<String>) {
    let (mut restored, mut failed) = (Vec::new(), Vec::new());
    for area in areas {
        let sections: Vec<&str> = area.split(',').collect();
        let found: Vec<&str> = sections
            .iter()
            .copied()
            .filter(|section| {
                let path: Vec<&str> = section.split('.').collect();
                let (target, parents) = path.split_last().unwrap_or((&"", &[]));
                parent_of(new, parents).is_some_and(|parent| parent.child(target).is_some())
            })
            .collect();
        if found.is_empty() {
            failed.push(area.clone());
            continue;
        }
        for section in sections.iter().filter(|section| !found.contains(section)) {
            let path: Vec<&str> = section.split('.').collect();
            let (target, parents) = path.split_last().unwrap_or((&"", &[]));
            if let Some(element) =
                element_at_mut(old, parents).filter(|element| element.child(target).is_some())
            {
                element
                    .children
                    .retain(|node| !matches!(node, Node::Element(child) if child.name == *target));
                restored.push((*section).to_string());
            }
        }
        for section in &found {
            let path: Vec<&str> = section.split('.').collect();
            let (target, parents) = path.split_last().unwrap_or((&"", &[]));
            let Some(source) = parent_of(new, parents) else {
                continue;
            };
            let replacements: Vec<Node> = source
                .children_named(target)
                .map(|child| Node::Element(child.clone()))
                .collect();
            let mut element = &mut *old;
            for name in parents {
                if element.child(name).is_none() {
                    element.append_element(name);
                }
                element = element.child_mut(name).expect("the level was just made");
            }
            let named = |node: &Node| matches!(node, Node::Element(child) if child.name == *target);
            let at = element
                .children
                .iter()
                .position(named)
                .unwrap_or(element.children.len());
            element.children.retain(|node| !named(node));
            let at = at.min(element.children.len());
            element.children.splice(at..at, replacements);
            restored.push((*section).to_string());
        }
    }
    (restored, failed)
}

/// Whether the config holds RRD data (`!empty($config['rrddata'])`).
fn has_rrd(doc: &Document) -> bool {
    doc.root
        .child("rrddata")
        .is_some_and(|rrd| rrd.elements().next().is_some() || !crate::php::empty_text(&rrd.text()))
}

/// The config saved again from the document (`write_config()`), with `description`.
fn write(
    config: &mut Config,
    revision: &ferrowall_model::Revision,
    description: Option<&str>,
) -> Result<(), Error> {
    config.lock()?;
    regroup(&mut config.document.root);
    let mut revision = revision.clone();
    if let Some(description) = description {
        revision.description = Some(description.to_string());
    }
    config.save(&revision)?;
    Ok(())
}

impl Restoring {
    fn run(
        self,
        config: &mut Config,
        state: &AppState,
        revision: &ferrowall_model::Revision,
    ) -> Result<Value, Error> {
        let mut errors: Vec<String> = Vec::new();
        let mut savemsg = String::new();
        let mut reboot = false;
        if self.areas.is_empty() {
            self.whole(
                config,
                state,
                revision,
                &mut errors,
                &mut savemsg,
                &mut reboot,
            )?;
        } else {
            self.by_area(
                config,
                state,
                revision,
                &mut errors,
                &mut savemsg,
                &mut reboot,
            )?;
        }
        if config.is_locked() {
            config.unlock()?;
        }
        let mismatch = helper(state, "mismatch", &json!({}))
            .is_ok_and(|answer| answer["mismatch"] == json!(true));
        if mismatch {
            savemsg.push(' ');
            savemsg.push_str(&self.said.mismatch);
            if reboot {
                savemsg.push(' ');
                savemsg.push_str(&self.said.postponing);
                reboot = false;
            }
        }
        if reboot {
            savemsg.push(' ');
            savemsg.push_str(&self.said.rebooting);
        }
        if errors.is_empty() && self.flush_history {
            use ferrowall_model::Backend;
            let _ = state.configd.configd_run("system flush config_history");
            let mut flushed = Config::open(&state.config_path)?;
            write(
                &mut flushed,
                revision,
                Some("System restore flushed local history"),
            )?;
        }
        if reboot {
            let _ = state.configd.run_detached("system reboot");
        }
        Ok(if errors.is_empty() {
            json!({"result": "saved", "savemsg": savemsg})
        } else {
            json!({"result": "failed", "input_errors": errors, "savemsg": savemsg})
        })
    }

    /// The whole file: `restoreBackup()`, then the console settings kept and the RRD data
    /// imported, as asked.
    fn whole(
        &self,
        config: &mut Config,
        state: &AppState,
        revision: &ferrowall_model::Revision,
        errors: &mut Vec<String>,
        savemsg: &mut String,
        reboot: &mut bool,
    ) -> Result<(), Error> {
        let console: Vec<(&str, Option<String>)> = CONSOLE
            .iter()
            .map(|name| (*name, system_text(&config.document, name)))
            .collect();
        if config.overwrite(&self.data).is_err() {
            // `restoreBackup()` puts the config back and saves it.
            config.save(revision)?;
            errors.push(self.said.not_restored.clone());
            return Ok(());
        }
        *reboot = self.reboot;
        let mut flush = false;
        if self.keep_console {
            for (name, value) in &console {
                let top = config.document.root.child(name).is_some();
                match value {
                    None if top => {
                        // `unset($config[$fieldname])`: the top-level element, as the page does.
                        config.document.root.children.retain(
                            |node| !matches!(node, Node::Element(element) if element.name == *name),
                        );
                    }
                    _ => set(
                        section(&mut config.document, "system"),
                        name,
                        value.as_deref().unwrap_or_default(),
                    ),
                }
            }
            flush = true;
        }
        if has_rrd(&config.document) {
            helper(state, "rrd_import", &json!({}))?;
            config.document.root.children.retain(
                |node| !matches!(node, Node::Element(element) if element.name == "rrddata"),
            );
            flush = true;
        }
        if flush {
            write(config, revision, None)?;
            convert_config(state);
        }
        *savemsg = self.said.restored.clone();
        Ok(())
    }

    /// The areas chosen (`restore_config_section()`), then the RRD data imported if the
    /// config now holds some.
    fn by_area(
        &self,
        config: &mut Config,
        state: &AppState,
        revision: &ferrowall_model::Revision,
        errors: &mut Vec<String>,
        savemsg: &mut String,
        reboot: &mut bool,
    ) -> Result<(), Error> {
        let Ok(new) = Document::parse(&self.data) else {
            errors.push(self.said.not_parsed.clone());
            return Ok(());
        };
        let mut doc = config.document.clone();
        let (restored, failed) = restore_sections(&mut doc.root, &new.root, &self.areas);
        if !failed.is_empty() {
            let names: Vec<String> = failed
                .iter()
                .map(|area| {
                    self.names
                        .iter()
                        .find(|(id, _)| id == area)
                        .map(|(_, name)| name.clone())
                        .unwrap_or_default()
                })
                .collect();
            errors.push(sprintf(&self.said.missing_area, &[&names.join(", ")]));
            return Ok(());
        }
        if !restored.is_empty() {
            config.document = doc;
            let description = format!("Restored sections ({}) of config file", restored.join(","));
            write(config, revision, Some(&description))?;
            convert_config(state);
        }
        let mut current = Config::open(&state.config_path)?;
        if has_rrd(&current.document) {
            helper(state, "rrd_import", &json!({}))?;
            current.document.root.children.retain(
                |node| !matches!(node, Node::Element(element) if element.name == "rrddata"),
            );
            write(&mut current, revision, None)?;
            convert_config(state);
        }
        *reboot = self.reboot;
        *savemsg = self.said.area_restored.clone();
        Ok(())
    }
}

/// "Setup/Test": the provider's settings through the helper (which saves them, runs a
/// backup when the provider is enabled, and configures cron), the config unlocked first as
/// the provider's model saves it itself.
/// `userHasPrivilege(getUserEntry(...), 'user-config-readonly')`.
fn readonly(visit: &Visit) -> bool {
    visit.user != "root"
        && visit.state.acl().has_privilege(
            visit.doc,
            visit.user,
            "user-config-readonly",
            visit.remote,
        )
}

fn setup_provider(visit: &mut Visit, provider: &Value, post: &Value) -> Saved {
    // 26.7.10: providers save through the MVC config, which doesn't check this as
    // write_config() does.
    if readonly(visit) {
        return Saved::Invalid(vec![visit
            .catalog
            .gettext("You do not have the permission to perform this action.")
            .into()]);
    }
    let id = text(provider, "id");
    let mut fields = Map::new();
    for field in provider["fields"].as_array().into_iter().flatten() {
        let name = text(field, "name");
        let posted = post.get(format!("{id}_{name}").as_str()).cloned();
        let value = if text(field, "type") == "file" {
            posted
                .filter(|value| !empty(Some(value)))
                .unwrap_or(Value::Null)
        } else {
            posted.unwrap_or(Value::Null)
        };
        fields.insert(name, value);
    }
    let no_files = visit
        .catalog
        .gettext("Saved settings, but remote backup returned no files.")
        .to_string();
    let listed = visit
        .catalog
        .gettext("Backup successful, current file list:")
        .to_string();
    let work: Custom = Box::new(move |config, state, _| {
        config.unlock()?;
        let answer = helper(state, "setup", &json!({"provider": id, "fields": fields}))?;
        let errors: Vec<Value> = answer["errors"].as_array().cloned().unwrap_or_default();
        let mut result = json!({"result": if errors.is_empty() { "saved" } else { "failed" }, "input_errors": errors});
        if answer["enabled"] == json!(true) {
            let files: Vec<String> = answer["files"]
                .as_array()
                .into_iter()
                .flatten()
                .map(crate::php::string)
                .collect();
            let message = if files.is_empty() {
                no_files
            } else {
                let mut message = format!("{listed}<br>");
                for file in files {
                    message.push_str("<br>");
                    message.push_str(&file);
                }
                message
            };
            result["input_messages"] = json!(message);
        }
        Ok(result)
    });
    Saved::Custom(work)
}

/// The revision count: a positive number, or none for the default.
fn save(visit: &mut Visit, post: &Value) -> Saved {
    let count = post.get("backupcount").filter(|value| !value.is_null());
    let given = count
        .map(crate::php::string)
        .filter(|value| !value.is_empty());
    if let Some(value) = &given {
        let positive = value.trim().parse::<f64>().is_ok_and(|number| number > 0.0);
        if !positive {
            return Saved::Invalid(vec![visit
                .catalog
                .gettext("Backup count must be greater than zero.")
                .into()]);
        }
    }
    let system = section(visit.doc, "system");
    match &given {
        Some(value) => set(system, "backupcount", value),
        None => super::legacy::unset(system, "backupcount"),
    }
    let (message, args) = super::system_advanced_admin::std_save_message(visit.doc);
    Saved::Page {
        answer: json!({
            "result": "saved",
            "savemsg": sprintf(visit.catalog.gettext(message), &args.iter().map(String::as_str).collect::<Vec<_>>()),
        }),
        write: Some(super::legacy::Write::Described(
            "Changed backup revision count".into(),
        )),
        steps: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::humanize_number;

    /// FreeBSD's `du -h` columns.
    #[test]
    fn sizes_read_as_du_prints_them() {
        assert_eq!(humanize_number(512), "512B");
        assert_eq!(humanize_number(4096), "4.0K");
        assert_eq!(humanize_number(10 * 1024), "10K");
        assert_eq!(humanize_number(3_900_000), "3.7M");
        assert_eq!(humanize_number(1023 * 1024), "1.0M");
    }
}
