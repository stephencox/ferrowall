# ferrowall Lobby part 1: License, Password and the Dashboard's frame: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Lobby › License (`/ui/core/license`) and Lobby › Password
(`/system_usermanager_passwordmg.php`) work in ferrowall as in the stock 26.7.10 GUI, and
Lobby › Dashboard (`/ui/core/dashboard`, also `/`, `/?…` and `/index.php…` once signed in)
has stock's frame whole: `Core/Api/DashboardController.php` (the widget list by the user's
ACL, the user's layout, save, restore, the picture, the product feed),
`Diagnostics/Api/CpuUsageController.php`, the widget grid with its edit mode (add, remove,
duplicate, options, save, restore), and the first seven widgets: System Information, Memory,
Disk, Swap, Mbuf, Picture and Notes. Each passes its parity run.

Lobby is split as Reporting was: **part 1 (this plan)**; part 2 the default dashboard's
other widgets (Interfaces, Interface Statistics, Firewall, Gateways, Services, Traffic, CPU,
Announcements); part 3 the rest (CARP, Thermal Sensors, Firewall States, Monit, Live Log,
IPsec leases and tunnels, WireGuard, OpenVPN clients and servers, Certificates, Dnsmasq and
Kea leases, Health Graph). Until part 2 lands, a widget ferrowall doesn't draw yet shows
stock's own "Failed to load widget" in its frame.

Areas come one plan each, in menu order: System, Interfaces, Firewall, VPN, Services, Power,
Reporting (done 2026-12-06 at rebuild eb92acd), **Lobby (this plan, then parts 2 and 3)**.

