//! What has changed on the installed box: the tracked files hashed and compared with the
//! closest verified manifest (the one most files match), kept as a snapshot. A file is
//! changed when its checksum differs, when the manifest lists it and it is gone (or can't be
//! read, or its tree can't be listed), or when it is on disk and not listed. The snapshot is
//! rebuilt aside when the version file changes (checked at most every 10 s), and asking for
//! it never waits on the hashing.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};

use super::manifest::{Manifest, TRACKED};
use super::pages::{files, Target};

/// What has changed, against which versions.
#[derive(Debug)]
pub struct Snapshot {
    /// The installed core's `product_version`.
    pub installed: String,
    /// Every verified version, as the manifests name them.
    pub verified: Vec<String>,
    /// The changed tracked files, by path under the root.
    pub changed: BTreeSet<String>,
}

impl Snapshot {
    /// Whether a page standing on `files` is read-only: one of them changed, or a changed
    /// file lies under one ending in `/` (a directory it stands on whole).
    pub fn guarded(&self, files: &BTreeSet<String>) -> bool {
        files.iter().any(|file| {
            if file.ends_with('/') {
                self.changed
                    .range::<String, _>(file.clone()..)
                    .next()
                    .is_some_and(|changed| changed.starts_with(file.as_str()))
            } else {
                self.changed.contains(file)
            }
        })
    }
}

/// The installed tracked files and their checksums (`None`: unreadable).
pub(crate) struct Sums {
    pub files: BTreeMap<String, Option<String>>,
}

fn walk(
    root: &Path,
    dir: &Path,
    extensions: &[&str],
    recursive: bool,
    out: &mut BTreeMap<String, Option<String>>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if recursive {
                walk(root, &path, extensions, recursive, out);
            }
            continue;
        }
        let tracked = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extensions.contains(&extension));
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        if tracked {
            let sum = std::fs::read(&path)
                .ok()
                .map(|bytes| hex(&Sha256::digest(&bytes)));
            out.insert(relative.to_string_lossy().into_owned(), sum);
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Every tracked file under `root` with its checksum.
pub(crate) fn sums(root: &Path) -> Sums {
    let mut files = BTreeMap::new();
    for (tree, extensions, recursive) in TRACKED {
        walk(root, &root.join(tree), extensions, *recursive, &mut files);
    }
    Sums { files }
}

/// A manifest of the tree at `root` as it is now, as `tools/guard/record.sh` records one
/// from a box (an unreadable file is left out).
pub fn record(root: &Path, version: &str) -> Manifest {
    Manifest {
        version: version.into(),
        files: sums(root)
            .files
            .into_iter()
            .filter_map(|(path, sum)| Some((path, sum?)))
            .collect(),
    }
}

/// The installed core's `product_version`, or nothing.
fn installed(version_file: &Path) -> String {
    std::fs::read_to_string(version_file)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value.get("product_version")?.as_str().map(String::from))
        .unwrap_or_default()
}

