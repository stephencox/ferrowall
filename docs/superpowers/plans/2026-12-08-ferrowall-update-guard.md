# ferrowall update guard: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** ferrowall keeps working on an OPNsense it wasn't verified against, without writing
anything through a page whose OPNsense side has changed. Each release records checksums of the
OPNsense files it was verified with. A page whose controller, model, form or view no longer
matches is read-only in ferrowall: its config writes are refused, and it carries a banner
linking to the same page in the PHP GUI. Pages whose files match keep working. This is
roadmap item 13, the update guard.

The menu areas are done (System through Lobby, 2026-12-08 at rebuild 99e1506), so ferrowall
is about to meet OPNsense releases it wasn't built against. Item 14 (cut-over and release
tracking) relies on this guard.

**Architecture:**
- **A manifest per verified version.**
  - `crates/ferrowall-api/guard/<version>.json` is embedded at build time (`include_str!`).
    It maps each tracked file, by its path under `/usr/local`, to its SHA-256.
  - It is recorded from a stock box by `tools/guard/record.sh`. The first is 26.7.10, from the
    throwaway's golden image.
  - **Tracked:** `opnsense/mvc/app/controllers/**` (`*.php`, `*.xml`: controllers and forms),
    `opnsense/mvc/app/models/**` (`*.php`, `*.xml`), `opnsense/mvc/app/views/**/*.volt`, and
    `www/*.php` (the legacy pages).
  - **Not tracked:** the framework and libraries (`opnsense/mvc/app/library`,
    `/usr/local/etc/inc`) and scripts. The spec names controller, model and form only; views
    are added because the UI twins render them.
- **Checksums decide, not the version string.**
  - The server hashes the installed tracked files and compares them with the closest
    manifest: the one whose checksums match the most files.
  - A file is changed when its checksum differs, or when it is in the manifest and gone, or on
    disk and not in the manifest.
  - On a verified version with nothing patched, nothing is changed. A local
    `opnsense-patch` on a verified version is caught as well.
  - The installed version (`product_version`) and the verified ones only word the banner.
- **A page's files, read from the installed files.** `crate::guard` maps a request to the
  files it stands on:
  - **API** `/api/<module>/<controller>/…` stands on its controller,
    `controllers/OPNsense/<Module>/Api/<Controller>Controller.php`. The module directory is
    matched without regard to case, as the router does (`IDS`). It also stands on every model
    the controller names: each `OPNsense\<X>\<Y>` in its text for which
    `models/OPNsense/<X>/<Y>.php` or `.xml` exists, both files.
  - **UI** `/ui/<module>[/<controller>[/<action>]]` stands on:
    - its UI controller (`controllers/OPNsense/<Module>/<Controller>Controller.php`,
      `Index` when none is given);
    - the forms it loads (`getForm("<name>")` → `controllers/OPNsense/<Module>/forms/<name>.xml`);
    - the views it picks (`pick('OPNsense/<M>/<v>')` → `views/OPNsense/<M>/<v>.volt`);
    - the API controllers those views call (each `/api/<m>/<c>/` in them), and their files.
  - **Legacy** `/<name>.php` stands on `www/<name>.php`.
- **Read-only means what OPNsense's `user-config-readonly` means.** Config writes are refused
  at the four places ferrowall already refuses a read-only user:
  - `ModelController`'s `save()` and `save_config()`;
  - `throw_read_only()`, which every explicit caller already uses;
  - the legacy pages' save (`www/legacy.rs`).

  Reads, searches posted as POST, service actions and configd runs keep working. This applies
  to root too.