**Architecture:** As the Reporting plans (their plans and ledgers' rulings), on 26.7.10:
- **Twins by path.** `Core/Api/DashboardController.php` →
  `crates/ferrowall-api/src/core/dashboard.rs`; `Diagnostics/Api/CpuUsageController.php` →
  `crates/ferrowall-api/src/diagnostics/cpu_usage.rs`; `www/system_usermanager_passwordmg.php`
  → `crates/ferrowall-api/src/www/system_usermanager_passwordmg.rs` and
  `ui/src/www/system_usermanager_passwordmg.tsx`. `views/OPNsense/Core/{license,dashboard}.volt`
  → `ui/src/views/core/{license,dashboard}.tsx`; `www/js/opnsense_widgets.js` →
  `ui/src/dashboard/WidgetManager.tsx`; `www/js/widgets/<Name>.js` →
  `ui/src/dashboard/widgets/<Name>.tsx` (Base*.js → `ui/src/dashboard/{Widget,TableWidget,GaugeWidget}.tsx`).
- **The widget list stays OPNsense's.** The widgets offered are read from the installed
  `/usr/local/opnsense/www/js/widgets/Metadata/*.xml` and kept only when their module file
  is installed and the user may reach every endpoint, as `getAvailableModules()` does; a
  new AppState path `widgets_dir` (`/usr/local/opnsense/www/js/widgets`) points there.
- **The grid is ours.** Stock uses gridstack; ferrowall lays widgets out on its own 12-column
  CSS grid (1 column under 500 px, 3 under 900 px, as `breakpoints`), keeping stock's saved
  `x`, `y`, `w`, `h` so one saved layout serves both GUIs. No grid library is added.

**Tech Stack:** As the earlier area plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 12
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md` (Lobby).

## Global Constraints

- **Everything in the Reporting plans' Global Constraints applies**, and their ledgers'
  rulings stand (`2026-12-06-ferrowall-reporting-{1,2}.ledger.md`), among them: a
  `<case>_answer` configd case pins configd's answer; `with_<state>_lab()` lives in its test
  file; golden-state cases of a module are `<module>_none_`-style prefixes that no other
  test file's `starts_with()` literal claims; helpers aren't copied (`forms/Choice.tsx`,
  `charts/*`, `crate::php`); no lint bypass of any kind (no `#[allow]`, `#[expect]`,
  eslint-disable, ts-ignore, noqa, shellcheck directives); no `unsafe`; tunnels by PID.
- **26.7.10 is the target**, recorded and compared on the throwaway (`scratch.sh`, SSH
  10122), never the reference VM. Reset after each session.
- **CI:** every task's last check is `sh tools/ci-local.sh`; a push follows only its pass,
  and `gh run list --branch rebuild` must be green after it.
- **Nothing reaches out.** `configctl firmware feed` (the Announcements widget's
  `product_info_feed`) fetches opnsense.org's news: it is **never** run on the throwaway, by
  a recording, a set or a parity run, and `product_info_feed` is tested on the fake configd
  only (a canned RSS answer). Stock's sign-in lands on the dashboard, and the default
  layout holds Announcements: a browser signing in on the throwaway (parity.mjs, menu.mjs,
  a manual look) fetches the feed. So, before any browser signs in, the users who can see
  Announcements (`root`, `readonly`: page-all) are saved a layout without it, through
  `save_widgets` in each one's own session (the layout is in the shared config, so both GUIs
  read it); `parity_state.sh` does it right after http_setup. curl-based recordings
  (`http.sh`, `legacy.sh`) run no page script and are safe. Earlier areas' parity runs
  signed in as `root` on the default layout and so likely fetched the feed: Task 5 checks
  configd's log on a fresh state for the `firmware feed` message (`Fetching product
  information feed`) after one stock sign-in with the saved layout (expected: absent), and
  the final message tells Stephen about the earlier runs. The throwaway's own Unbound still
  primes the root servers (Reporting part 1's ledger): not this plan's to change.
- **Passwords:** the Password page's cases change a lab user's password on the throwaway
  only, its config put back after each case (as `legacy.sh` does). No real password, hash or
  OTP seed is written to the repo: recordings mask the password hash and OTP seed as
  `masked-hash`/`masked-seed`. No password is typed into any page or field outside the
  throwaway's lab users.
- **Recipe states:** golden for every case (`core_dashboard_`, `diagnostics_cpu_usage_`); the
  Password page's legacy cases as `legacy.sh` records them; parity on the golden state.
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md` (re-read it before writing;
  stephen-7a edits it). Check on the throwaway first:
  - `pictureAction()` returns the base64 picture for any `system/picture` whose decoded
    bytes `getimagesizefromstring()` reads as GIF/JPEG/PNG; check what the settings page lets
    in and whether an SVG or a truncated PNG answers `failed` as the code intends;
  - `saveWidgetsAction()` saves without `throwReadOnly()` (the comment says on purpose);
    check that a read-only user's save changes nothing but the dashboard;
  - `getCPUTypeAction()` reads `$sysctls['hw.model']` without a check: what configd's failure
    gives (a TypeError 500 or a warning and `" ( cores,  threads)"`).

## Review Focus

1. **A user who may reach few pages.** `limited` (one page) gets no widget whose endpoints
   the ACL refuses, and a saved layout naming a refused widget drops it; a widget's link
   the user can't open is blank. Pinned in Task 1 by `core_dashboard_limited` and
   `core_dashboard_limited_saved` (a layout with `memory` saved for `limited`).
2. **A layout from stock or another version.** Legacy entries (`id` only, no `type`), a
   widget id the box doesn't have, string sizes (`"w": "4"`, as the default has), a missing
   `y`, a layout of 100 widgets: the page draws what it knows and keeps the rest in the
   saved layout. Pinned in Task 3 by "a stock layout draws as stock reads it".
3. **The size limit.** A layout past JsonField's limit answers stock's UserException
   `Dashboard size limit reached`, shown on the page, the old layout kept. Pinned in Task 1
   by `the_size_limit_answers_like_php` and in Task 3 by "a save refused keeps the layout".
4. **Leaving with widgets ticking.** Every widget polls on its own tick; leaving the
   dashboard stops every tick and drops answers on their way (part 1 and part 2's reviews
   found this twice). Pinned in Task 3 by "leaving the dashboard stops every widget".
5. **The Password page's refusals.** Wrong old password, a mismatched confirmation, a
   non-local user, a policy refusal: stock's messages, nothing saved; a password that the
   policy demands be changed on sign-in shows stock's notice first. Pinned in Task 2 by the
   `passwordmg_` cases and "the page shows the refusals as stock words them".

---

### Task 1: `Core/Api/DashboardController` and `Diagnostics/Api/CpuUsageController`

**Files:**
- Create `crates/ferrowall-api/src/core/dashboard.rs`; modify `core/mod.rs`. Create
  `crates/ferrowall-api/src/diagnostics/cpu_usage.rs`; modify `diagnostics/mod.rs`. Modify
  `crates/ferrowall-api/src/lib.rs` (`AppState::widgets_dir`).
- Test data: `crates/ferrowall-api/testdata/widgets/Metadata/Core.xml` (26.7.10's, as test
  data) and an empty file per widget module it names (only the names matter:
  `file_exists()`), the test lab's `widgets_dir` pointing there.
- Test: http cases `core_dashboard_` and `diagnostics_cpu_usage_` (golden);
  `crates/ferrowall-api/tests/http/core_dashboard.rs`, `diagnostics_cpu_usage.rs`.

**Interfaces:**
- Produces: `GET /api/core/dashboard/get_dashboard` (`{modules: [{id, module, link, multiple,
  translations}], dashboard: {options, widgets: [{id|type, x, y, w?, h?, …}]}}`),
  `GET …/get_defaults`, `POST …/save_widgets` (the layout as posted → `{"result":"saved"}`),
  `POST …/restore_defaults`, `GET …/picture` (`{result: "ok", mime, picture}` or `failed`),
  `GET …/product_info_feed` (`{items: [{title, description, link, pubDate, guid}]}`);
  `GET /api/diagnostics/cpu_usage/get_c_p_u_type` (`["<model> (<n> cores, <m> threads)"]`),
  `GET …/stream` (server-sent events). Task 3 reads the dashboard's; Task 4 none of the CPU's.

- [ ] **Step 1: Record the cases** (`core_dashboard_`, golden), in this order: `get`
  (no saved layout: the default), `defaults`, `limited` and `deutsch` (`get` as each; the
  German translations), `picture_none`; `save_get` (GET: `failed`), `save` (root, the default
  layout with `notes` added and `announcements` removed), `get_after`, `save_readonly`
  (`readonly`: saved, as stock means it), `limited_saved` (a guest step saves `limited` a
  layout `[{"id":"memory"},{"id":"nosuch"},{"type":"disk","id":"disk-2"}]` in its user
  entry; then `get` as limited), `restore_get`, `restore`, `get_restored`; a guest step putting
  the lab PNG (a 1×1 PNG, base64) in `system/picture` with `picture_filename` lab.png, then
  `picture`, then an SVG one (`picture_svg`: `failed`), then a truncated PNG
  (`picture_truncated`). `diagnostics_cpu_usage_` (golden): `type_answer` (configd `system
  sysctl values hw.model,kern.smp.cpus,kern.smp.cores`) then `type`. Never record
  `product_info_feed` or a numeric `stream`.
- [ ] **Step 2: Write the failing tests:**
  - `dashboard_answers_like_php_in_sequence` (the guest steps mirrored in the lab's config,
    as `power_system_`'s are);
  - `the_size_limit_answers_like_php`: a layout past `JsonField`'s limit (read the limit in
    `JsonField.php`) answers 500 with `Dashboard size limit reached` and the config is
    unchanged;
  - `the_feed_reads_rss_items_as_php`: configd answering `firmware feed` with a two-item RSS
    gives both items' five fields in order; with `not xml` or nothing, `{"items": []}`;
  - `cpu_answers_like_php` and `the_cpu_stream_relays_configd_as_events` (as Traffic's
    stream test: `system cpu stream '1'`, `text/event-stream;charset=UTF-8`, `no-cache`).
- [ ] **Step 3: Run them.** Expected: FAIL (404).
- [ ] **Step 4: Implement** both controllers, each action following its PHP line by line:
  the metadata merged from every `Metadata/*.xml` whose root is `metadata`, in file order;
  `link` blanked when the user can't open it; a widget kept only when every endpoint is
  reachable (`state.acl().is_page_accessible`) and its module file exists; translations
  through gettext; the layout filtered by `type ?? id` (strictly, as `in_array(…, true)`);
  saves through the User model's JsonField (`serializeToConfig(false, true)`, no read-only
  check); `picture` decodes strictly and reads the image type from the bytes (PNG, GIF and
  JPEG signatures and sizes as `getimagesizefromstring()` does; read its rules for a
  truncated file).
- [ ] **Step 5: Run them.** Expected: PASS. Then `sh tools/goldens/test_recipes.sh`.
- [ ] **Step 6: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 7: Commit.** Message: "Lobby: Core/Api/DashboardController and
  Diagnostics/Api/CpuUsageController".

### Task 2: Lobby › License and Lobby › Password

**Files:**
- Create `ui/src/views/core/license.tsx` (+ test); modify `ui/src/pages.ts`
  (`/ui/core/license`).
- Create `crates/ferrowall-api/src/www/system_usermanager_passwordmg.rs` (registered as the
  other legacy pages are), `ui/src/www/system_usermanager_passwordmg.tsx` (+ test).
- Test: legacy cases `passwordmg_` in `tools/goldens/legacy.cases.json` (recorded by
  `legacy.sh` as `root`, the config put back after each), the Rust test beside the other
  legacy pages' (`tests/http/legacy*.rs`).

**Interfaces:**
- Consumes: `/ferrowall/shell`'s product details (`core_version()`: name, website,
  copyright years and owner) for License.

- [ ] **Step 1: Record the cases** (`passwordmg_`): `page` (GET: the form, the user's
  language), `wrong_old`, `mismatch`, `policy` (with the lab's password policy on: a too-short
  password, stock's policy message), `save` (a new password for root, then `page` again:
  the saved message), `language` (de_DE only, no password), `otp_seed` (the new-seed
  request: the seed masked); a non-local user's refusal by reading (`Sorry, you cannot
  change settings for a non-local user.`) as a ferrowall-only test if the lab has no LDAP
  user.
- [ ] **Step 2: Write the failing tests:**
  - the Rust replay of `passwordmg_` (hashes and seeds masked on both sides);
  - `license.test.tsx` "the license names the product as the box does": the product's name
    linked to its website (with `®` for OPNsense), `Copyright © <years> <owner>`, the BSD
    text, the FreeBSD/pfSense/m0n0wall lines, the packages link `/ui/core/firmware#packages`;
    a renamed product adds `<name> is based on OPNsense®`;
  - `system_usermanager_passwordmg.test.tsx` "the page shows the refusals as stock words
    them" (each recorded refusal's text under the form) and "a forced change shows stock's
    notice first" (`Your password does not match the selected security policies. Please
    provide a new one.`); Save posts the form with its CSRF field; Request new OTP seed asks
    first (`Are you sure you want to request a new OTP token? The previous token will not be
    valid after this action.`, No/Yes).
- [ ] **Step 3: Run them.** Expected: FAIL.
- [ ] **Step 4: Implement** the License view and the Password page (handler following the
  PHP line by line: the old password verified through the user's authenticator, the policy
  through `checkPolicy()`'s port (find it in the auth module), the hash written as
  `local_user_set_password()` does, the language saved; the page as the other legacy pages
  are drawn, through `ui/src/www/legacy_page.tsx`).
- [ ] **Step 5: Run them.** Expected: PASS; lint, typecheck.
- [ ] **Step 6: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 7: Commit.** Message: "Lobby: the License and Password pages".

### Task 3: The Dashboard: the grid, edit mode and the widget frame

**Files:**
- Create `ui/src/dashboard/WidgetManager.tsx`, `ui/src/dashboard/Widget.tsx`
  (`WidgetFrame`, the widget contract), `ui/src/dashboard/TableWidget.tsx`,
  `ui/src/dashboard/GaugeWidget.tsx`, `ui/src/dashboard/widgets/index.ts` (the registry),
  `ui/src/views/core/dashboard.tsx`; tests beside each. Modify `ui/src/pages.ts`
  (`/ui/core/dashboard`, `/`, and `/index.php` signed in).

**Interfaces:**
- Consumes: Task 1's `get_dashboard`, `get_defaults`, `save_widgets`, `restore_defaults`.
- Produces: `export interface WidgetProps { config: Record<string, unknown>; translations:
  Record<string, string>; tick: number; onConfig: (config: Record<string, unknown>) => void }`,
  `export interface WidgetType { component: ComponentType<WidgetProps>; tickTimeout?: number
  /* s, as each stock widget's tickTimeout */; options?: WidgetOption[]; title?: (translations)
  => string }`, `export const widgets: Record<string, WidgetType>` keyed by module file
  (`Memory.js`), `export function TableWidget(props: { rows: Array<[string, ReactNode]> |
  { header: string[]; rows: ReactNode[][] } })`, `export function GaugeWidget(props: { value:
  number; max: number; label: string; detail?: string })`, and `export function layoutFor(
  widgets: SavedWidget[], columns: number): Placed[]` (stock's `_applyLayout`: by `y` then
  `x`, packed up as gridstack's `float: false` packs them). Task 4 adds widgets to the
  registry.

- [ ] **Step 1: Write the failing tests:**
  - `WidgetManager.test.tsx` "the saved layout is drawn in its places": `get_dashboard`'s
    recorded default → the widgets in `layoutFor`'s order, each frame titled from its
    translations' `title` and linked to `link` when set; `layoutFor` over the default at 12,
    3 and 1 columns gives stock's packing (write the expected `x`/`y` from a stock page
    loaded on the throwaway with root's layout saved as the default minus Announcements,
    the others' `x`/`y`/`w` kept, read with the browser's dev tools; 3 and 1 columns from
    the same page narrowed);
  - "a stock layout draws as stock reads it": legacy `id`-only entries, an unknown id (not
    drawn, kept on save), `"w": "4"`, a missing `y`;
  - "edit mode adds, removes, duplicates and saves": `Edit Dashboard` shows each widget's
    remove and options controls and the `Add Widget`, `Save` and `Restore default layout`
    buttons; Add Widget lists the modules not shown (and `multiple` ones always), Add puts
    one at the end; Duplicate widget on a `multiple` one copies its config; Save posts the
    layout as stock does (`widgets` with each `id`, `type`, `x`, `y`, `w`, `h` and config) and
    leaves edit mode; Restore asks `Are you sure you want to restore the default widget
    layout?` and posts `restore_defaults`, then reloads;
  - "moving and resizing in edit mode": each widget's move (left, right, up, down) and
    width/height (narrower, wider, shorter, taller) buttons change its `x`/`y`/`w`/`h` within
    12 columns, as gridstack's drag and resize would place it;
  - "a widget that fails shows stock's message": a widget whose component throws, or a
    module ferrowall doesn't draw yet, shows `Failed to load widget` in its frame;
  - "a save refused keeps the layout": `save_widgets` answering the size-limit 500 shows
    `Dashboard size limit reached` and stays in edit mode;
  - "leaving the dashboard stops every widget": two ticking widgets, unmount → no fetch
    after, no state set;
  - "/ and /index.php show the dashboard": `pageFor("/")`, `pageFor("/index.php")` are the
    dashboard's page.
- [ ] **Step 2: Run them.** Expected: FAIL (no module).
- [ ] **Step 3: Implement** the manager as opnsense_widgets.js's `WidgetManager` and
  `WidgetInstance` work: each widget ticks on its own `tickTimeout` (stock's per widget) while
  visible, its first tick at once; options through a dialog from `WidgetOption`s; edit mode
  shows the controls stock shows (remove, options, duplicate for `multiple`), moving and
  resizing by buttons (gridstack's drag is a pointer gesture: ferrowall's controls place a
  widget where the drag would, keyboard-reachable; ledger it as a ruling); the 1/3/12
  columns by the grid's width.
- [ ] **Step 4: Run them.** Expected: PASS; lint, typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Lobby: the Dashboard's grid, edit mode and widget
  frame".

### Task 4: The first widgets

**Files:**
- Create `ui/src/dashboard/widgets/{SystemInformation,Memory,Disk,Swap,Mbuf,Picture,Notes}.tsx`
  and their tests; register them in `widgets/index.ts`.

**Interfaces:**
- Consumes: Task 3's `WidgetProps`, `TableWidget`, `GaugeWidget`, `widgets`; the ported
  `/api/diagnostics/system/{system_information,system_time,system_resources,system_disk,
  system_swap,system_mbuf}` and Task 1's `picture`.

- [ ] **Step 1: Write the failing tests** (one file per widget, answers from the recorded
  `diagnostics_system_*` cases and Task 1's `picture`), each as its stock `.js` draws it
  (read the file for the rows, units and formats):
  - System Information: Name, Versions, Updates (with its link), CPU type, Uptime, Current
    date/time, Last configuration change, its tick 1 s for the time;
  - Memory, Swap, Mbuf: the gauge's used / total in stock's units and percentage; Swap with no
    swap device as stock shows it;
  - Disk: one row per mount with its gauge;
  - Picture: the box's picture as an image of its MIME type; `failed` → nothing drawn;
  - Notes: the note text from its widget config, edited in the options dialog and kept in the
    saved layout (stock's markdown subset: read Notes.js for what it renders).
- [ ] **Step 2: Run them.** Expected: FAIL (no module).
- [ ] **Step 3: Implement** them over Task 3's frame.
- [ ] **Step 4: Run them.** Expected: PASS; lint, typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Lobby: the first dashboard widgets".

### Task 5: Parity for Lobby part 1

**Files:**
- Create `tools/parity/sets/lobby.json`: Task 1's reads and refusals (`get_dashboard`,
  `get_defaults`, the GETs of `save_widgets` and `restore_defaults`, `picture`,
  `get_c_p_u_type`); no POST, never `product_info_feed`.
- Modify `README.md` (Status: Lobby part 1), `tools/release/README.md` (the dashboard's
  parity steps: the layout saved without Announcements first).

- [ ] **Step 1: The golden state**, from a reset, the build deployed (`parity_state.sh`
  saving `root` and `readonly` layouts without Announcements before anything signs in).
  Save root a layout of the seven part-1 widgets (`save_widgets` through the stock API,
  which both GUIs then read); sign in to the stock GUI once in the browser and check
  configd's log has no `Fetching product information feed`; copy `/conf/config.xml`, then:
  - `bin/parity.mjs` over `/ui/core/dashboard`, `/ui/core/license` and
    `/system_usermanager_passwordmg.php` (no save); then `--self-check`;
  - `bin/api.mjs --set sets/lobby.json --ssh-port 10122 --verify-config <copy>`;
  - `reads.json` and the menus as `root`, `limited` and `deutsch`.
  Expected: match, every change detected, `config.xml` unchanged, reads 20/20, menus 0
  differences. A widget value that moves between the two sides' loads (uptime, time, memory
  in use) is masked in `masks.js` by the widget's row, and named in a ruling.
- [ ] **Step 2: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 3: Commit.** Message: "Parity: Lobby part 1" with the run's results. Push,
  check `gh run list --branch rebuild`, then run `scratch.sh reset`.
