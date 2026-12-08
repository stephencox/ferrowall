# ferrowall Firewall, part 2: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Firewall menu's rule and NAT pages work in ferrowall as in the stock GUI, with
the same API answers and the same writes to `config.xml`. The pages:
- Rules (`/ui/firewall/filter`, with its interface picker and `#interface=<name>` tabs);
- NAT: Source NAT (with its mode), Destination NAT, One-to-One and NPTv6;
- the Migration assistant (`/ui/firewall/migration`), shown while legacy rules exist.

Part 3, written when this one is done, has the legacy pages (Outbound NAT, Schedules,
Normalization, Settings: Advanced, `firewall_rule_lookup.php`) and the area's parity run.

**Architecture:** As part 1 (`2026-11-21-ferrowall-firewall-1.md`, Architecture), which this
plan extends:
- **Twins by path.**
  - `Firewall/Api/FilterBaseController.php` → `crates/ferrowall-api/src/firewall/filter_base.rs`,
    which the five rule controllers use: `filter.rs`, `source_nat.rs`, `d_nat.rs`,
    `one_to_one.rs` and `npt.rs`. Also `filter_util.rs` and `migration.rs`.
  - Volt views → `ui/src/views/firewall/filter_rule.tsx`, `nat_rule.tsx` (one page for the
    four NAT entry points, as `nat_rule.volt` is) and `firewall_migration.tsx`, each
    registered in `ui/src/pages.ts`.
- **Field types.** The rest of `Firewall/FieldTypes/*` go in
  `crates/ferrowall-model/src/fields/firewall/`, so the Filter and DNat models load. The
  container `serialize()` methods (read only by the pf rule generator, which runs in
  configd) aren't ported. `getPriority()` and the `sort_order`/`prio_group` it sets are.
- **Request state, not PHP statics.** `DNatSequenceField::$current_max_seq`,
  `ScheduleField::$schedules`, `TosField::$tos_values` and FilterRuleContainerField's
  `$ifgroups` live for one PHP request. Here they live for one model load, which is the
  same span.
- **Every rule list's automatic and legacy rows come from configd** (`filter list
  non_mvc_rules`, `filter list legacy_rules`, `filter list legacy_outbound_nat`, `filter
  rule stats`), as the PHP's do. The synthetic ones the PHP builds itself (Source NAT's
  automatic rules, Destination NAT's anti-lockout rows) are built the same way here, from
  the config: `Util::getAntiLockout()` moves into the model crate's `firewall::util`.

**Tech Stack:** As the System plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 7
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`, part 2 of 3.

## Global Constraints

- **Everything in part 1's Global Constraints applies**, including:
  - no `unsafe`, `#[allow]`, `#[expect]`, `eslint-disable` or `ts-ignore`;
  - the commit author and trailer, pushes as `stephencox`;
  - the reference VM is not written to, and recordings are made only on the throwaway;
  - the PHP is the authority, never made-up data;
  - each page is compared with the stock GUI before its commit;
  - user input reaches configd only as parameters;
  - `vtnet0` (LAN) is never relinked, deleted, or used as a parent or member;
  - nothing on the throwaway downloads, and `flushStates`, `flushSources` or an unfiltered
    kill are never sent there.
- **No rule recorded on the throwaway touches the recorder's own traffic.**
  - Filter rules match only source or destination `192.0.2.0/24` (TEST-NET-1).
  - Destination NAT rules use only destination ports 65001-65010, redirected to
    `192.0.2.0/24`. One-to-One uses external addresses in `198.51.100.0/24` (TEST-NET-2).
    NPTv6 uses `2001:db8::/32`.
  - No rule is moved before, or edited over, the anti-lockout or another automatic rule.
  - The Source NAT mode is recorded only as `automatic`, `hybrid` and `advanced`, and the
    case that sets `advanced` sets `hybrid` again before it ends. `disabled` is recorded
    as a save that the same case undoes before any apply.