**Tech Stack:** As the area plans. `sha2` is already a dependency; no new crates and no npm
packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`, "Keeping up with
OPNsense releases", "Version mismatch (decided)". Roadmap item 13 of
`docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`.

## Global Constraints

- **The area plans' Global Constraints apply.** In particular:
  - no lint bypass of any kind, no `unsafe`;
  - commits as Stephen with the Claude trailer;
  - `sh tools/ci-local.sh` before every push.
- **CI.** GitHub Actions is stopped by the account's billing since 2026-12-08. Each task's
  check is `tools/ci-local.sh`; `gh run list` is recorded but not awaited.
- **The throwaway only, reset after.** The manifest is recorded from a freshly reset
  golden image, before anything is seeded or deployed. Task 5 changes one tracked file on the
  throwaway and resets it after. Before using it, check `docker ps` for a running
  `opn-scratch`, which is `scratch.sh`'s own container.
- **ferrowall's own copy, English.** The guard's texts aren't stock msgids and aren't
  translated. These are the exact texts:
  - **API refusal** (a `Failure::User`, so the UI's stock error dialog shows it):
    - title `ferrowall`;
    - message `This page changed in OPNsense {installed} since ferrowall {ferrowall} was
      verified against OPNsense {verified}. It is read-only in ferrowall: make the change in
      the OPNsense GUI.`
  - **Legacy refusal:** the same message as the page's input error.
  - **Banner:** the same message. Its link reads `Open this page in the OPNsense GUI`.
  - `{verified}` is the verified versions joined by `, `. `{ferrowall}` is
    `CARGO_PKG_VERSION`.

## Review Focus

1. **Files that come and go.** A model removed in the new release, a new form added, or a
   controller renamed: a page standing on a missing or unlisted file is read-only, never
   writable by accident. Pinned in Task 2 by "a missing file and a new file are changed".
2. **Case in module directories.** The `IDS` module answers `/api/ids/…`, and
   `/ui/ids/policy` finds its files under `OPNsense/IDS`. Pinned in Task 2 by "module
   directories are matched in any case".
3. **An update while ferrowall runs.**
   - The version file changes: the next request after the check interval re-hashes.
   - Requests during the re-hash use the last result and never wait on the hashing.

   Pinned in Task 2 by "an update is noticed without a restart".
4. **The guard itself failing.** An unreadable file counts as changed, and so does a
   tracked tree that can't be listed (all of its files). The guard fails closed for writes and
   never fails a read. Pinned in Task 2 by "an unreadable file is changed".
5. **Read-only isn't broken.**
   - On a guarded controller a POST search, a GET and a service action still answer.
   - `set`, `add`, `del`, `save_config` and a legacy save are refused with the guard's
     message.
   - Root is refused too.

   Pinned in Task 3 by "a guarded page reads but doesn't write".

---

### Task 1: The verified manifest and its recorder

**Files:**
- Create `tools/guard/record.sh` (+ `tools/guard/record.mjs`, which formats the JSON).
- Create `crates/ferrowall-api/guard/26.7.10.json`.
- Create `crates/ferrowall-api/src/guard/manifest.rs`, with `src/guard/mod.rs` declaring it.
- Modify `lib.rs` (`mod guard;`) and `tools/release/README.md` (step "Record the manifest").

**Interfaces:**
- Produces:
  - `pub struct Manifest { pub version: String, pub files: BTreeMap<String, String> }`. Paths
    are under `/usr/local` (`opnsense/mvc/app/...`, `www/<name>.php`); values are hex
    SHA-256.
  - `pub fn verified() -> &'static [Manifest]`: every embedded manifest, parsed once.
  - `pub const TRACKED: &[(&str, &[&str], bool)]`: each tree, its extensions, and whether to
    recurse. These are `opnsense/mvc/app/controllers` (php, xml, recursive),
    `opnsense/mvc/app/models` (php, xml, recursive), `opnsense/mvc/app/views` (volt,
    recursive) and `www` (php, top level only).
  - The file format is `{"version": "26.7.10", "files": {"<path>": "<sha256>", …}}`, keys
    sorted.

- [ ] **Step 1: Write the failing tests** (in `manifest.rs`):
  - "the embedded manifests parse": `verified()` is non-empty. 26.7.10's has
    `opnsense/mvc/app/controllers/OPNsense/Cron/Api/SettingsController.php`,
    `opnsense/mvc/app/models/OPNsense/Cron/Cron.xml` and `www/system_general.php`. Every
    value is 64 hex characters.
  - "the manifest holds only tracked files": every path falls under one of `TRACKED`'s trees
    with one of its extensions, and no `www/` path has a further `/`.
- [ ] **Step 2: Run them.** `cargo test --offline -p ferrowall-api guard::manifest`.
  Expected: FAIL (no manifest).
- [ ] **Step 3: Record and implement.**
  1. `scratch.sh reset`, check MemAvailable ≥ 6 GiB, then `scratch.sh start`.
  2. Run `sh tools/guard/record.sh --ssh-port 10122 26.7.10`. Over SSH it runs `cd
     /usr/local && find <TRACKED trees> -type f … | sort | xargs sha256 -r`, and
     `record.mjs` writes the JSON.
  3. `scratch.sh reset`.
  4. Implement `verified()` over `include_str!` of each file in `guard/`.
