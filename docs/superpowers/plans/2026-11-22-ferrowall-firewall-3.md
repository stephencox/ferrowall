# ferrowall Firewall, part 3: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Firewall menu's legacy pages work in ferrowall as in the stock GUI, with the
same input errors, the same saved messages and the same writes to `config.xml`:
- Normalization: `firewall_scrub.php` and `firewall_scrub_edit.php`;
- Schedules: `firewall_schedule.php` and `firewall_schedule_edit.php`;
- Outbound NAT: `firewall_nat_out.php` and `firewall_nat_out_edit.php` (shown while legacy
  outbound rules exist);
- Settings: Advanced: `system_advanced_firewall.php`;
- `firewall_rule_lookup.php`, the redirect from a log line's rule id to the page that rule
  is edited on.

Then the area's parity run over every Firewall page, MVC and legacy.

**Architecture:** As Interfaces part 2 (`2026-11-21-ferrowall-interfaces-2.md`) and System
part 2 built the legacy pages, which this plan extends:
- **Twins by path.** `www/<page>.php` → `crates/ferrowall-api/src/www/<page>.rs`, a
  `legacy::Page` registered in `legacy.rs`; the UI is `ui/src/www/<page>.tsx`, registered
  in `ui/src/pages.ts`.
- **Config-only library code is ported** to a new `crates/ferrowall-model/src/filter_inc.rs`,
  the twin of the `filter.inc`, `legacy_bindings.inc` and `util.inc` functions these pages
  call that only read `$config`: `legacy_move_config_list_items()`, `legacy_list_aliases()`,
  `get_alias_description()`, `is_specialnet()`, `get_specialnets()`, `is_portrange()`,
  `is_portoralias()`, `is_ipaddroralias()`, `get_tos_values()` and
  `filter_core_get_default_nat_outbound_networks()` (the part that reads interfaces only;
  see Task 3).
- **Everything that runs a program goes through configd**, as before:
  - `filter_configure()` is `configd_run('filter reload')`, as filter.inc has it;
  - `system_sysctl_configure()` and `system_cron_configure()` are the configure helper's
    steps, as `system_advanced_misc.php` runs them;
  - `filter_default_state_size()` and `filter_default_table_entries()` read memory through
    `system sysctl values` (Task 4 checks which sysctls they read);
  - the rule lookup needs PHP's whole filter plugin system (`filter_core_bootstrap()`,
    `plugins_firewall()`, `filter_core_rules_user()`), so it is a sixth port helper,
    `ferrowall-firewall.php`, with one action `lookup <rid>` (Task 5).
- **The dirty markers are shared with the stock GUI:** `/tmp/filter.dirty` and
  `/tmp/natconf.dirty`, as `mark_subsystem_dirty()` writes them (`legacy_util`), so a save in
  one GUI can be applied in the other.

**Tech Stack:** As the System plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 7
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`, part 3 of 3. Parts 1 and 2
(`2026-11-21-ferrowall-firewall-1.md`, `2026-11-22-ferrowall-firewall-2.md`, branch
`rebuild` at 7f49b35) did the MVC pages.

## Global Constraints

- **Everything in parts 1 and 2's Global Constraints applies**, including:
  - no `unsafe`, `#[allow]`, `#[expect]`, `eslint-disable` or `ts-ignore`;
  - the commit author and trailer, pushes as `stephencox`;
  - the reference VM is not written to, and recordings are made only on the throwaway;
  - the PHP is the authority, never made-up data;
  - each page is compared with the stock GUI before its commit;
  - user input reaches configd only as parameters;
  - nothing on the throwaway downloads, and nothing cuts the recorder's own connection.