- **The migration flush is recorded only on the seed's own legacy rules**, and the throwaway
  is reset after it.
- **After a session that applied rules or NAT, run `scratch.sh reset`.**
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md` (the "## Bugs" table; re-read
  the file before writing, since another session edits it too). Ported as PHP has it unless
  a ruling says otherwise.

## Review Focus

1. **Rule order.** Covered:
   - `move_rule_before` halves the gap, or renumbers the rules after the target when the
     gap is 2 or less, as PHP does, and only within the target's `prio_group`;
   - a move across prio groups, onto itself, or with an unknown uuid is refused with PHP's
     message and title, and `config.xml` doesn't change;
   - a new rule's sequence is the highest plus 100 (FilterSequenceField), Destination NAT's
     counts on within one request (DNatSequenceField), and a copy's is the highest plus 100.

   Pinned in Task 2 (`moving_a_nat_rule_renumbers_as_php_does`), Task 3
   (`new_port_forwards_number_as_php_numbers_them`) and Task 5
   (`moving_a_rule_stays_in_its_priority_group`).
2. **Which rules a tab lists.** Covered:
   - the interface filter: none (all rules), `''` (floating), one interface (with the
     groups it is a member of), a rule with `interfacenot`, a rule on several interfaces,
     and a rule with no interface;
   - the category filter, legacy rules with their fields translated, and the automatic
     rows: Source NAT's by mode, and the anti-lockout rows.

   Pinned in Task 3 (`the_source_nat_list_follows_the_mode`) and Task 5
   (`each_interface_tab_lists_the_rules_php_lists`).
3. **Hostile or malformed requests.** Covered:
   - a search phrase token that is an address reaches `filter find_table_references` as one
     parameter, and only with `show_all`;
   - a `category` that is a string, not a list;
   - `toggle_rule_log` with `2` or `;id` as the value;
   - ids that aren't uuids, unknown uuids, and a GET to a POST-only action.

   Each answers as PHP does. Pinned in Task 2 (`hostile_nat_requests_answer_as_php_does`)
   and Task 5 (`hostile_rule_requests_answer_as_php_does`).
4. **The CSV round trip.** Covered:
   - export with category names (and Rules' `overload` alias by name), without
     `sort_order` and `prio_group`;
   - import with an unknown category (dropped), an unknown `overload` alias (kept as text,
     so validation refuses it), an existing `@uuid` (updated), and a partly invalid file.

   Pinned in Task 2 (`a_nat_csv_round_trip_matches_php`) and Task 5
   (`a_rules_csv_round_trip_matches_php`).
5. **A legacy config.** Covered:
   - legacy `<nat><rule>` port forwards: `<source><address>`, `<destination><address>`,
     `associated-rule-id` and `<pass>` load into DNat, and a save rewrites only what PHP
     rewrites;
   - `snat_mode` written to `nat.outbound.mode` only when it differs;
   - the migration flush removes only `filter.rule` or `nat.outbound.rule`.

   Pinned in Task 1 (`legacy_port_forwards_load_and_save_as_php_does`), Task 3
   (`the_source_nat_mode_is_saved_where_php_saves_it`) and Task 7
   (`the_migration_flush_removes_only_legacy_rules`).

---

### Task 1: The rules and NAT field types, their validation, and the seed

**Files:**
- Create in `crates/ferrowall-model/src/fields/firewall/`, each the twin of
  `Firewall/FieldTypes/<Name>.php`:
  - `filter_rule_field.rs`: FilterRuleField and its container's `getPriority()` (floating
    200000, a group 300000 plus its sequence, an interface 400000), setting `sort_order`
    (`"%d.0%06d"`) and `prio_group` after load;
  - `source_nat_rule_field.rs` (`sort_order` at 400000);
  - `filter_sequence_field.rs` and `dnat_sequence_field.rs`;
  - `snat_mode_field.rs` (from `nat.outbound.mode`, `automatic` when invalid);
  - `schedule_field.rs`, `tos_field.rs`, `category_field.rs` and `category_map_field.rs`;
  - `network_mapped_field.rs`, `port_mapped_field.rs` and `dnat_associated_rule_field.rs`.
- Modify: `crates/ferrowall-model/src/model_rules.rs`, with:
  - `Filter::performValidation()` (rules and snatrules, npt, onetoone), with
    `TrafficShaper::fetchAllTargets()` in `trafficshaper.rs`;
  - `DNat::performValidation()`;
  - `Filter::serializeToConfig()`'s write of `nat.outbound.mode`.
- Modify: `crates/ferrowall-model/src/firewall/util.rs`, with `getAntiLockout()`,
  `aliasSummary()` and `aliasUuidToName()`.
- Modify: `tests/models.rs`: Filter and DNat leave `UNPORTED`.
- Modify: `tools/goldens/firewall_seed.sh`, with a `rules` mode, run after `lab` and `shaper_seed.sh`. Through the
  stock API, it makes:
  - Filter rules:
    - `lab_pass` (LAN, in, TCP, source `192.0.2.0/24`, destination `lab_hosts`, port
      `lab_ports`, category `lab_cat`, logged);
    - `lab_float` (floating, on LAN and WAN, block, destination `192.0.2.99`);
    - `lab_on_group` (on `lab_group`);
    - `lab_not` (`interfacenot` on WAN);
    - `lab_off` (disabled);
    - `lab_shaped` (shaper1 the `shaper_seed.sh` pipe, schedule `lab_sched`, overload
      `lab_table`).
  - Source NAT in `hybrid` mode, with `lab_snat` (WAN, source `192.0.2.0/24`, target
    `wanip`).
  - Destination NAT `lab_rdr` (WAN, TCP, destination `wanip` port 65001, target
    `192.0.2.10` port 22, `pass`).
  - One-to-One `lab_binat` (WAN, binat, `192.0.2.10` to `198.51.100.10`).
  - NPTv6 `lab_npt` (WAN, `2001:db8:1::/48` to `2001:db8:2::/48`).

  It also writes into the guest's config, as `lab` writes its legacy sections:
  - the schedule `lab_sched`;
  - a legacy outbound NAT rule, so the Migration assistant has both tabs.

  Its sections go to `crates/ferrowall-model/testdata/xml/rules_lab.xml`, not
  `firewall_lab.xml`, so part 1's replays stay as recorded.
- Create: `tools/goldens/firewall_rules.php`, run by `record.sh php`. It writes
  `testdata/goldens/firewall_rules.json`: each rule's `sort_order` and `prio_group`, the
  `nat.outbound.mode` save, and the DNat load and save of the legacy port forward.
- Re-record: `record.sh models` and `record.sh fields` with the seed present.

**Interfaces:**
- Produces: the Filter and DNat models load, validate and save as PHP does, for Tasks 2-7.
- Produces: `ferrowall_model::firewall::util::{anti_lockout, alias_summary,
  alias_uuid_to_name}` and `trafficshaper::fetch_all_targets`, for Tasks 2, 3 and 5.

- [ ] **Step 1: Write the failing tests:**
  - `model_matches_php_for_every_loadable_core_model`, with Filter and DNat loading;
  - each new type's cases in `tools/goldens/fields.php`, recorded, each with its test in
    `tests/fields.rs`;
  - `filter_validation_matches_php`: every message `Filter::performValidation()` can give.
    That's each port, family, `any`, ICMP, inversion, TCP-only and statetype check, each
    adaptive-timeout branch, the shaper pair, divert-to, reply-to with a gateway, and the
    NPT and One-to-One checks. Their text is from `record.sh fields`;
  - `dnat_validation_matches_php`, the same for DNat;
  - `rule_priorities_match_php`: the seed's `sort_order` and `prio_group`, from
    `firewall_rules.json`;
  - `legacy_port_forwards_load_and_save_as_php_does` (Review Focus 5).
- [ ] **Step 2: Run them.** Expected: fail ("class OPNsense\Firewall\FieldTypes\SNatModeField
  missing").
- [ ] **Step 3: Implement** each field from its PHP class, and the validation from Filter.php
  and DNat.php.
- [ ] **Step 4: Check the suspected PHP bugs on the throwaway**, and add each one confirmed
  to `upstream-php-bugs.md`:
  - Filter.php's adaptive-timeouts message is single-quoted around `". "`, so the message
    shows the quotes, the dot and the spaces;
  - "The adaptive timouts values must be set together." is misspelt;
  - the "Inverting destinations" message is put on `destination_net`, where the source one
    is put on `source_not`.
- [ ] **Step 5: Run every suite.** Expected: pass and clean.
- [ ] **Step 6: Commit.** Message: "Firewall: the rule and NAT field types, so Filter and
  DNat load".

### Task 2: The rule controllers' base, One-to-One and NPTv6

**Files:**
- Create: `crates/ferrowall-api/src/firewall/filter_base.rs`, the twin of
  `FilterBaseController.php`:
  - `getCategoryColors` and `getNetworks` (the interface names, `any`, `(self)` and each
    alias with `aliasSummary`);
  - the actions `listCategories` (counted over the controller's `$categorysource`),
    `listNetworkSelectOptions`, `listPortSelectOptions` (with `PortField::getWellKnown()`)
    and `apply` (`filter reload skip_alias`);
  - `moveRuleBeforeBase`, `toggleRuleLogBase`, `setCopySequence`, `downloadRulesBase` and
    `uploadRulesBase`.
- Create: `crates/ferrowall-api/src/firewall/{one_to_one.rs, npt.rs}`, each the twin of its
  controller: search (with the category filter, the colors and the alias metadata), get
  (with copy mode), set, add, del, toggle, `move_rule_before`, `toggle_rule_log`,
  `download_rules` and `upload_rules`.
- Test: `tests/http/firewall_nat.rs`.

**Interfaces:**
- Consumes: Task 1's Filter model, and part 1's `del_base_safe`, `import_csv`, the CSV
  export and `search_recordset_clauses`.
- Produces: `filter_base::{FilterBase, networks, category_colors, move_rule_before,
  toggle_rule_log, copy_sequence, download_rules, upload_rules}`, for Tasks 3 and 5.

- [ ] **Step 1: Write the failing tests:**
  - `one_to_one_and_npt_answer_like_php_in_sequence`, replaying the `http.sh
    firewall_nat_` recordings: each list, search by category, get (with
    `fetchmode=copy`), add, set, toggle, the log toggle, delete and apply;
  - `moving_a_nat_rule_renumbers_as_php_does` (Review Focus 1): a wide gap, a gap of 2,
    the first place, and an unknown uuid;
  - `hostile_nat_requests_answer_as_php_does` (Review Focus 3);
  - `a_nat_csv_round_trip_matches_php` (Review Focus 4);
  - `the_select_options_match_php`: the network and port lists over the seed's aliases.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Commit.** Message: "Firewall: the rule controllers' base, One-to-One and
  NPTv6".

### Task 3: Source NAT and Destination NAT

**Files:**
- Create: `crates/ferrowall-api/src/firewall/source_nat.rs`, the twin of
  `SourceNatController.php`:
  - `get` and `set` of `general` only (`set` saves unvalidated after validating
    `filter.general`);
  - `searchRule` by mode: the manual rules in `hybrid` and `advanced`, the automatic ones
    (`getAutomaticOutboundNatRules()`) in `automatic` and `hybrid`, and the automatic rows
    shown under any category;
  - the rule actions, as Task 2's.
- Create: `crates/ferrowall-api/src/firewall/d_nat.rs`, the twin of `DNatController.php`:
  - `setBaseHook`'s `created` and `updated` (time as `%0.2f` of now, the user, and
    `<script> made changes`), and `set`/`add` dropping a posted `created`;
  - `searchRule` sorted by sequence, with `sort_order` and `prio_group` at 400000 and the
    anti-lockout rows first;
  - `toggleRule` over `disabled` (answering `Enabled` or `Disabled`), and the other rule
    actions as Task 2's.
- Test: `tests/http/firewall_nat.rs`.

**Interfaces:**
- Consumes: Task 2's `filter_base`, and Task 1's `anti_lockout`.

- [ ] **Step 1: Write the failing tests:**
  - `source_and_destination_nat_answer_like_php_in_sequence`, replaying `http.sh
    firewall_snat_` and `firewall_dnat_`. The `updated`/`created` times and the user are
    masked, as part 1 masked live values;
  - `the_source_nat_list_follows_the_mode` (Review Focus 2): each of the four modes over the
    seed's interfaces;
  - `the_source_nat_mode_is_saved_where_php_saves_it` (Review Focus 5): a change, and a
    save without one;
  - `new_port_forwards_number_as_php_numbers_them` (Review Focus 1): two adds in one
    request's model, and an add after a delete;
  - `the_anti_lockout_rows_follow_the_web_gui_and_ssh`: HTTPS with and without the redirect,
    a set port, SSH on, and `noantilockout`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Check the suspected PHP bug on the throwaway:** the anti-lockout row's
  `%interface` reads `interfaces->$if->name`, which no interface has, so it may not be the
  interface's description. If confirmed, add a row to `upstream-php-bugs.md`.
- [ ] **Step 5: Run every suite.** Expected: pass and clean.
- [ ] **Step 6: Commit.** Message: "Firewall: Source NAT and Destination NAT".

### Task 4: The NAT pages

**Files:**
- Create: `ui/src/views/firewall/nat_rule.tsx`, the twin of `nat_rule.volt`, for the four
  entry points (`source_nat`, `d_nat`, `one_to_one`, `npt`), registered for
  `/ui/firewall/<entry point>`. It has:
  - the grid, with the category filter, the colored category labels, the alias metadata
    on networks and ports, and the automatic rows without commands;
  - the per-row commands (move before the selected rule, the log toggle, edit, clone,
    delete);
  - Import and Export CSV, and Apply (`/api/firewall/<entry point>/apply`);
  - for Source NAT, the mode form (`dialogSNatMode`), saved with Apply. The grid searches
    again when the mode changes;
  - for Destination NAT, the toggle inverted (`disabled`).
- Create: `ui/src/forms/NetworkSelect.tsx`: the network and port pickers that replace the
  dialogs' `net` and `port` fields, from `list_network_select_options` and
  `list_port_select_options`. A typed value is allowed, and a single host, network or
  `any` can't be combined with another.
- Test: `ui/src/views/firewall/nat_rule.test.tsx` and `ui/src/forms/NetworkSelect.test.tsx`.

**Interfaces:**
- Consumes: Tasks 2 and 3's API.
- Produces: `NetworkSelect` (its props `{ endpoint: string; kind: "network" | "port";
  value: string; multiple: boolean; onChange(value: string): void }`), for Task 6.

- [ ] **Step 1: Write the failing tests:**
  - `each_nat_page_lists_edits_moves_and_applies`, for each entry point;
  - `the_source_nat_mode_changes_what_is_listed`;
  - `the_network_picker_offers_aliases_networks_and_a_typed_value`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** the four NAT pages, and Tasks 2 and 3's calls in
  `sets/firewall.json`, run with `--verify-config`. Expected: match. Then
  `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "Firewall: the NAT pages".