/// The module a tracked file belongs to: `…/OPNsense/<Module>/` for the MVC trees, else its
/// directory (`www`, `…/views/layout_partials`).
fn module_of(path: &str) -> &str {
    if let Some(at) = path.find("/OPNsense/") {
        let after = at + "/OPNsense/".len();
        if let Some(end) = path[after..].find('/') {
            return &path[..after + end];
        }
    }
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The snapshot of `root` against the closest of `manifests`.
pub fn compute(root: &Path, version_file: &Path, manifests: &[Manifest]) -> Snapshot {
    let sums = sums(root);
    let matching = |manifest: &Manifest| {
        manifest
            .files
            .iter()
            .filter(|(path, sum)| sums.files.get(*path) == Some(&Some((*sum).clone())))
            .count()
    };
    let closest = manifests
        .iter()
        .fold(None, |best: Option<(&Manifest, usize)>, manifest| {
            let count = matching(manifest);
            match best {
                Some((_, most)) if most >= count => best,
                _ => Some((manifest, count)),
            }
        });
    let mut changed = BTreeSet::new();
    match closest {
        Some((manifest, _)) => {
            for (path, sum) in &manifest.files {
                if sums.files.get(path) != Some(&Some(sum.clone())) {
                    changed.insert(path.clone());
                }
            }
            // A file no manifest lists is a change in a module a manifest knows (a new form,
            // a new model); one in a module none knows is a plugin's, which ferrowall doesn't
            // serve, and no change.
            let known: BTreeSet<&str> = manifests
                .iter()
                .flat_map(|manifest| manifest.files.keys())
                .map(|path| module_of(path))
                .collect();
            for path in sums.files.keys() {
                if !manifest.files.contains_key(path) && known.contains(module_of(path)) {
                    changed.insert(path.clone());
                }
            }
        }
        None => changed.extend(sums.files.into_keys()),
    }
    Snapshot {
        installed: installed(version_file),
        verified: manifests
            .iter()
            .map(|manifest| manifest.version.clone())
            .collect(),
        changed,
    }
}

/// Why a guarded page doesn't write (the banner's text too).
pub fn message(snapshot: &Snapshot) -> String {
    format!(
        "This page changed in OPNsense {} since ferrowall {} was verified against OPNsense {}. It is read-only in ferrowall: make the change in the OPNsense GUI.",
        snapshot.installed,
        env!("CARGO_PKG_VERSION"),
        snapshot.verified.join(", ")
    )
}

/// How often the version file is looked at for an update.
const INTERVAL: Duration = Duration::from_secs(10);

/// How old a snapshot may be before it is rebuilt anyway: a file patched without an update
/// (`opnsense-patch`), or one an update replaced after the version file, is seen by then.
const MAX_AGE: Duration = Duration::from_secs(60);

type Stamp = Option<(u64, Option<SystemTime>)>;

fn stamp(version_file: &Path) -> Stamp {
    std::fs::metadata(version_file)
        .ok()
        .map(|meta| (meta.len(), meta.modified().ok()))
}

/// The current snapshot, with when it was built, from which version file, and its number.
struct Current {
    snapshot: Arc<Snapshot>,
    taken: Instant,
    stamp: Stamp,
    generation: u64,
}

struct Check {
    at: Instant,
    running: bool,
    interval: Duration,
    max_age: Duration,
}

/// What each snapshot's pages stand on, read once per snapshot (its generation).
#[derive(Default)]
struct Cache {
    generation: u64,
    pages: HashMap<String, Arc<BTreeSet<String>>>,
    callers: Option<Arc<HashMap<String, BTreeSet<String>>>>,
}

struct Inner {
    root: PathBuf,
    version_file: PathBuf,
    manifests: &'static [Manifest],
    current: Mutex<Current>,
    check: Mutex<Check>,
    /// Held while a snapshot is built, so two builds don't run at once.
    building: Mutex<()>,
    cache: Mutex<Cache>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Inner {
    /// A snapshot built now, made the current one.
    fn rebuild(&self) -> Arc<Snapshot> {
        let _building = locked(&self.building);
        let stamp = stamp(&self.version_file);
        let next = Arc::new(compute(&self.root, &self.version_file, self.manifests));
        let mut current = locked(&self.current);
        *current = Current {
            snapshot: Arc::clone(&next),
            taken: Instant::now(),
            stamp,
            generation: current.generation + 1,
        };
        next
    }
}

/// The update guard: the current snapshot, and each page's files.
#[derive(Clone)]
pub struct Guard {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Guard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Guard")
            .field("root", &self.inner.root)
            .field("snapshot", &locked(&self.inner.current).snapshot)
            .finish_non_exhaustive()
    }
}

/// Resets the background build's mark however the build ends (a panic too).
struct Running<'a>(&'a Mutex<Check>);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        locked(self.0).running = false;
    }
}

impl Guard {
    /// The guard of the tree at `root` (`/usr/local`), its first snapshot built now.
    pub fn new(root: PathBuf, version_file: PathBuf, manifests: &'static [Manifest]) -> Guard {
        let first = compute(&root, &version_file, manifests);
        let stamp = stamp(&version_file);
        Guard {
            inner: Arc::new(Inner {
                root,
                version_file,
                manifests,
                current: Mutex::new(Current {
                    snapshot: Arc::new(first),
                    taken: Instant::now(),
                    stamp,
                    generation: 0,
                }),
                check: Mutex::new(Check {
                    at: Instant::now(),
                    running: false,
                    interval: INTERVAL,
                    max_age: MAX_AGE,
                }),
                building: Mutex::new(()),
                cache: Mutex::new(Cache::default()),
            }),
        }
    }

    /// The same guard, looking for an update every `interval` instead of every 10 s.
    pub fn with_interval(self, interval: Duration) -> Guard {
        locked(&self.inner.check).interval = interval;
        self
    }

