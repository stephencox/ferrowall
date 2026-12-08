# ferrowall System, part 1: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 28 of the System menu's 44 pages work in ferrowall as in the stock GUI, with the
same API answers and the same writes to `config.xml`. The pages:
- Settings: Cron, Tunables, Logging, General, Administration, Miscellaneous;
- High Availability: Settings and Status;
- Snapshots;
- the eight Log Files (Audit, Backend, Boot, General, Web GUI, Firmware, Gateways, Routing);
- Diagnostics: Services, Activity and Statistics, and Routes: Status;
- Firmware: Status, Settings, Changelog, Updates, Plugins and Packages, and the Reporter.

Part 2 (the next plan) takes the rest:
- Access: Users, Groups, Privileges, Servers and Tester, which need LDAP and RADIUS in Rust;
- Trust;
- Gateways and Routes: Configuration;
- Configuration: Backups, Defaults, History and Wizard.

**Architecture:**
- **Every API controller has its Rust twin** at `crates/ferrowall-api/src/<module>/<name>.rs`
  (STYLE.md). Each module gives its routes as `pub fn routes(api: &mut Endpoints)`, and
  `lib.rs`'s `endpoints()` calls each module's.
- **Every page has its UI twin.**
  - A Volt view `views/OPNsense/<Module>/<name>.volt` becomes
    `ui/src/views/<module>/<name>.tsx`.
  - A legacy page `www/<page>.php` becomes `ui/src/www/<page>.tsx`.
  - Each is registered in `ui/src/pages.ts` under its menu URL.
- **Legacy pages read and save through `/ferrowall/www/<page>`.** The stock pages render on
  the server, so ferrowall gives each page's data its own endpoint:
  - `GET` gives the page's `$pconfig` and the lists it draws;
  - `POST` takes the stock form's field names and answers
    `{"result":"saved","savemsg":…}` or `{"result":"failed","input_errors":[…]}`.
  - Each request passes the page's own access check (`authgui.inc`'s `page_access`) and,
    for a `POST`, `csrf.inc`'s check.
  - The Rust twin is `crates/ferrowall-api/src/www/<page>.rs`.
- **Saves reach the system only through OPNsense's own entry points** (spec, "Where the line
  is"):
  - configd actions, through `Configd`;
  - `pluginctl -c <hook>`, run as the program itself without a shell (the spec allows
    `pluginctl`): `dns_reload` (`system_resolver_configure`), `dns`, `dhcp`,
    `networking_reload`;
  - for the five PHP functions with no entry point (`system_timezone_configure`,
    `system_hostname_configure`, `system_kernel_configure`, `system_powerd_configure`,
    `system_login_configure`), one small named helper, `ferrowall-configure.php`, which the
    port installs with the configd action `ferrowall configure <step>`. Rust still only
    talks to configd.
  - `PORT.md` lists the helper and the upstream request that would retire it.

**Tech Stack:** As the UI shell plan: Rust (`cargo --offline`), React and MUI with TypeScript
in `ui/`, and the parity tool. No new crates or npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 5 of
`docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`, split in two because System is
the largest area (44 pages).

## Global Constraints

- Everything in the earlier plans' Global Constraints applies:
  - no `unsafe`, `#[allow]`, `eslint-disable` or `ts-ignore`;
  - the commit author and trailer, pushes as `stephencox`;
  - the reference VM is not written to;
  - recordings are made only on the throwaway VM;
  - no downloads without asking.
- **The PHP is the authority.**
  - Each task names the PHP controller, Volt view, legacy page and JS it twins. Read them
    in the throwaway VM's 26.7 tree.
  - The `reference` branch (`crates/opn-api/src/areas/system/`) may be read for how a
    problem was solved before. Nothing is copied without being re-read against the PHP and
    restyled to STYLE.md.
- **Never made-up data.** A configd failure is an error answer, as PHP gives it. Live values
  (uptime, counters, logs) appear only in tests' recordings.
- **Destructive firmware and system actions** (update, upgrade, reinstall, reboot, halt, the
  ZFS snapshot activate) run only on the throwaway VM, which can then be reset (spec,
  Constraints).
- **Every page is compared with the stock GUI** by `bin/parity.mjs --only <url>` on the
  throwaway, and every API call it makes by a set in `tools/parity/sets/system.json`, before
  its task's commit (spec, How the rebuild works). The page's commit message gives the run's
  result.