### Task 5: Rules: the API

**Files:**
- Create: `crates/ferrowall-api/src/firewall/filter.rs`, the twin of
  `Firewall/Api/FilterController.php`:
  - `searchRule`. It builds the MVC rules and `filter list non_mvc_rules`. It filters them
    by interface (with each group the interfaces are members of) and by category. It
    translates legacy rules' fields (`getLegacyFieldMap()`) and merges `filter rule stats`
    with `show_all`. It adds the colors and the alias metadata, and expands address
    tokens through `filter find_table_references` with `show_all`. All are sorted by
    `sort_order` (`SORT_NATURAL | SORT_FLAG_CASE`);
  - `getRule` (with copy mode), `setRule`, `addRule`, `delRule`, `toggleRule` and
    `toggleRuleLog`;
  - `moveRuleBefore` within a `prio_group`, with its three refusals (title "Filter");
  - `getInterfaceList`, `downloadRules`, `uploadRules` (ignoring `sort_order` and
    `prio_group`, with `overload` by alias name) and `flushInspectCache`
    (`!filter rule stats`).
- Create: `crates/ferrowall-api/src/firewall/filter_util.rs` (`ruleStats`).
- Test: `tests/http/firewall_filter.rs`.

**Interfaces:**
- Consumes: Task 2's `filter_base`, part 1's Group model, and `search_recordset_clauses`.