- [ ] **Step 4: Run them.** Expected: PASS; `cargo clippy` clean.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Guard: the verified checksums of OPNsense 26.7.10 and
  their recorder".

### Task 2: What changed, and what each page stands on

**Files:**
- Create `crates/ferrowall-api/src/guard/state.rs` (hashing, closest manifest, the changed
  set, the refresh) and `crates/ferrowall-api/src/guard/pages.rs` (a request's files).
- Test data: create a small installed tree `crates/ferrowall-api/testdata/guard/root/`
  (`opnsense/mvc/app/controllers/OPNsense/{Cron,IDS}/…`, `models/OPNsense/{Cron,IDS}/…`,
  `views/OPNsense/Cron/index.volt`, `www/system_general.php`) and a test manifest built from
  it in the test.
- Modify `lib.rs`: `AppState::guard`, a `guard::Guard` built from `opnsense_root`
  (`/usr/local`; the lab's points at the test tree) and `version_file`.

**Interfaces:**
- Produces:
  - `pub struct Snapshot { pub installed: String, pub verified: Vec<String>, pub changed:
    BTreeSet<String> }`.
  - `impl Guard { pub fn new(root: PathBuf, version_file: PathBuf, manifests: &'static
    [Manifest]) -> Guard; pub fn snapshot(&self) -> Arc<Snapshot>; }`.
    - `snapshot()` never blocks.
    - It re-hashes on a blocking task when the version file's length or mtime has changed,
      checked at most every 10 s, and hands out the last snapshot meanwhile.
    - The first snapshot is built at startup.
  - `pub enum Target<'a> { Api { namespace: &'a str, controller: &'a str }, Ui(&'a str),
    Legacy(&'a str) }`.
  - `pub fn files(root: &Path, target: Target) -> BTreeSet<String>`, by the Architecture's
    rules, cached per target until the next snapshot.
  - `impl Snapshot { pub fn guarded(&self, files: &BTreeSet<String>) -> bool }`: whether any
    file is changed.
  - `pub fn message(snapshot: &Snapshot) -> String`: the Global Constraints' text.

- [ ] **Step 1: Write the failing tests:**
  - "nothing changed against its own manifest": the test tree against a manifest of itself
    gives an empty `changed`.
  - "a changed file is changed": one byte appended to `Cron/Api/SettingsController.php`
    gives exactly that path.
  - "a missing file and a new file are changed": `models/OPNsense/Cron/Cron.php` removed,
    and a new `controllers/OPNsense/Cron/forms/extra.xml` added. Both are in `changed`.
  - "the closest manifest is used": manifests A (the tree as it is) and B (three files
    different) give the comparison with A, `verified` lists both, and `changed` is empty.
  - "an API controller stands on itself and the models it names": `Target::Api { "Cron",
    "SettingsController" }` gives the controller and `Cron.php` plus `Cron.xml`, through
    `OPNsense\Cron\Cron` in its text.
  - "a UI page stands on its controller, forms, views and their API":
    `Target::Ui("/ui/cron")` gives `IndexController.php`, `forms/dialogEdit.xml`,
    `views/OPNsense/Cron/index.volt`, and the API controller and models the view calls
    (`/api/cron/settings/`).
  - "module directories are matched in any case": `Target::Api { "Ids", "SettingsController"
    }` and `Target::Ui("/ui/ids")` find their files under `OPNsense/IDS`.
  - "a legacy page stands on its script": `Target::Legacy("system_general")` gives
    `www/system_general.php`.
  - "an unreadable file is changed": a tracked file with mode 000 is in `changed`. Skip
    the check when running as root.
  - "an update is noticed without a restart": change the version file and a tracked file,
    then advance past the interval. The next `snapshot()` still answers the old one at once,
    and a later one has the change.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.** Hash with `sha2::Sha256` on `tokio::task::spawn_blocking`. Read
  each file's references with the regexes the Architecture names, from the installed file.
- [ ] **Step 4: Run them.** Expected: PASS; clippy clean.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Guard: what changed since the verified version, and what
  each page stands on".

### Task 3: Guarded pages are read-only

**Files:**
- Modify `crates/ferrowall-api/src/base/api_mutable_model_controller_base.rs` (`save()`,
  `save_config()`, `throw_read_only()`), `crates/ferrowall-api/src/www/legacy.rs` (the save's
  refusal) and `crates/ferrowall-api/src/shell.rs` (the facts' `guard`).
- Test: `crates/ferrowall-api/tests/http/guard.rs`. Its lab's tree is the Task 2 test tree
  with one file changed.

**Interfaces:**
- Consumes: Task 2's `Guard::snapshot`, `files`, `Target`, `guarded`, `message`.
- Produces:
  - `pub(crate) fn refusal(state: &AppState, target: Target) -> Option<String>`: the message
    when guarded, else `None`. It is checked before the read-only user's check in each of
    the four places.
  - The shell's facts gain `"guard": {"installed": "…", "verified": ["…"], "readonly":
    ["/ui/cron", "/system_general.php", …], "message": "…"}`. `readonly` is every menu URL
    (path only) and every legacy page whose target is guarded.

- [ ] **Step 1: Write the failing tests** (`tests/http/guard.rs`, Cron's API changed in the
  lab tree):
  - "a guarded page reads but doesn't write". As root:
    - `GET /api/cron/settings/get`, `POST /api/cron/settings/search_jobs` and `POST
      /api/cron/service/reconfigure` answer as before.
    - `POST /api/cron/settings/set` and `POST /api/cron/settings/add_job` answer stock's
      UserException shape with the guard's title and message, and `config.xml` is unchanged.
  - "an unchanged page writes": `POST /api/core/tunables/set_item/<uuid>` saves.
  - "a guarded legacy page refuses its save": with `www/system_general.php` changed, a POST
    of the General page answers `{"result": "failed", "input_errors": ["<message>"]}`, and
    nothing is written or run.
  - "the shell names the read-only pages": the facts' `guard.readonly` contains `/ui/cron`
    and not `/ui/core/tunables`; `installed` and `verified` are as given.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.** In each place, `refusal(state, Target::Api { namespace:
  &call.route.namespace, controller: &call.route.controller })` comes first, or
  `Target::Legacy(page)` for legacy. The legacy refusal answers `input_errors`.
- [ ] **Step 4: Run them.** Expected: PASS. All earlier http tests still pass: their lab's
  manifest matches its tree.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Guard: changed pages are read-only".

### Task 4: The banner

**Files:**
- Create `ui/src/shell/GuardBanner.tsx` (+ test).
- Modify `ui/src/shell/Shell.tsx` (the banner above the page, beside `StatusBanner`) and
  `ui/src/shell/types.ts` (`ShellFacts.guard`).

**Interfaces:**
- Consumes: Task 3's facts; `phpGuiUrl(here, facts)` (`ui/src/navigation`).
- Produces: `export function GuardBanner({ facts, path }: { facts: ShellFacts; path: string
  })`.

- [ ] **Step 1: Write the failing tests** (`GuardBanner.test.tsx`):
  - "a read-only page says so and links to the PHP GUI": `path` `/ui/cron` with it in
    `readonly`. A warning alert shows the facts' message, with a link `Open this page in the
    OPNsense GUI` to `phpGuiUrl` of `/ui/cron`, opening in a new tab with `rel="noopener
    noreferrer"`.
  - "other pages show nothing": `/ui/core/tunables` gives nothing.
  - "a page's query and fragment don't matter": `/ui/cron#jobs` and
    `/system_general.php?x=1` match their paths.
  - `Shell.test.tsx` "the guard banner sits above the page": with the shell's facts giving
    `/ui/cron` read-only, visiting it shows the banner above the page's content.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them.** Expected: PASS; lint and typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Guard: the read-only banner".

### Task 5: On the box

**Files:**
- Modify `README.md` (Status: the update guard) and `tools/release/README.md` (recording a
  manifest per verified version; what the guard does on an unverified box).

- [ ] **Step 1: On the throwaway**, from a reset golden state with ferrowall deployed:
  1. Append a comment line to `/usr/local/opnsense/mvc/app/controllers/OPNsense/Cron/Api/SettingsController.php`
     on the box (the stock GUI is unaffected by a comment).
  2. Bump nothing else, and restart ferrowall.

  Expected:
  - ferrowall's `/ui/cron` shows the banner, linking to the PHP GUI's `/ui/cron`.
  - Saving a cron job is refused with the guard's message, and `config.xml` is unchanged.
  - `/ui/core/tunables` saves normally (put it back after).
  - Without a restart, removing the comment clears the banner within 10 s of the version
    file being touched (`touch /usr/local/opnsense/version/core`).
- [ ] **Step 2: Run `scratch.sh reset`**, then `sh tools/ci-local.sh`. Expected: every job ok.
- [ ] **Step 3: Commit.** Message: "Guard: checked on the box", with the results. Push.