- **Stephen reads the legacy save path (Task 8) and the helper (Task 1) before cut-over.** Per
  his standing instruction, that goes on the read-later list, not a stop.

## Review Focus

1. **A legacy save with invalid input.** It changes nothing: no write to `config.xml`, no
   backend call. It answers PHP's messages in PHP's order. Pinned in Task 8
   (`an_invalid_save_writes_nothing_and_runs_nothing`) and in the same test for Tasks 9 and
   10.
2. **A legacy save while the PHP GUI saves.** The write takes `Config::lock()` as
   `write_config()` does, and neither side's change is lost. Pinned in Task 8:
   `a_legacy_save_waits_for_the_config_lock`.
3. **A backend step that fails after the write.** configd is down or times out:
   - the saved change stays, as PHP keeps it;
   - the answer names the step that failed, not a 500 with a raw error;
   - later steps still run, as PHP's sequence does.
   Pinned in Task 8: `a_failed_reload_is_reported_after_the_save`.
4. **Firmware while an action runs.** The page is reloaded, or opened in a second tab, while
   an update runs. It re-attaches to the running action (`running`, then `upgradestatus`) as
   the stock page does, and starts nothing new. Pinned in Task 11:
   `the_page_follows_an_action_already_running`.
5. **Log searches with awkward input:** regex characters, quotes, a `;`, a very large limit.
   They reach configd as single escaped arguments, and the limit is PHP's. Pinned in Task 5:
   `search_input_reaches_configd_as_escaped_arguments`.

---

### Task 1: Cron, and the area's plumbing

**Files:**
- Create: `crates/ferrowall-api/src/cron/{mod.rs, settings.rs, service.rs}`
  (`Cron/Api/SettingsController.php`, `ServiceController.php`). `settings.rs` takes over the
  cron routes that `tests/http/controller.rs` defines for itself today; that test then uses
  `ferrowall_api::endpoints()`.
- Modify: `src/lib.rs`. `endpoints()` calls `core::routes`, `cron::routes` and the later
  modules' `routes`.
- Create: `port/files/ferrowall-configure.php` and `port/files/actions_ferrowall.conf`.
  - The helper takes step names from the allowlist `timezone`, `hostname`, `kernel`,
    `powerd` and `login`.
  - It calls the matching `system_*_configure()` with `require_once` of `config.inc`,
    `system.inc` and `util.inc`.
  - Anything else exits 1 with a message.
  - The action is `[configure]`, run as `/usr/local/ferrowall/libexec/ferrowall-configure.php %s`,
    `type:script`, with a message naming the steps.
- Create: `PORT.md`.
  - It lists each helper step, the PHP function it calls, and the page that needs it.
  - It drafts the upstream request (configd actions `system timezone`, `system hostname`,
    `system kernel`, `system powerd`, `system login`) for Stephen to file or not.
- Create: `ui/src/views/cron/index.tsx` (`views/OPNsense/Cron/index.volt`), registered for
  `/ui/cron`.
- Create: `tools/parity/sets/system.json`. It starts with the cron calls of
  `page-loads.json`, `searches.json` and `model-gets.json`, and each later task adds its own.
- Test: `crates/ferrowall-api/tests/http/controller.rs` (now through `endpoints()`),
  `tests/http/cron.rs`, `ui/src/views/cron/index.test.tsx`, and `port/test/configure.sh`. The
  last runs the helper with `php -l` and an unknown step, on the throwaway.

**Interfaces:**
- Produces:
  - `pub fn routes(api: &mut Endpoints)` in every area module.
  - `Configd::configure(&self, steps: &[&str]) -> Result<String, Error>` in `backend.rs`. It
    runs `ferrowall configure <steps…>` with each step escaped, as `configdp` escapes.
  - The page convention for every later task: a page component receives `{ tab }` and
    composes `ModelForm`, `ModelGrid` and `useForm` from the UI shell.

- [ ] **Step 1: Write the failing tests.**
  - `the_cron_controller_answers_like_php_in_sequence` passes through `endpoints()`.
  - `cron_reconfigure_sends_cron_restart`: `service/reconfigure` POST sends `cron restart`
    and answers `{"status":"ok"}`, as `ServiceController::reconfigureAction()` does.
  - `a_registered_job_whose_action_exists_cannot_be_deleted`: `configd lookup`, as
    `delJobAction()`.
  - In the UI, `the_cron_page_lists_jobs_and_applies`: the recorded cron answers, the grid,
    and Apply posting `service/reconfigure`.
  - `configure_escapes_each_step`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.** Then record any missing cron cases with
  `http.sh cron_`.