- [ ] **Step 1: Write the failing tests:**
  - `the_filter_controller_answers_like_php_in_sequence`, replaying `http.sh
    firewall_filter_`: search (each interface, floating, all, by category, with
    `show_all`), get, add, set, toggle, the log toggle, the interface list, the inspect
    flush, rule stats, and apply. The stats' counters are masked;
  - `each_interface_tab_lists_the_rules_php_lists` (Review Focus 2);
  - `moving_a_rule_stays_in_its_priority_group` (Review Focus 1);
  - `hostile_rule_requests_answer_as_php_does` (Review Focus 3);
  - `a_rules_csv_round_trip_matches_php` (Review Focus 4);
  - `a_rules_search_without_configd_answers_as_php_does`: `non_mvc_rules`, `rule stats`
    and `find_table_references` each down. The MVC rules are still listed.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Check the suspected PHP bug on the throwaway:** `searchRule` passes
  `category` to `array_intersect()` without the `(array)` cast that the NAT controllers
  have, so a string category may throw. If confirmed, add a row to
  `upstream-php-bugs.md`, and answer here as PHP answers.
- [ ] **Step 5: Run every suite.** Expected: pass and clean.
- [ ] **Step 6: Commit.** Message: "Firewall: Rules, the API".

### Task 6: Rules: the page

