# ferrowall Power: Reboot, Power Off and the system status: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Power menu works in ferrowall as in the stock 26.7.10 GUI: Power › Reboot
(`/ui/core/reboot`) and Power › Power Off (`/ui/core/halt`), with their controller
`Core/Api/SystemController.php` whole: `halt`, `reboot`, and the `status` and
`dismiss_status` actions behind every stock page's header (the status dot, its dialog, and
the scoped banners). The Power area and the status calls pass their parity run.

`SystemController` is one controller, so it lands as one: its `status` is what
`opnsense_status.js` reads on every page, which ferrowall's shell has never called (the
parity tool lists it under `SHELL_API`, and `reads.json`'s `GET /api/core/system/status` has
been an expected 404). After this plan the shell shows the same dot, dialog and banners as
the stock header.

Areas come one plan each, in menu order: System, Interfaces, Firewall, VPN, Services (done
2026-12-05 at rebuild 47f7c6b), **Power (this plan)**, Reporting, Lobby.

**Architecture:** As the area plans before it (their plans and ledgers' rulings), on 26.7.10:
- **Twins by path.** `Core/Api/SystemController.php` →
  `crates/ferrowall-api/src/core/system.rs`, registered in `core/mod.rs`'s `routes()`.
  `views/OPNsense/Core/{reboot,halt}.volt` → `ui/src/views/core/{reboot,halt}.tsx`, registered
  in `ui/src/pages.ts`. `www/js/opnsense_status.js` (the `Status`, `StatusIcon`,
  `StatusDialog` and `StatusBanner` classes) → `ui/src/shell/SystemStatus.tsx`, used by
  `shell/Shell.tsx`.
- **The status sources stay OPNsense's.** `configctl system status [path]` runs
  `scripts/system/status.php` (the `OPNsense\System\Status\*` classes: crash reporter,
  firewall, the override banners…) inside configd; ferrowall ports only the controller's
  part: the translations, the ACL filter on `location`, the top status, the sort and the
  `age` wording. `dismiss_status` asks configd `system dismiss status <name>`, as PHP does.
- **Reboot and halt are detached configd calls** (`configdRun('system reboot', true)`):
  `Configd::run_detached("system reboot")` / `("system halt")`, then `{"status": "ok"}`.
  They are never sent to a box by a recording or a parity set: their POSTs are tested against
  the fake configd only.

**Tech Stack:** As the earlier area plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 10
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md` (Power).

## Global Constraints

- **Everything in the Services plans' Global Constraints applies.** Their ledgers' rulings
  stand (`2026-12-04-ferrowall-services-1.ledger.md`, `2026-12-05-ferrowall-services-2.ledger.md`,
  `2026-12-05-ferrowall-services-3.ledger.md`), among them:
  - only Errors and TypeErrors answer 500; an undefined key reads as null;
  - `rerecord.sh` runs `http.sh` once per prefix, and a test replays each prefix on its own lab;
  - configd's JSON is decoded with `php::assoc()`; `unset()` is `shift_remove`;
  - `Configd::php_answer()` gives configd's answer as `configdRun()` returns it;
  - no lint bypass of any kind; tunnels stopped by PID, never `pkill -f`.
- **26.7.10 is the target**, recorded and compared on the throwaway (`scratch.sh`, SSH 10122)
  from the `golden-2026-12-03` golden, never the reference VM.
- **Never reboot or halt a VM.** No case, set, parity run or manual check POSTs
  `/api/core/system/reboot` or `/halt` to either VM, and no parity run clicks the pages' Yes.
  The reference VM's rule (no reboot, no halt) holds; the throwaway isn't halted either (a
  halt stops its qemu mid-session, a reboot drops the tunnels).
- **CI:** every task's last check is `sh tools/ci-local.sh`; a push follows only its pass,
  and `gh run list --branch rebuild` must be green after it.
- **vtnet0 is never touched. Nothing on the throwaway reaches out.**
- **The lab** (`tools/goldens/power_seed.sh lab`, files only, no config section):
  - `/tmp/rules.error` holding `There were error(s) loading the rules: /tmp/rules.debug:12:
    syntax error - The line in question reads [12]: lab rule <one> & two`, mtime
    `202601010000` (`touch -t`): the Firewall status, ERROR, dismissable, location
    `/ui/diagnostics/log/core/firewall`; the `<`, `>` and `&` are on purpose;
  - `/var/crash/textdump.lab`, empty, mtime `202611010000`: the Crash Reporter, WARNING
    (no PHP error log, so not ERROR), dismissable, location `/crash_reporter.php`;
  - `/usr/local/etc/unbound.opnsense.d/lab-override.conf` (`# lab override`): the
    Configuration override banner, NOTICE, persistent, scope `/ui/unbound/*`.
  `scratch.sh reset` undoes all of it.
- **Recipe states:** `power` (golden, `power_seed.sh lab`) for `power_system_`; the golden
  state's `power_none_` (nothing pending). Users: http_setup's `limited` and `deutsch` with
  `page-diagnostics-backup-restore` swapped for `page-system-status` by a `guest` sed step and
  swapped back, as the `ntpd_status_user_*` cases do (`deutsch` keeps `page-system-cron` and
  reads German); `readonly` as http_setup makes it (page-all, user-config-readonly).
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md` (re-read the file before
  writing: another session edits it). Check these on the throwaway first:
  - the status dialog and banner insert `message` as HTML (`${subject.message}`): the
    Firewall status's message is `/tmp/rules.error`'s text, so markup in pf's error shows as
    markup (or runs);
  - `dismiss_status` builds its configd command with `sprintf('system dismiss status %s')`,
    unquoted (only a listed name passes the `array_key_exists`, so check what a listed name
    can hold before logging it);
  - `status` without `path` sends `configdpRun('system status', [null])`: see what configd
    runs and whether scoped banners can then show at all.

## Review Focus

1. **Messages are text.** A status message with `<`, `>` or `&` (the lab's Firewall message)
   shows those characters in ferrowall's dialog and banner, never as markup. Pinned in Task 2
   by "a status message shows as text" (the dialog lists `lab rule <one> & two` literally, no
   `<one>` element). Stock's difference, if confirmed, is a ruling and a bug-list row.
2. **What a user can't open stays hidden.** A subsystem whose `location` the user's ACL
   refuses is dropped before the top status is chosen, so the dot's colour follows only what
   the user sees. Pinned in Task 1 by `power_system_status_limited` (status priv only: the
   Firewall and Crash Reporter entries gone, the top status OK) and
   `power_system_status_crash_only`.
3. **Banners are page-scoped and don't colour the dot.** The Unbound override shows on
   `/ui/unbound/*` only, as a banner, and the top status ignores banners. Pinned in Task 1 by
   `power_system_status_path_unbound` against `power_system_status` (no path) and in Task 2 by
   "a banner shows above the page it is scoped to only".
4. **Age wording.** Every bracket, its singular, and a future timestamp (no `age`): pinned in
   Task 1 by `age_reads_as_php` (unit test) — the replays mask `age`, which moves with the
   clock.
5. **A status the user may not read.** A 403 (no `page-system-status`) or a failed call leaves
   the dot inert (no dialog), the page loads as usual, and nothing retries in a loop. Pinned in
   Task 2 by "a refused status leaves the dot inert".

---

### Task 1: The Power lab and `Core/Api/SystemController`

**Files:**
- Create `tools/goldens/power_seed.sh` (mode `lab`, as the Global Constraints' lab), and its
  recipe line `power power_system_` in `tools/goldens/recipes.txt` (with the state's comment
  line); add `power_none_` to the golden line.
- Create `crates/ferrowall-api/src/core/system.rs`; modify `crates/ferrowall-api/src/core/mod.rs`.
- Test: http cases `power_system_` (state `power`) and `power_none_` (golden) in
  `crates/ferrowall-api/testdata/http/cases.json`; `crates/ferrowall-api/tests/http/core_system.rs`
  (and `mod core_system;` in `tests/http/main.rs`).

**Interfaces:**
- Produces: `GET|POST /api/core/system/status[?path=…]`, `POST /api/core/system/dismiss_status`
  (form or JSON `subject`), `POST /api/core/system/{reboot,halt}`; answers as
  `SystemController.php`. Task 2 reads `status`'s shape: `{metadata: {system: {status,
  message, title}, translations: {dialogTitle, dialogCloseButton}, subsystems: []},
  subsystems?: {<name>: {title, statusCode, message, location, timestamp, persistent, isBanner,
  priority, status, age?}}}`.

- [ ] **Step 1: Record the cases.** `power_none_` on golden: `status`, `status` with
  `?path=/ui/unbound/general`, a `dismiss_status` of `firewall` (not listed: `failed`).
  `power_system_` on `power`, in this order:
  - configd cases (`"php": true, "exact": true`) for the events `status` sends: with a path,
    `system status '/ui/unbound/general'` and `system status '/ui/core/reboot'`; without one,
    the event `configdpRun('system status', [null])` builds (read it from configd's log on
    the box after one stock call; expected `system status ''`); and `system status` as
    `dismiss_status` sends it (`configdRun`, unquoted);
  - `status` (GET, no path), `status_path_unbound` (`?path=/ui/unbound/general`),
    `status_path_other` (`?path=/ui/core/reboot`), `status_post` (POST `{"path":
    "/ui/unbound/general"}`), `status_deutsch` and `status_limited` after the guest swap to
    `page-system-status`, `status_crash_only` (`limited` after a second guest step swapping
    `<priv>page-system-status</priv>` for
    `<priv>page-system-status</priv><priv>page-diagnostics-crash-reporter</priv>`), then the
    swaps back to `page-diagnostics-backup-restore`;
  - `halt_get`, `reboot_get` (`{"status":"failed"}`; never a POST);
  - `dismiss_get`, `dismiss_unknown` (`subject=nosuch`), `dismiss_banner`
    (`subject=unboundoverride`: not in the unscoped list), `dismiss_readonly` (`readonly`,
    `subject=firewall`: the read-only refusal), `dismiss_limited` (`limited` with
    `page-system-status`: the Firewall's location refused, `failed`), `dismiss_json` (JSON
    `{"subject": "nosuch"}`), `dismiss_firewall` (root, form `subject=firewall`: `ok`), then
    `status_after` (the Firewall entry gone).
  Do not record `system dismiss status <name>` as a configd case (running it dismisses before
  the HTTP case); the replay answers it as configd answers a script action (`OK\n`).

- [ ] **Step 2: Write the failing tests** in `tests/http/core_system.rs`:
  - `the_system_status_answers_like_php_in_sequence`: replays `power_system_` on a lab with the
    guest swaps mirrored (as the `ntpd_status_user_*` replay does), `age` masked on both
    sides, `system dismiss status firewall` answered `OK\n`; asserts the case count;
  - `the_system_status_with_nothing_pending_answers_like_php`: `power_none_` on golden;
  - `reboot_and_halt_start_detached_and_answer_ok`: POST each on a lab; the fake configd sees
    the detached `system reboot` / `system halt` (the `&`-prefixed request), and the answers
    are `{"status":"ok"}`; a GET sends nothing.
  In `core/system.rs`'s own tests, `age_reads_as_php` over (0 → `0 seconds ago`, 1 → `1 second
  ago`, 59, 60 → `1 minute ago`, 3599, 3600 → `1 hour ago`, 86399, 86400 → `1 day ago`, 7 days
  → `1 week ago`, 29 days, 30 days → `1 month ago`, 364 days, 365 days → `1 year ago`, 2 years,
  -5 → none) with the English catalog (the German wording goes through the same `gettext`,
  and `status_deutsch` checks the translated titles and messages).
- [ ] **Step 3: Run them.** `cargo test --offline -q --test http core_system`. Expected: FAIL
  (404).
- [ ] **Step 4: Implement** in `core/system.rs`:
  `pub(super) fn routes(api: &mut Endpoints)`, `async fn halt(call: Call) -> Reply`,
  `async fn reboot(call: Call) -> Reply`, `async fn status(call: Call) -> Reply`,
  `async fn dismiss_status(call: Call) -> Reply`, and
  `fn age(catalog: &Catalog, seconds: i64) -> Option<String>` (`sprintf(gettext('%s minutes
  ago'), …)` and its siblings; `intdiv`; nothing for `seconds < 0`). `status` follows
  `statusAction()` line by line: `$this->request->get('path')` (query or post), the
  translations through `call.catalog`, `unset(scope)`, the ACL check
  (`state.acl.is_page_accessible(doc, user, remote, location, should_change_password)`), the
  top status from the non-banner codes sorted (`?? 2`), `uasort` by `statusCode` then
  `priority` (stable for equal pairs, as PHP 8's sort), `age` from `timestamp`, and
  `subsystems` set only when configd's list is non-empty. `dismiss_status` follows
  `dismissStatusAction()`: POST with `subject`, `throw_read_only`, `system status` unscoped,
  the location's ACL check, `system dismiss status <subject>` answering `OK`.
- [ ] **Step 5: Run them.** Expected: PASS. Then `sh tools/goldens/test_recipes.sh`.
  Expected: every case has its state.
- [ ] **Step 6: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 7: Commit.** Message: "Power: Core/Api/SystemController (reboot, halt, the system
  status)".

### Task 2: The shell's system status

**Files:**
- Create `ui/src/shell/SystemStatus.tsx` and `ui/src/shell/SystemStatus.test.tsx`; modify
  `ui/src/shell/Shell.tsx`.

**Interfaces:**
- Consumes: Task 1's `status` and `dismiss_status`.
- Produces: `export interface Status` (Task 1's `status` shape, `subsystems` defaulting to
  `{}` as `updateStatus()` does), `export function useSystemStatus(path: string): { status?: Status; refused:
  boolean; reload: () => void }`, `export function StatusDot(props: { status?: Status;
  refused: boolean; onDismissed: () => void })` (the AppBar's dot and its dialog) and
  `export function StatusBanner(props: { status?: Status })` (above the page).

- [ ] **Step 1: Write the failing tests** (`SystemStatus.test.tsx`, served from Task 1's
  recordings through `serveRecorded`):
  - "the dot takes the top status's colour": `power_system_status` → the dot (`aria-label`
    "Show system status") carries `data-status="ERROR"`; `power_none_status` → `OK`;
  - "the dialog lists what is pending by status, then priority": clicking the dot opens a dialog
    titled `System Status` with Firewall then Crash Reporter (status, then priority), each
    title followed by its `(age)` and linking to its `location`, and a `Close` button;
    `power_none_status` shows `System` / `No pending messages.`;
  - "a status message shows as text": the Firewall message is shown with `lab rule <one> &
    two` as text and the dialog has no `one` element;
  - "dismiss posts the subject as a form and reloads": the Firewall's dismiss button posts
    `subject=firewall` form-encoded to `/api/core/system/dismiss_status`, then `status` is
    asked again; a persistent entry has no dismiss button;
  - "a banner shows above the page it is scoped to only": at `/ui/unbound/general`
    (`power_system_status_path_unbound`) the page shows `The configuration contains manual
    overwrites, these may interfere with the settings configured here.` in an info alert; at
    `/ui/core/reboot` (`power_system_status_path_other`) no banner; banners aren't listed in
    the dialog;
  - "a refused status leaves the dot inert": a 403 → clicking the dot opens nothing, the page
    renders, and `status` was asked once.
  And in `Shell.test.tsx`: "the shell asks the status with the page's path on each page
  change" (`?path=` the pathname; a second page asks again).
- [ ] **Step 2: Run them.** `cd ui && npx vitest run src/shell`. Expected: FAIL (no module).
- [ ] **Step 3: Implement** them, as `opnsense_status.js` draws them: the dot is an icon (not a
  text button) coloured error/warning/info/disabled for ERROR/WARNING/NOTICE/other, inert on a
  refusal; the dialog's entries skip `OK` and banners; messages keep their line breaks
  (`white-space: pre-wrap`) and are text; the banner (first non-OK `isBanner` entry) is an MUI
  `Alert` (error, warning, else info) placed first inside the page's content, under the
  breadcrumbs, where the parity run reads it. `dismiss_status` posts through `api.ts`'s
  `form()`.
- [ ] **Step 4: Run them.** Expected: PASS. Then the whole UI suite (`npx vitest run`),
  `npm run lint`, `npm run typecheck`. Expected: all pass.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Shell: the system status dot, dialog and banners".

### Task 3: Power › Reboot and Power › Power Off

**Files:**
- Create `ui/src/views/core/reboot.tsx`, `ui/src/views/core/halt.tsx` and
  `ui/src/views/core/power.test.tsx`; modify `ui/src/pages.ts` (`/ui/core/reboot`,
  `/ui/core/halt`).

**Interfaces:**
- Consumes: Task 1's `reboot` and `halt`.

- [ ] **Step 1: Write the failing tests** (`power.test.tsx`, fake timers):
  - "Reboot asks, posts once, waits 45 s and then polls / until it answers": the page shows
    `Are you sure you want to reboot the system?`, a `Yes` button and a `No` link to `/`;
    Yes opens the non-closable `Your device is rebooting` dialog (`The system is rebooting
    now, please wait...`), posts `/api/core/system/reboot` once; nothing is fetched before
    45 s; then `/` is fetched every 2.5 s (2.5 s timeout) while it fails, and the page goes
    to `/` on the first answer;
  - "Power Off asks and posts once": `Are you sure you want to power off the system?`, Yes
    opens `Your device is powering off` / `The system is powering off now.` and posts
    `/api/core/system/halt` once; nothing is polled.
- [ ] **Step 2: Run them.** Expected: FAIL (no module).
- [ ] **Step 3: Implement** both views as the volts are (the dialog has no close button; the
  wait loop stops when the page unmounts).
- [ ] **Step 4: Run them.** Expected: PASS; lint and typecheck clean.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Power: the Reboot and Power Off pages".

### Task 4: Parity for Power and the system status

**Files:**
- Create `tools/parity/sets/power.json`: every `power_system_` read and refusal that changes
  nothing (`status` with and without paths, `halt_get`, `reboot_get`, `dismiss_get`,
  `dismiss_unknown`, `dismiss_banner`, `dismiss_json`); never a POST to `reboot` or `halt`,
  never a dismiss that succeeds.
- Modify `README.md` (Status: Power, and the shell's system status), `tools/release/README.md`
  (the `power` state and its set), `tools/parity/src/masks.js` only if two stock reads of one
  status call differ within a run (`age` across a minute boundary: `keys: ["age"]`).

- [ ] **Step 1: The power state**, from a reset: `power_seed.sh lab`, http_setup's users,
  `port/test/configure.sh`, the wizard trigger cleared, this build deployed. Copy
  `/conf/config.xml`, then:
  - `bin/parity.mjs` over `/ui/core/reboot`, `/ui/core/halt`, `/ui/unbound/general` (the
    banner) and `/ui/diagnostics/log/core/firewall`; then `--self-check` on its `sigs.jsonl`;
  - `bin/api.mjs --set sets/power.json --ssh-port 10122 --verify-config <copy>`.
  Expected: match, every change detected, `config.xml` unchanged.
- [ ] **Step 2: The golden state again** for the calls that were expected 404s: `reads.json`
  (its `GET /api/core/system/status`) with `--verify-config`, and the menus with
  `bin/menu.mjs` as `root`, `limited` and `deutsch`. Expected: match, 0 differences.
- [ ] **Step 3: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 4: Commit.** Message: "Parity: Power" with the run's results. Push, check
  `gh run list --branch rebuild`, then run `scratch.sh reset`.