- [ ] **Step 4: Run every suite** (`cargo test --offline --workspace`, clippy, fmt, the UI's
  lint, typecheck and test, and the parity tool's test and lint). Expected: pass and clean.
- [ ] **Step 5: Check on the throwaway.**
  - Deploy ferrowall with the helper and action file installed (`port/files/` →
    `/usr/local/ferrowall/libexec/` and `/usr/local/opnsense/service/conf/actions.d/`, then
    `service configd restart`).
  - Run `node bin/parity.mjs --only /ui/cron` and the cron calls of `sets/system.json`.
    Expected: the page matches and every call matches.
- [ ] **Step 6: Commit.** Message: "Cron: Settings and Service controllers and the page, as
  Cron's 26.7 controllers; the area's routes and the configure helper". The body gives the
  parity runs.

### Task 2: Logging (Syslog) and the service controller base

**Files:**
- Create: `crates/ferrowall-api/src/base/api_mutable_service_controller_base.rs`
  (`Base/ApiMutableServiceControllerBase.php`: `start`, `stop`, `restart`, `reconfigure`,
  `status`, with `$internalServiceName`, `$internalServiceEnabled`,
  `$internalServiceTemplate` and the `serviceEnabled()` and `reconfigureForceRestart()`
  behaviour).
- Create: `crates/ferrowall-api/src/syslog/{mod.rs, settings.rs, service.rs}`
  (`Syslog/Api/SettingsController.php`, `ServiceController.php`, including `reset` and
  `stats`).
- Create: `ui/src/views/syslog/index.tsx` (`views/OPNsense/Syslog/index.volt`: its tabs, the
  `local` form, the destinations grid and statistics), registered for `/ui/syslog`.
- Extend: `testdata/http/cases.json` with the syslog cases (search, get, add invalid, set,
  toggle, del, service status and stats). Record them with `http.sh syslog_`.
- Test: `tests/http/syslog.rs`, `ui/src/views/syslog/index.test.tsx`

**Interfaces:**
- Produces `MutableServiceController { service: &'static str, enabled: fn(&Document) -> bool, template: Option<&'static str>, model: ModelController }`.
  It has `start(call)`, `stop(call)`, `restart(call)`, `reconfigure(call)` and
  `status(call)`, each answering `Reply` as the base does. Tasks 4 and 6 use it.

- [ ] **Step 1: Write the failing tests:**
  - `the_syslog_controllers_answer_like_php_in_sequence`;
  - `reconfigure_renders_the_template_then_restarts_or_stops_by_enabled`, which checks the
    configd sequence: `template reload OPNsense/Syslog`, then `syslog restart` or `stop`;
  - `status_reports_running_stopped_and_disabled` (the base's three answers);
  - in the UI, `the_logging_page_shows_its_tabs_and_saves`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity on the throwaway:** `/ui/syslog`, and the syslog calls added to
  `sets/system.json`. Expected: match.
- [ ] **Step 6: Commit.** Message: "Logging: the syslog controllers over
  ApiMutableServiceControllerBase, and the page".

### Task 3: Tunables

**Files:**
- Create: `crates/ferrowall-model/src/fields/core/tunable_field.rs`
  (`Core/FieldTypes/TunableField.php`). Area field types live under
  `fields/<module>/`; this is the first.
- Create: `crates/ferrowall-api/src/core/tunables.rs` (`Core/Api/TunablesController.php`:
  `searchItem` with the `sysctl gather` defaults merged as PHP merges them, `getItem`,
  `setItem`, `addItem`, `delItem`, `reset`, `reconfigure`).
- Re-record: `record.sh models`, so `Tunables` joins the loadable core models and its golden
  is written.
- Create: `ui/src/views/core/tunables.tsx` (`views/OPNsense/Core/tunables.volt`), registered
  for `/ui/core/tunables`.
- Test: `crates/ferrowall-model/tests/models.rs` (Tunables now loads),
  `tests/http/tunables.rs`, `ui/src/views/core/tunables.test.tsx`

- [ ] **Step 1: Write the failing tests:**
  - `tunables_matches_php`, the models golden;
  - `the_tunables_controller_answers_like_php_in_sequence`: search with defaults, add, set,
    del, `reset`, and `reconfigure` sending `system sysctl` as the PHP does;
  - `a_default_tunable_is_listed_without_being_stored`;
  - in the UI, `the_tunables_page_lists_defaults_and_stored_values`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/core/tunables`, and its calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Tunables: TunableField, the controller and the page".

### Task 4: High Availability: Settings and Status

**Files:**
- Create: `crates/ferrowall-api/src/core/{hasync.rs, hasync_status.rs}`.
  - `Core/Api/HasyncController.php`: the model's `get` and `set`, and `reconfigure`.
  - `Core/Api/HasyncStatusController.php`: `version`, `services`, `remoteService`, `start`,
    `stop`, `restart` and `restartAll`, through configd's `system ha.exec` and
    `ha.services_cached`, with PHP's parameters.
- Create: `ui/src/views/core/{hasync.tsx, hasync_status.tsx}`, registered for `/ui/core/hasync`
  and `/ui/core/hasync_status`.
- Test: `tests/http/hasync.rs` (the Task 5 recordings of the UI shell plan, and new
  `hasync_status_*` cases), and the UI tests.

- [ ] **Step 1: Write the failing tests:**
  - `hasync_get_and_set_answer_like_php`;
  - `the_status_page_reads_the_remote_through_ha_exec`, against recorded `ha.exec` output.
    The throwaway has no peer, so record PHP's answer to an unreachable peer as well;
  - `restart_all_restarts_each_service_in_order`;
  - in the UI, `the_status_page_shows_the_peers_services`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** both pages, and their calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "High Availability: settings and status, as the Hasync
  controllers".

### Task 5: Log files

**Files:**
- Create: `crates/ferrowall-api/src/diagnostics/{mod.rs, log.rs}`
  (`Diagnostics/Api/LogController.php`).
  - Its `__call` routing: `/api/diagnostics/log/<module>/<scope>[/clear|/export|/live]`.
  - `search` sends `system diag log` with `current`, `rowCount`, `searchPhrase`, `severity`,
    `validFrom` and the module and scope, as `configdpRun` parameters.
  - `clear` sends `system clear log`, `export` answers CSV as PHP does, and `live` streams
    `system diag log_live`.
- Create: `ui/src/views/diagnostics/log.tsx` (`views/OPNsense/Diagnostics/log.volt`). It is
  registered for the eight log URLs, each giving its module and scope from the path.
- Test: `tests/http/log.rs` and `ui/src/views/diagnostics/log.test.tsx`

**Interfaces:**
- Produces the router's support for an action resolved from the remaining path segments
  (`Endpoints::route_prefix(module, controller, handler)`), which `__call` controllers use.

- [ ] **Step 1: Write the failing tests:**
  - `log_search_sends_phps_parameters`, against the recorded configd output for `audit` and
    `system`;
  - `search_input_reaches_configd_as_escaped_arguments`: `'`, `"`, `;`, `$(x)`, `.*[`, and a
    `rowCount` of `999999999`, which PHP passes as given;
  - `clear_needs_post_and_sends_clear_log`;
  - `export_answers_csv_with_phps_header`;
  - `an_unknown_scope_is_what_php_answers`;
  - in the UI, `the_log_page_filters_by_severity_and_text` and
    `each_log_url_reads_its_own_scope`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** the eight log pages, and their calls, with the masks the parity
  tool already has for log lines. Expected: match.
- [ ] **Step 6: Commit.** Message: "Log files: the log controller and page, for the eight
  System logs".

### Task 6: Diagnostics: Services, Activity, Statistics, Routes: Status

**Files:**
- Create: `crates/ferrowall-api/src/core/service.rs` (`Core/Api/ServiceController.php`:
  `search` from `service list`, `start`, `stop` and `restart` with the service id).
- Create: `src/diagnostics/{activity.rs, system.rs, interface.rs}`.
  - `ActivityController::getActivity`.
  - `SystemController`'s `memory`, `systemInformation`, `systemTime`, `systemResources`,
    `systemDisk`, `systemMbuf`, `systemSwap` and `systemTemperature`.
  - `InterfaceController`'s `getRoutes` and `delRoute`. Only these two: the rest belong to
    the Interfaces area plan.
- Create: `ui/src/views/core/service.tsx`, `ui/src/views/diagnostics/{systemactivity.tsx, treeview.tsx, routes.tsx}`,
  registered for their menu URLs.
- Test: `tests/http/diagnostics.rs`, `tests/http/service.rs`, and the UI tests.

- [ ] **Step 1: Write the failing tests:**
  - `service_search_lists_services_as_php`;
  - `service_actions_send_phps_configd_commands`;
  - `activity_answers_like_php`;
  - `each_system_statistic_answers_like_php`, one case per action, against recorded configd
    output;
  - `del_route_needs_post_and_sends_the_route`;
  - in the UI: `the_services_page_starts_and_stops`, `the_statistics_tree_shows_every_section`
    and `the_routes_page_lists_and_deletes`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** the four pages, and their calls. Live counters use the parity
  tool's masks. Expected: match.
- [ ] **Step 6: Commit.** Message: "Diagnostics: services, activity, statistics and the route
  table".

### Task 7: Snapshots

**Files:**
- Create: `crates/ferrowall-api/src/core/snapshots.rs` (`Core/Api/SnapshotsController.php`:
  `isSupported`, `search`, `get`, `set`, `add`, `del` and `activate`, through `zfs snapshot`
  configd actions, with PHP's validation of names).
- Create: `ui/src/views/core/snapshot.tsx` (`views/OPNsense/Core/snapshot.volt`), registered
  for `/ui/core/snapshots`.
- Test: `tests/http/snapshots.rs` and the UI test

- [ ] **Step 1: Write the failing tests:**
  - `snapshots_answer_like_php_when_unsupported`, for the throwaway's UFS disk;
  - `snapshots_answer_like_php_when_supported`, against `zfs snapshot list` output recorded
    in the format the script prints;
  - `a_snapshot_name_php_refuses_is_refused`;
  - `activate_needs_post`;
  - in the UI, `the_page_says_when_snapshots_are_unsupported`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/core/snapshots`, and its calls. Expected: match. The
  throwaway is UFS, so only the unsupported page is compared live. Say so in the commit.
- [ ] **Step 6: Commit.** Message: "Snapshots: the ZFS boot environment controller and page".

### Task 8: Legacy pages, and Settings: General

**Files:**
- Create: `crates/ferrowall-api/src/www/legacy.rs`. It dispatches `/ferrowall/www/<page>`
  (Architecture): the page's access check, the CSRF check on POST, and the page's handler.
  It also holds the save steps every legacy page shares:
  - `write_config()`: `Config::lock()`, the revision with the page's description, and
    `save()`;
  - running the backend steps in order, collecting each step's failure.
- Create: `crates/ferrowall-api/src/www/system_general.rs` (`www/system_general.php`).
  - **GET:** the `$pconfig`, plus the time zones (`system list timezones`), the languages
    (`system list locales`), the themes, the gateways and the interfaces the page draws.
  - **POST:** PHP's validation, in PHP's order and with its messages, then the writes as
    `$config` is written.
  - **Then the backend steps:**
    - stale DNS host routes deleted (`interface route del`);
    - `ferrowall configure timezone hostname`;
    - `pluginctl -c dns_reload`, `pluginctl -c dns`, `pluginctl -c dhcp`;
    - `filter reload`.
- Create: `tools/goldens/legacy.sh` and `tools/goldens/legacy.cases.json`. For each case
  (page, form fields, user), `legacy.sh`:
  1. posts the stock form to the stock page on the throwaway, signed in, with its CSRF
     field;
  2. records the page's error or saved messages from its HTML;
  3. records the changed section of `/conf/config.xml`, through the `no_keys` guard;
  4. puts the config back.
  Output goes to `testdata/legacy/<case>.json`.
- Create: `ui/src/www/system_general.tsx`, registered for `/system_general.php`.
- Test: `tests/http/legacy.rs`, `tests/http/system_general.rs` and the UI test

**Interfaces:**
- Produces, in `www/legacy.rs`:
  - `pub struct Page { pub name: &'static str, pub get: fn(&Visit) -> Result<Value, Error>, pub post: fn(&Visit, &Value) -> Saved }`;
  - `pub enum Saved { Done { message: String, steps: Vec<Step> }, Invalid(Vec<String>) }`;
  - `pub struct Step { pub name: &'static str, pub run: StepKind }`, where `StepKind` is
    `Configd(String)`, `Pluginctl(&'static str)` or `Configure(&'static [&'static str])`.
    `Pluginctl` runs `/usr/local/sbin/pluginctl -c <hook>` with `std::process::Command`, no
    shell, its path configurable for tests (configd has no generic pluginctl action);
  - `fn pages() -> &'static [Page]`, which Tasks 9 to 11 add to.
  - The answer is `{"result":"saved","savemsg":…,"failed_steps":[…]}`, or
    `{"result":"failed","input_errors":[…]}`.

- [ ] **Step 1: Record** the general-settings cases on the throwaway:
  - an unchanged save;
  - a new hostname and domain;
  - DNS servers with and without gateways;
  - the time zone and language;
  - each validation failure the page has (empty or invalid hostname or domain, a bad DNS
    server, a gateway of the wrong family, a duplicate server).
- [ ] **Step 2: Write the failing tests:**
  - `general_settings_saves_write_what_php_writes`, case by case against the recordings;
  - `general_settings_messages_are_phps_in_order`;
  - `an_invalid_save_writes_nothing_and_runs_nothing`;
  - `a_legacy_save_waits_for_the_config_lock`;
  - `a_failed_reload_is_reported_after_the_save`: configd answers an error for
    `dns_reload`; the config is saved, `failed_steps` names it, and the later steps ran;
  - `a_user_without_the_pages_privilege_is_refused` (403 JSON, nothing run);
  - `a_post_without_the_csrf_token_is_refused`;
  - `the_get_lists_what_the_page_draws`;
  - in the UI: `the_general_page_shows_and_saves`, and `the_general_page_shows_phps_messages`.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run every suite.** Expected: pass and clean.
- [ ] **Step 6: Parity:** `/system_general.php` in Chrome on the throwaway. Then the same
  save from each GUI, with `config.xml` compared after each, ignoring `<revision>`. Expected:
  match, and the configs equal.
- [ ] **Step 7: Commit.** Message: "Settings: General, as system_general.php, through
  OPNsense's own entry points and the configure helper". Stephen reads this before cut-over.

### Task 9: Settings: Administration

**Files:**
- Create: `crates/ferrowall-api/src/www/system_advanced_admin.rs`
  (`www/system_advanced_admin.php`).
  - The page's sections: Web GUI, Secure Shell, Console, Shell, Authentication and
    Deployment.
  - The lists it draws: certificates, `openssh query`, `system ssl ciphers`, auth servers,
    consoles and shells.
  - PHP's validation, and the writes.
  - **Then the backend steps:**
    - `filter reload`;
    - `ferrowall configure login`;
    - `pluginctl -c dns_reload`, `pluginctl -c dns`, `pluginctl -c dhcp`;
    - `openssh restart`, detached;
    - `webgui restart 3`, detached and only when PHP's `$restart_webgui` comparison is true.
- Create: `ui/src/www/system_advanced_admin.tsx`. It shows PHP's reload notice when the Web
  GUI restarts.
- Extend: `tools/goldens/legacy.cases.json` and its recordings.
- Test: `tests/http/system_advanced_admin.rs` and the UI test

- [ ] **Step 1: Record** the administration cases. Saving restarts sshd on the throwaway; the
  recorder reconnects, as `http.sh`'s setup does.
- [ ] **Step 2: Write the failing tests:**
  - `administration_saves_write_what_php_writes`;
  - `administration_messages_are_phps_in_order`;
  - `an_invalid_save_writes_nothing_and_runs_nothing`;
  - `the_web_gui_restarts_only_when_php_would`;
  - `ssh_is_restarted_detached`;
  - in the UI, `the_page_warns_before_the_web_gui_restarts`.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run every suite.** Expected: pass and clean.
- [ ] **Step 6: Parity:** as Task 8 Step 6. Expected: match.
- [ ] **Step 7: Commit.** Message: "Settings: Administration, as system_advanced_admin.php".

### Task 10: Settings: Miscellaneous

**Files:**
- Create: `crates/ferrowall-api/src/www/system_advanced_misc.rs`
  (`www/system_advanced_misc.php`).
  - The crypto and thermal modules found in `/boot/kernel`, read by a configd action. If
    26.7 has none, by the helper's `kernel` step's listing mode; say which in the code and
    in PORT.md.
  - Power modes, RAM disks, swap, beep, and PHP's validation.
  - **Then the backend steps:** `pluginctl -c dns_reload`, `cron restart`, and
    `ferrowall configure kernel powerd`.
- Create: `ui/src/www/system_advanced_misc.tsx`.
- Extend: the legacy cases and their recordings.
- Test: `tests/http/system_advanced_misc.rs` and the UI test

- [ ] **Step 1: Record** the miscellaneous cases.
- [ ] **Step 2: Write the failing tests:**
  - `miscellaneous_saves_write_what_php_writes`;
  - `miscellaneous_messages_are_phps_in_order`;
  - `an_invalid_save_writes_nothing_and_runs_nothing`;
  - `the_module_lists_are_what_the_system_has`;
  - the UI test.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run every suite.** Expected: pass and clean.
- [ ] **Step 6: Parity:** as Task 8 Step 6. Expected: match.
- [ ] **Step 7: Commit.** Message: "Settings: Miscellaneous, as system_advanced_misc.php".

### Task 11: Firmware and the Reporter

**Files:**
- Create: `crates/ferrowall-api/src/core/firmware.rs` (`Core/Api/FirmwareController.php`,
  every action).
  - The Firmware model's `get` and `set`, with the repository options beside the model.
  - `info`, `status`, `changelog`, `details`, `license`, `log`, `running`, `upgradestatus`.
  - The detached actions: `check`, `update`, `upgrade`, `reinstall`, `install`, `remove`,
    `lock`, `unlock`, `syncPlugins`, `resyncPlugins`, `audit`, `health`, `connection`,
    `cleanup`, `reboot`, `poweroff`.
  - Every action uses PHP's configd commands and parameters. `firmware.rs` may be split by
    action group if it passes clippy's `too_many_lines` only that way.
- Create: `crates/ferrowall-api/src/www/crash_reporter.rs` (`www/crash_reporter.php`, a
  legacy page through Task 8's `legacy.rs`):
  - its state, the report it would send, and the stored contact address;
  - submit `yes`, `no` and `new`, as the page does, with its upload through PHP's own
    path. Read which program sends it in 26.7 and use its configd action, or the helper if
    none exists, recorded in PORT.md.
- Create: `ui/src/views/core/firmware.tsx` (`views/OPNsense/Core/firmware.volt`).
  - The six tabs, registered for the six `#fragment` menu URLs.
  - The update progress (`trackStatus()` / `upgradestatus`), and the reboot dialog.
- Create: `ui/src/www/crash_reporter.tsx`.
- Re-record: `record.sh configd` with the firmware read actions, on the throwaway.
- Test: `tests/http/firmware.rs`, `tests/http/crash_reporter.rs` and the UI tests

- [ ] **Step 1: Write the failing tests:**
  - `firmware_reads_answer_like_php`;
  - `each_action_sends_phps_configd_command`;
  - `actions_need_post`;
  - `the_page_follows_an_action_already_running`: the UI, with `running` answering busy,
    shows Updates and follows `upgradestatus` to `done` without posting an action;
  - `settings_save_validates_like_php`;
  - `the_reporter_answers_like_the_page`, for each submit choice;
  - in the UI, `each_firmware_tab_loads_its_data`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: On the throwaway:**
  - Parity for the six tabs, `/crash_reporter.php` and `/ui/diagnostics/log/core/pkg`.
  - Run a check for updates from ferrowall, and follow it to `done`.
  - Then an update, if the VM has one, from ferrowall. Its result must match what the
    same update from the stock GUI gives on a reset VM: the package versions after.
  - `scratch.sh reset` after.
- [ ] **Step 6: Commit.** Message: "Firmware: the firmware controller, its six tabs and the
  crash reporter".

### Task 12: The area's parity, and the record

**Files:**
- Modify: `tools/parity/sets/system.json` (complete for this plan's pages), `README.md`
  (Status), `PORT.md`.

- [ ] **Step 1: Run on a fresh throwaway:**
  - `bin/parity.mjs` with every page of this plan (`--only` each);
  - `bin/api.mjs --set sets/system.json --verify-config <verified copy>`;
  - `bin/menu.mjs` as root;
  - `bin/parity.mjs --self-check` on the run.
  Expected: every page and call matches, the config check passes, and the self-check
  catches all four changes.
- [ ] **Step 2: Update README Status.** One line: System part 1's 28 pages (named) match the
  stock GUI, and part 2 comes next.
- [ ] **Step 3: Commit and push.** Message: "Parity: System, part 1, every page and call
  matched on 26.7". The body gives each run's summary. Confirm CI's four jobs pass, then run
  `scratch.sh reset`.