**Files:**
- Create: `ui/src/views/firewall/filter_rule.tsx`, the twin of `filter_rule.volt`,
  registered for `/ui/firewall/filter` (with `#interface=<name>` and `#search=<phrase>`).
  It has:
  - the interface picker (`get_interface_list`: Floating, Groups, Interfaces and All
    rules). It is set from the hash on first load, and each pick is put in the hash;
  - the category filter, with each category's use count;
  - the tree. Rules are bucketed by the first digit of `sort_order` (the rule type:
    automatic, floating, group, interface) and then by category, as `responseHandler`
    buckets them. Each bucket can be collapsed, with Expand/Collapse all, and the tree can
    be turned off;
  - Inspect. It sends `show_all` and shows the evaluations, states, packets and bytes
    columns, with their refresh (`flush_inspect_cache`);
  - the per-row commands: move before, the log toggle, edit, clone, delete, and the log
    search link (`/ui/diagnostics/firewall/log#rid=...`). Automatic and legacy rules have
    only the log link and the reference link;
  - the "no rules" banner for an interface or group with none;
  - the dialog. Its advanced fields are hidden until "advanced mode" is on, as
    `getAdvancedIds()` lists them. The ICMP types show only for ICMP. The interface and
    categories of a new rule are taken from the pickers. The `net` and `port` fields use
    Task 4's `NetworkSelect`;
  - Import and Export CSV, and Apply.