    /// The same guard, rebuilding a snapshot older than `age` instead of 60 s.
    pub fn with_max_age(self, age: Duration) -> Guard {
        locked(&self.inner.check).max_age = age;
        self
    }

    /// Whether the current snapshot is out of date: the version file changed since it was
    /// built, or it is older than the maximum age.
    fn stale(&self) -> bool {
        let max_age = locked(&self.inner.check).max_age;
        let current = locked(&self.inner.current);
        stamp(&self.inner.version_file) != current.stamp || current.taken.elapsed() >= max_age
    }

    /// The current snapshot, at once (for reads: the banner, the shell). When it is out of
    /// date (looked at every 10 s), a new one is built aside and answers later asks.
    pub fn snapshot(&self) -> Arc<Snapshot> {
        let current = Arc::clone(&locked(&self.inner.current).snapshot);
        let due = {
            let mut check = locked(&self.inner.check);
            let due = !check.running && check.at.elapsed() >= check.interval;
            if due {
                check.at = Instant::now();
            }
            due
        };
        if due && self.stale() {
            locked(&self.inner.check).running = true;
            let inner = Arc::clone(&self.inner);
            let started = std::thread::Builder::new()
                .name("guard".into())
                .spawn(move || {
                    let _running = Running(&inner.check);
                    inner.rebuild();
                });
            if started.is_err() {
                locked(&self.inner.check).running = false;
            }
        }
        current
    }

    /// The snapshot a write is judged by: the current one when it is up to date, else one
    /// built now (an update or a patch is never written through while it isn't seen).
    fn fresh(&self) -> Arc<Snapshot> {
        if self.stale() {
            self.inner.rebuild()
        } else {
            Arc::clone(&locked(&self.inner.current).snapshot)
        }
    }