- **The throwaway's state for every recording:** `scratch.sh reset`, then
  `firewall_seed.sh rules-lab` (part 2's `rules_lab.xml`, its uuids as recorded). The legacy
  recorder (`legacy.sh`) gains a `"lab": "rules"` case option that installs the same sections
  before a case, as `"lab": "interfaces"` does for Interfaces.
- **Apply on the throwaway reloads the filter with the rules lab.** Recordings that Apply
  only add or change rules on LAN that match TEST-NET addresses (`192.0.2.0/24`), or on the
  scrub, schedule and outbound lists; Settings: Advanced is recorded with Apply only for the
  settings that leave LAN traffic alone (never `disablefilter`, the anti-lockout or the
  reply-to settings with Apply).
- **After a session that applied anything, run `scratch.sh reset`.**
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md` (the "## Bugs" table; re-read
  the file before writing, since another session edits it too). Ported as PHP has it unless
  a ruling says otherwise.

## Review Focus

1. **Moves and bulk actions on a legacy list** (scrub rules, outbound NAT rules). Covered:
   - a move of several selected rules before a rule, to the end (no or an unknown target),
     and with a target that is one of the moved rules, as `legacy_move_config_list_items()`
     orders them;
   - a bulk delete and a bulk enable or disable of selected rules, including an index that
     doesn't exist and a non-numeric index;
   - each marks the right dirty subsystem (`filter` or `natconf`).

   Pinned in Task 1 (`moving_scrub_rules_orders_them_as_php_does`) and Task 3
   (`outbound_bulk_actions_answer_as_php_does`).
2. **A schedule in use.** Covered: deleting one used by a legacy rule or an MVC rule is
   refused with PHP's message naming the rule; renaming one in use (the name is only
   read-only in the browser) does what PHP does on a crafted POST; `schedule_sort()`'s order.
   Pinned in Task 2 (`a_schedule_in_use_is_kept_as_php_keeps_it`).
3. **Hostile or malformed posts.** Covered:
   - names and descriptions with `<`, `"`, `'` and `&`, shown escaped as
     `legacy_html_escape_form_data()` escapes them;
   - out-of-range and non-numeric ids and indices, and an `id` naming another list's item;
   - a time range with impossible times or no days;
   - ports, ranges and addresses with shell characters, refused by the page's own checks;
   - the rule lookup's `rid` with `/`, `..`, spaces or `;`, which reaches the helper as one
     configd parameter and only ever redirects to a reference the rule set holds.

   Pinned in each task's `hostile_<page>_posts_answer_as_php_does`.
4. **Outbound NAT's mode.** Covered: saving each mode, and a mode that isn't one of the four
   (PHP writes what was posted; Firewall part 2's SNatModeField then reads it as
   `automatic`), so the legacy page and the Source NAT page agree on what was saved; the
   automatic rules the page lists per mode. Pinned in Task 3
   (`the_outbound_mode_is_saved_as_php_saves_it`).
5. **Apply and the dirty markers.** Covered: a save marks its subsystem dirty and shows the
   apply bar; Apply runs `filter reload` once, clears both markers and redirects with the
   saved message; a save in the stock GUI shows the apply bar in ferrowall's page and the
   other way round. Pinned in Task 1 (`apply_clears_the_markers_the_stock_gui_reads`) and
   Task 4 (`advanced_settings_save_and_apply_as_php_does`).

---

### Task 1: The legacy firewall helpers, and Normalization

**Files:**
- Create: `crates/ferrowall-model/src/filter_inc.rs` (see Architecture), with its tests in
  `crates/ferrowall-model/tests/filter_inc.rs` against PHP's own answers, recorded by a new
  `tools/goldens/filter_inc.php` (run by `record.sh php`) over the rules lab.
- Create: `crates/ferrowall-api/src/www/{firewall_scrub.rs, firewall_scrub_edit.rs}`:
  - the list: the general settings (`scrubnodf`, `scrubrnid`, `scrub_interface_disable`),
    the rules with their interfaces, protocols and aliases described, and the POST actions
    `edit` (general settings), `apply`, `del`, `del_x`, `move` and `toggle`;
  - the edit page: GET (by `id`, `dup`, or new), the POST's validation and messages in PHP's
    order, and its write.
- Create: `ui/src/www/{firewall_scrub.tsx, firewall_scrub_edit.tsx}`, registered for
  `/firewall_scrub.php` (with `?savemsg=yes`) and `/firewall_scrub_edit.php` (`?id=`,
  `?dup=`).
- Modify: `tools/goldens/legacy.sh`, with the `"lab": "rules"` option; `legacy.cases.json`
  with the `scrub_` cases.
- Test: `crates/ferrowall-api/tests/http/legacy_firewall.rs` and the UI tests.

**Interfaces:**
- Produces: `ferrowall_model::filter_inc::{move_config_list_items, list_aliases,
  alias_description, is_specialnet, specialnets, is_portrange, is_portoralias,
  is_ipaddroralias, tos_values}`, for Tasks 2-4.

- [ ] **Step 1: Write the failing tests:**
  - `filter_inc_matches_php`: each helper over the rules lab and the edge cases its PHP
    handles (a move list that isn't an array, a non-integer target, ranges like `0:5`,
    `65535-1`, `a:b`), from `filter_inc.json`;
  - `the_scrub_pages_answer_like_php` and `scrub_saves_write_what_php_writes`, from the
    recorded `scrub_` cases: the list, each action, the edit page's GET for an `id`, a `dup`
    and a new rule, a valid save and each input error;
  - `moving_scrub_rules_orders_them_as_php_does` (Review Focus 1);
  - `apply_clears_the_markers_the_stock_gui_reads` (Review Focus 5);
  - `hostile_scrub_posts_answer_as_php_does` (Review Focus 3);
  - in the UI, `the_scrub_list_moves_toggles_and_applies` and
    `the_scrub_editor_shows_php_s_input_errors`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/firewall_scrub.php`, `?savemsg=yes`, `/firewall_scrub_edit.php`,
  `?id=0` and `?dup=0`, and the save cases with `legacy_compare.sh`. Expected: match. Then
  `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "Firewall: Normalization".

### Task 2: Schedules

**Files:**
- Create: `crates/ferrowall-api/src/www/{firewall_schedule.rs, firewall_schedule_edit.rs}`:
  - the list: each schedule with its ranges described as the page describes them (months,
    days, the week's repeating days), and the delete, refused while in use
    (`is_schedule_inuse()` over the legacy and MVC rules) with PHP's message;
  - the edit page: the name, the description and the time ranges (each a set of days or
    weekdays, a start and a stop), PHP's checks and messages in its order, the write, then
    `schedule_sort()` and `filter_configure()`.
- Create: `ui/src/www/{firewall_schedule.tsx, firewall_schedule_edit.tsx}`: the list, and the
  editor with its month calendar, day and weekday toggles, the range list and its edit and
  remove, registered for `/firewall_schedule.php` and `/firewall_schedule_edit.php` (`?id=`,
  `?dup=`).
- Modify: `legacy.cases.json` with the `schedule_` cases.
- Test: `tests/http/legacy_firewall.rs` and the UI tests.

- [ ] **Step 1: Write the failing tests:**
  - `the_schedule_pages_answer_like_php` and `schedule_saves_write_what_php_writes`: the
    list, the editor for `lab_sched`, a copy and a new one, a save with ranges on dates and
    on weekdays, and each input error (a blank, reserved or long name, a duplicate, bad times,
    no range);
  - `a_schedule_in_use_is_kept_as_php_keeps_it` (Review Focus 2);
  - `hostile_schedule_posts_answer_as_php_does` (Review Focus 3);
  - in the UI, `the_schedule_editor_builds_ranges_from_days_and_times` and
    `a_schedule_in_use_keeps_its_name`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Check the suspected PHP bug on the throwaway:** the in-use name is read-only
  only in the browser; a crafted POST may rename a schedule rules still name. If confirmed,
  add a row to `upstream-php-bugs.md`.
- [ ] **Step 5: Run every suite.** Expected: pass and clean.
- [ ] **Step 6: Parity:** the two pages and their `?id=`/`?dup=` forms, and the save cases.
  Expected: match. Then `scratch.sh reset`.
- [ ] **Step 7: Commit.** Message: "Firewall: Schedules".

### Task 3: Outbound NAT

**Files:**
- Create: `crates/ferrowall-api/src/www/{firewall_nat_out.rs, firewall_nat_out_edit.rs}`:
  - the list: the mode (automatic, hybrid, manual, disabled) and its save; the automatic
    rules for automatic and hybrid mode, from `filter_core_get_default_nat_outbound_networks()`
    and the interfaces; the manual rules with their aliases described; and the actions
    `apply`, `del`, `del_x`, `toggle_enable`, `toggle_disable`, `move` and `toggle`;
  - the edit page: GET (by `id`, `dup`, or new), the POST's checks and messages in PHP's
    order, and its write.
- Create: `ui/src/www/{firewall_nat_out.tsx, firewall_nat_out_edit.tsx}`, registered for
  `/firewall_nat_out.php` and `/firewall_nat_out_edit.php` (`?id=`, `?dup=`).
- Modify: `legacy.cases.json` with the `nat_out_` cases.
- Test: `tests/http/legacy_firewall.rs` and the UI tests.

- [ ] **Step 1: Write the failing tests:**
  - `the_outbound_pages_answer_like_php` and `outbound_saves_write_what_php_writes`: the
    list in each mode, the editor for a stored rule, a copy and a new one, a valid save, and
    each input error;
  - `outbound_bulk_actions_answer_as_php_does` (Review Focus 1);
  - `the_outbound_mode_is_saved_as_php_saves_it` (Review Focus 4);
  - `hostile_outbound_posts_answer_as_php_does` (Review Focus 3);
  - in the UI, `the_outbound_list_switches_mode_and_applies`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.** `filter_core_get_default_nat_outbound_networks()` is ported
  when it reads only the config; if it calls plugins, its answer comes from
  `ferrowall-firewall.php` instead (an action `outbound_networks`, ruled in the ledger).
- [ ] **Step 4: Check the suspected PHP bugs on the throwaway**, and add each one confirmed
  to `upstream-php-bugs.md`:
  - the mode save writes whatever `mode` was posted, unchecked;
  - `toggle_enable` sets `disabled` to `false`, which may still be stored as an element the
    rules generator reads as set;
  - `toggle_enable`/`toggle_disable` write `disabled` for any posted index, so an index that
    isn't a rule adds a partial one.
- [ ] **Step 5: Run every suite.** Expected: pass and clean.
- [ ] **Step 6: Parity:** the two pages and their forms, and the save cases. Expected: match.
  Then `scratch.sh reset`.
- [ ] **Step 7: Commit.** Message: "Firewall: Outbound NAT".

### Task 4: Settings: Advanced

**Files:**
- Create: `crates/ferrowall-api/src/www/system_advanced_firewall.rs`: the GET (every
  setting of the page, and the default state table and table entry sizes from memory), the
  POST's checks and messages in PHP's order, its writes, and its steps (`filter_configure()`,
  then the configure helper's `system_sysctl_configure()` and `system_cron_configure()`).
- Create: `ui/src/www/system_advanced_firewall.tsx`, registered for
  `/system_advanced_firewall.php` (its `#<setting>` anchors scroll to the setting, as
  `pages.json`'s entries open it).
- Modify: `legacy.cases.json` with the `advanced_firewall_` cases.
- Test: `tests/http/legacy_firewall.rs` and the UI test.

- [ ] **Step 1: Write the failing tests:**
  - `the_advanced_firewall_page_answers_like_php`: the GET, and its defaults;
  - `advanced_settings_save_and_apply_as_php_does` (Review Focus 5): a save of each group of
    settings and each input error (the numeric ones out of range or not integers);
  - `hostile_advanced_firewall_posts_answer_as_php_does` (Review Focus 3);
  - in the UI, `the_advanced_firewall_page_saves_and_shows_its_message`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** the page and its seven `#<setting>` entries in `pages.json`, and the
  save cases. Expected: match. Then `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "Firewall: Settings: Advanced".

### Task 5: The rule lookup

**Files:**
- Create: `port/files/ferrowall-firewall.php`, the sixth port helper: `lookup <rid>` builds
  the rule set as `firewall_rule_lookup.php` does and prints the redirect's target (or
  nothing); its action in `port/files/actions_ferrowall.conf`. PORT.md names it.
- Create: `crates/ferrowall-api/src/www/firewall_rule_lookup.rs`: a GET with a `rid` asks the
  helper (`configdp("ferrowall firewall lookup", [rid])`) and redirects where PHP redirects;
  anything else answers the page that closes its window.
- Modify: `legacy.cases.json` with the `rule_lookup_` cases (an automatic rule's label, a
  legacy rule's, an MVC rule's uuid, an unknown one, none).
- Test: `tests/http/legacy_firewall.rs`; the helper's own test in `port/`, as the other
  helpers have theirs.

- [ ] **Step 1: Write the failing tests:**
  - `the_rule_lookup_redirects_as_php_does`, from the recorded cases;
  - `hostile_rule_lookup_requests_answer_as_php_does` (Review Focus 3).
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite**, and the helper's test on the throwaway. Expected: pass.
- [ ] **Step 5: Parity:** `/firewall_rule_lookup.php`, `?rid=` and the two `?rid=` entries in
  `pages.json`. Expected: match.
- [ ] **Step 6: Commit.** Message: "Firewall: the rule lookup".

### Task 6: The area's parity, and the record

**Files:**
- Modify: `README.md` (Status: Firewall done; VPN next) and `PORT.md` (the sixth helper).

- [ ] **Step 1: Seed a fresh throwaway**: `scratch.sh reset`, `firewall_seed.sh rules-lab`,
  the filter, shaper and ipfw reloads and logged traffic, as part 2's Task 8 did, and deploy
  this build.
- [ ] **Step 2: Run `bin/parity.mjs`** over every Firewall entry in `pages.json`, the legacy
  `.php` pages included, then `--self-check`. Expected: match, and every change detected.
- [ ] **Step 3: Run `bin/api.mjs --set sets/firewall.json --verify-config`.** Expected: every
  call matches, and `config.xml` is unchanged.
- [ ] **Step 4: Run `bin/menu.mjs`** as `root`, `limited` and `deutsch`. Expected: 0
  differences.
- [ ] **Step 5: Commit.** Message: "Parity: Firewall" with the run's results. Push, check CI,
  then `scratch.sh reset`.