- Create: `ui/src/grid/TreeGrid.tsx`: a grid over a search answer's rows, bucketed by a key
  the page gives, with collapsible bucket rows. It reuses ModelGrid's commands, toggle and
  edit dialog, so ModelGrid gains `rows?: (rows: Row[]) => Row[]` to reshape an answer
  before it is drawn.
- Test: `ui/src/views/firewall/filter_rule.test.tsx` and `ui/src/grid/TreeGrid.test.tsx`.

**Interfaces:**
- Consumes: Task 5's API, and Task 4's `NetworkSelect`.

- [ ] **Step 1: Write the failing tests:**
  - `the_rules_page_lists_each_interface_tab`;
  - `the_rules_tree_buckets_by_type_then_category`;
  - `inspect_shows_the_statistics_columns`;
  - `a_rule_is_moved_before_the_one_clicked`;
  - `a_new_rule_takes_the_picked_interface_and_categories`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/firewall/filter`, `#interface=lan`, `#interface=lo0` (the
  page with no tab), the floating and group tabs, and Task 5's calls, with
  `--verify-config`. Expected: match. Then `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "Firewall: Rules, the page".

### Task 7: The Migration assistant

**Files:**
- Create: `crates/ferrowall-api/src/firewall/migration.rs`, the twin of
  `MigrationController.php`:
  - `countRules`, `downloadRules` (`filter list legacy_rules`);
  - `countOutbound`, `downloadOutbound` (`filter list legacy_outbound_nat`);
  - `flush` and `flushOutbound`, each through `throwReadOnly` and ConfigMaintenance's
    `delItem`, then a save.
- Create: `ui/src/views/firewall/firewall_migration.tsx`, registered for
  `/ui/firewall/migration`: a tab per kind with rules, each showing its count, the
  download, and the remove (asked first, with PHP's wording). Afterwards it goes on to
  `/ui/firewall/filter/` or `/ui/firewall/source_nat/`.
- Modify: `tools/parity/pages.json`: add `/ui/firewall/migration`.
- Test: `tests/http/firewall_migration.rs` and the UI test.

- [ ] **Step 1: Write the failing tests:**
  - `the_migration_controller_answers_like_php_in_sequence`, replaying `http.sh
    firewall_migration_`;
  - `the_migration_flush_removes_only_legacy_rules` (Review Focus 5): the config after
    each flush is PHP's recorded one;
  - in the UI, `the_migration_page_shows_a_tab_per_kind_with_rules`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/firewall/migration` and its calls. Expected: match. Then
  `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "Firewall: the Migration assistant".

### Task 8: The part's parity, and the record

**Files:**
- Modify: `README.md` (Status: Firewall Rules and NAT done, 48 of 59 models; the legacy
  pages next).
- Modify: `PORT.md`, if any task read a file directly.

- [ ] **Step 1: Seed a fresh throwaway.** Run `scratch.sh reset`, then `firewall_seed.sh
  lab`, `shaper_seed.sh` and `firewall_seed.sh rules`, and deploy this build.
- [ ] **Step 2: Run `bin/parity.mjs`** over parts 1 and 2's pages in `pages.json` (every
  Firewall entry but the legacy `.php` pages, which are part 3). Then run `--self-check`.
  Expected: match, and every change detected.
- [ ] **Step 3: Run `bin/api.mjs --set sets/firewall.json --verify-config`.** Expected: every
  call matches, and `config.xml` is unchanged.
- [ ] **Step 4: Run `bin/menu.mjs`** as `root`, `limited` and `deutsch`, with the Migration
  and Outbound entries the seed's legacy rules bring. Expected: 0 differences.
- [ ] **Step 5: Commit.** Message: "Parity: Firewall part 2" with the run's results. Push,
  check CI, then `scratch.sh reset`.
