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
    /// Whether a page standing on `files` is read-only.
    pub fn guarded(&self, files: &BTreeSet<String>) -> bool {
        files.iter().any(|file| self.changed.contains(file))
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

/// The installed core's `product_version`, or nothing.
fn installed(version_file: &Path) -> String {
    std::fs::read_to_string(version_file)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value.get("product_version")?.as_str().map(String::from))
        .unwrap_or_default()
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
            for path in sums.files.keys() {
                if !manifest.files.contains_key(path) {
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

type Stamp = Option<(u64, Option<SystemTime>)>;

fn stamp(version_file: &Path) -> Stamp {
    std::fs::metadata(version_file)
        .ok()
        .map(|meta| (meta.len(), meta.modified().ok()))
}

struct Check {
    at: Instant,
    stamp: Stamp,
    running: bool,
    interval: Duration,
}

struct Inner {
    root: PathBuf,
    version_file: PathBuf,
    manifests: &'static [Manifest],
    current: Mutex<Arc<Snapshot>>,
    check: Mutex<Check>,
    /// Each target's files, read for the current snapshot.
    pages: Mutex<HashMap<String, Arc<BTreeSet<String>>>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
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
            .field("snapshot", &*locked(&self.inner.current))
            .finish_non_exhaustive()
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
                current: Mutex::new(Arc::new(first)),
                check: Mutex::new(Check {
                    at: Instant::now(),
                    stamp,
                    running: false,
                    interval: INTERVAL,
                }),
                pages: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// The same guard, looking for an update every `interval` instead of every 10 s.
    pub fn with_interval(self, interval: Duration) -> Guard {
        locked(&self.inner.check).interval = interval;
        self
    }

    /// The current snapshot, at once. When the version file has changed since it was
    /// built, a new one is built aside and answers later asks.
    pub fn snapshot(&self) -> Arc<Snapshot> {
        let current = Arc::clone(&locked(&self.inner.current));
        let mut check = locked(&self.inner.check);
        if !check.running && check.at.elapsed() >= check.interval {
            check.at = Instant::now();
            let now = stamp(&self.inner.version_file);
            if now != check.stamp {
                check.stamp = now;
                check.running = true;
                let inner = Arc::clone(&self.inner);
                std::thread::spawn(move || {
                    let next = compute(&inner.root, &inner.version_file, inner.manifests);
                    *locked(&inner.current) = Arc::new(next);
                    locked(&inner.pages).clear();
                    locked(&inner.check).running = false;
                });
            }
        }
        current
    }

    /// The files `target` stands on, read once per snapshot.
    pub fn files(&self, target: Target) -> Arc<BTreeSet<String>> {
        let key = target.key();
        if let Some(found) = locked(&self.inner.pages).get(&key) {
            return Arc::clone(found);
        }
        let found = Arc::new(files(&self.inner.root, target));
        locked(&self.inner.pages).insert(key, Arc::clone(&found));
        found
    }

    /// The refusal for a write through `target`'s page: the message when it is read-only.
    pub fn refusal(&self, target: Target) -> Option<String> {
        let snapshot = self.snapshot();
        if snapshot.changed.is_empty() {
            return None;
        }
        snapshot
            .guarded(&self.files(target))
            .then(|| message(&snapshot))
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

    /// A manifest of `root` as it is now, as the recorder would make it.
    fn manifest_of(root: &Path, version: &str) -> Manifest {
        Manifest {
            version: version.into(),
            files: sums(root)
                .files
                .into_iter()
                .map(|(path, sum)| (path, sum.unwrap()))
                .collect(),
        }
    }

    fn leaked(manifests: Vec<Manifest>) -> &'static [Manifest] {
        Box::leak(manifests.into_boxed_slice())
    }

    const SETTINGS: &str = "opnsense/mvc/app/controllers/OPNsense/Cron/Api/SettingsController.php";

    #[test]
    fn nothing_changed_against_its_own_manifest() {
        let root = copy();
        let manifests = leaked(vec![manifest_of(root.path(), "26.7.10p1")]);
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
        let manifests = leaked(vec![manifest_of(root.path(), "26.7.10p1")]);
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
        let manifests = leaked(vec![manifest_of(root.path(), "26.7.10p1")]);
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
        let near = manifest_of(root.path(), "26.7.10p1");
        let mut far = manifest_of(root.path(), "26.7.9");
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
        let manifests = leaked(vec![manifest_of(root.path(), "26.7.10p1")]);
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
        let manifests = leaked(vec![manifest_of(root.path(), "26.7.10p1")]);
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
        let manifests = leaked(vec![manifest_of(root.path(), "26.7.10p1")]);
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