    /// The cache for the current snapshot, emptied when the snapshot is newer.
    fn cache(&self) -> MutexGuard<'_, Cache> {
        let generation = locked(&self.inner.current).generation;
        let mut cache = locked(&self.inner.cache);
        if cache.generation != generation {
            *cache = Cache {
                generation,
                ..Cache::default()
            };
        }
        cache
    }

    /// The files `target` stands on, read once per snapshot.
    pub fn files(&self, target: Target) -> Arc<BTreeSet<String>> {
        let key = target.key();
        if let Some(found) = self.cache().pages.get(&key) {
            return Arc::clone(found);
        }
        let found = Arc::new(files(&self.inner.root, target));
        self.cache().pages.insert(key, Arc::clone(&found));
        found
    }

    /// The files of the UI pages that call each API controller, read once per snapshot.
    fn callers(&self) -> Arc<HashMap<String, BTreeSet<String>>> {
        if let Some(found) = &self.cache().callers {
            return Arc::clone(found);
        }
        let found = Arc::new(super::pages::api_callers(&self.inner.root));
        self.cache().callers = Some(Arc::clone(&found));
        found
    }

    /// The refusal for a write through `target`'s page: the message when it is read-only. An
    /// API controller is read-only too when a UI page that calls it is (its form changed).
    pub fn refusal(&self, target: Target) -> Option<String> {
        let snapshot = self.fresh();
        if snapshot.changed.is_empty() {
            return None;
        }
        let guarded = snapshot.guarded(&self.files(target))
            || (matches!(target, Target::Api { .. })
                && self
                    .callers()
                    .get(&target.key())
                    .is_some_and(|pages| snapshot.guarded(pages)));
        guarded.then(|| message(&snapshot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::manifest::Manifest;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    fn tree() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/guard/root")
    }

    /// The test tree copied, so a test may change it.
    fn copy() -> tempfile::TempDir {
        fn walk(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for entry in std::fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let target = to.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    walk(&entry.path(), &target);
                } else {
                    std::fs::copy(entry.path(), &target).unwrap();
                }
            }
        }
        let dir = tempfile::tempdir().unwrap();
        walk(&tree(), dir.path());
        dir
    }

    fn leaked(manifests: Vec<Manifest>) -> &'static [Manifest] {
        Box::leak(manifests.into_boxed_slice())
    }

    const SETTINGS: &str = "opnsense/mvc/app/controllers/OPNsense/Cron/Api/SettingsController.php";

    #[test]
    fn nothing_changed_against_its_own_manifest() {
        let root = copy();
        let manifests = leaked(vec![record(root.path(), "26.7.10p1")]);
        let snapshot = compute(
            root.path(),
            &root.path().join("opnsense/version/core"),
            manifests,
        );
        assert!(snapshot.changed.is_empty(), "{:?}", snapshot.changed);
        assert_eq!(snapshot.installed, "26.7.10p1");
        assert_eq!(snapshot.verified, vec!["26.7.10p1".to_string()]);
    }

    #[test]
    fn a_changed_file_is_changed() {
        let root = copy();
        let manifests = leaked(vec![record(root.path(), "26.7.10p1")]);
        let path = root.path().join(SETTINGS);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{text}\n")).unwrap();
        let snapshot = compute(
            root.path(),
            &root.path().join("opnsense/version/core"),
            manifests,
        );
        assert_eq!(snapshot.changed.iter().collect::<Vec<_>>(), vec![SETTINGS]);
    }

    #[test]
    fn a_missing_file_and_a_new_file_are_changed() {
        let root = copy();
        let manifests = leaked(vec![record(root.path(), "26.7.10p1")]);
        let gone = "opnsense/mvc/app/models/OPNsense/Cron/Cron.php";
        let new = "opnsense/mvc/app/controllers/OPNsense/Cron/forms/extra.xml";
        std::fs::remove_file(root.path().join(gone)).unwrap();
        std::fs::write(root.path().join(new), "<form/>\n").unwrap();
        // Not tracked: neither the version file nor a script beside the pages.
        std::fs::write(root.path().join("www/notes.txt"), "x").unwrap();
        let snapshot = compute(
            root.path(),
            &root.path().join("opnsense/version/core"),
            manifests,
        );
        assert_eq!(
            snapshot
                .changed
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec![new, gone]
        );
    }

    #[test]
    fn the_closest_manifest_is_used() {
        let root = copy();
        let near = record(root.path(), "26.7.10p1");
        let mut far = record(root.path(), "26.7.9");
        for sum in far.files.values_mut().take(3) {
            *sum = "0".repeat(64);
        }
        let manifests = leaked(vec![far, near]);
        let snapshot = compute(
            root.path(),
            &root.path().join("opnsense/version/core"),
            manifests,
        );
        assert!(snapshot.changed.is_empty(), "{:?}", snapshot.changed);
        assert_eq!(
            snapshot.verified,
            vec!["26.7.9".to_string(), "26.7.10p1".to_string()]
        );
    }

    #[test]
    fn a_tree_that_cant_be_listed_is_all_changed() {
        let root = copy();
        let manifests = leaked(vec![record(root.path(), "26.7.10p1")]);
        std::fs::remove_dir_all(root.path().join("opnsense/mvc/app/views")).unwrap();
        let snapshot = compute(
            root.path(),
            &root.path().join("opnsense/version/core"),
            manifests,
        );
        assert_eq!(
            snapshot
                .changed
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec![
                "opnsense/mvc/app/views/OPNsense/Cron/index.volt",
                "opnsense/mvc/app/views/OPNsense/IDS/index.volt",
            ]
        );
    }

    #[test]
    fn an_unreadable_file_is_changed() {
        use std::os::unix::fs::PermissionsExt;
        let root = copy();
        let manifests = leaked(vec![record(root.path(), "26.7.10p1")]);
        let path = root.path().join(SETTINGS);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads it anyway: nothing to test there.
        if std::fs::read(&path).is_ok() {
            return;
        }
        let snapshot = compute(
            root.path(),
            &root.path().join("opnsense/version/core"),
            manifests,
        );
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(snapshot.changed.iter().collect::<Vec<_>>(), vec![SETTINGS]);
    }

    #[test]
    fn an_update_is_noticed_without_a_restart() {
        let root = copy();
        let version = root.path().join("opnsense/version/core");
        let manifests = leaked(vec![record(root.path(), "26.7.10p1")]);
        let guard = Guard::new(root.path().to_path_buf(), version.clone(), manifests)
            .with_interval(Duration::ZERO);
        assert!(guard.snapshot().changed.is_empty());
        let path = root.path().join(SETTINGS);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{text}\n")).unwrap();
        std::fs::write(&version, "{\n    \"product_version\": \"26.7.11\"\n}\n").unwrap();
        // The re-hash runs aside: the first ask still answers at once, with what it had.
        let first = guard.snapshot();
        assert_eq!(first.installed, "26.7.10p1");
        let mut later = guard.snapshot();
        for _ in 0..200 {
            if later.installed == "26.7.11" {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
            later = guard.snapshot();
        }
        assert_eq!(later.installed, "26.7.11");
        assert_eq!(later.changed.iter().collect::<Vec<_>>(), vec![SETTINGS]);
    }

    fn settings() -> Target<'static> {
        Target::Api {
            namespace: "Cron",
            controller: "SettingsController",
        }
    }

    fn ids() -> Target<'static> {
        Target::Api {
            namespace: "Ids",
            controller: "SettingsController",
        }
    }

    fn touched(root: &Path, path: &str) {
        let path = root.join(path);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{text}\n")).unwrap();
    }

    #[test]
    fn a_changed_field_type_guards_its_models_pages() {
        let root = copy();
        let manifests = leaked(vec![record(root.path(), "26.7.10p1")]);
        touched(
            root.path(),
            "opnsense/mvc/app/models/OPNsense/Cron/FieldTypes/CommandField.php",
        );
        let guard = Guard::new(
            root.path().to_path_buf(),
            root.path().join("opnsense/version/core"),
            manifests,
        );
        assert!(guard.refusal(settings()).is_some());
        assert!(guard.refusal(ids()).is_none());
    }

    #[test]
    fn an_api_controller_is_guarded_when_a_page_calling_it_changed() {
        let root = copy();
        let manifests = leaked(vec![record(root.path(), "26.7.10p1")]);
        touched(
            root.path(),
            "opnsense/mvc/app/controllers/OPNsense/Cron/forms/dialogEdit.xml",
        );
        let guard = Guard::new(
            root.path().to_path_buf(),
            root.path().join("opnsense/version/core"),
            manifests,
        );
        assert!(guard.refusal(settings()).is_some());
        assert!(guard.refusal(ids()).is_none());
    }

    #[test]
    fn a_write_after_an_update_sees_it_at_once() {
        let root = copy();
        let version = root.path().join("opnsense/version/core");
        let manifests = leaked(vec![record(root.path(), "26.7.10p1")]);
        let guard = Guard::new(root.path().to_path_buf(), version.clone(), manifests);
        assert!(guard.refusal(settings()).is_none());
        touched(root.path(), SETTINGS);
        std::fs::write(&version, "{\n    \"product_version\": \"26.7.11\"\n}\n").unwrap();
        // No waiting for the 10 s check: a write looks for itself.
        assert!(guard.refusal(settings()).is_some());
    }

    #[test]
    fn a_patch_without_an_update_is_caught_for_writes_once_the_snapshot_is_old() {
        let root = copy();
        let manifests = leaked(vec![record(root.path(), "26.7.10p1")]);
        let guard = Guard::new(
            root.path().to_path_buf(),
            root.path().join("opnsense/version/core"),
            manifests,
        )
        .with_max_age(Duration::ZERO);
        assert!(guard.refusal(settings()).is_none());
        // opnsense-patch: the file changes, the version file doesn't.
        touched(root.path(), SETTINGS);
        assert!(guard.refusal(settings()).is_some());
    }

    #[test]
    fn a_plugins_files_arent_changes() {
        let root = copy();
        let manifests = leaked(vec![record(root.path(), "26.7.10p1")]);
        let plugin = root
            .path()
            .join("opnsense/mvc/app/controllers/OPNsense/Zerotier/Api");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(plugin.join("NetworkController.php"), "<?php\n").unwrap();
        let views = root.path().join("opnsense/mvc/app/views/OPNsense/Zerotier");
        std::fs::create_dir_all(&views).unwrap();
        std::fs::write(views.join("index.volt"), "x\n").unwrap();
        let snapshot = compute(
            root.path(),
            &root.path().join("opnsense/version/core"),
            manifests,
        );
        assert!(snapshot.changed.is_empty(), "{:?}", snapshot.changed);
    }

    #[test]
    fn the_message_names_the_versions() {
        let snapshot = Snapshot {
            installed: "26.7.11".into(),
            verified: vec!["26.7.10p1".into(), "26.7.10p2".into()],
            changed: Default::default(),
        };
        assert_eq!(
            message(&snapshot),
            format!(
                "This page changed in OPNsense 26.7.11 since ferrowall {} was verified against OPNsense 26.7.10p1, 26.7.10p2. It is read-only in ferrowall: make the change in the OPNsense GUI.",
                env!("CARGO_PKG_VERSION")
            )
        );
    }
}
