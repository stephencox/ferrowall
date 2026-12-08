# ferrowall Firewall, part 1: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Firewall menu's object, diagnostics and shaper pages work in ferrowall as in
the stock GUI, with the same API answers and the same writes to `config.xml`. The pages:
- Aliases (the list, its editor at `/ui/firewall/alias/index/<name>`, import and export,
  GeoIP settings), Categories and Groups;
- Diagnostics: Aliases, States, Sessions and Statistics;
- Log Files: General, Live View, Overview and Plain View;
- Shaper: Pipes, Queues, Rules and Status.

The rest of the area comes in two later plans, each written when the one before it is done:
- **Part 2: Rules and NAT.** Rules (`/ui/firewall/filter`, with its interface tabs), Source
  NAT, Destination NAT, One-to-One, NPTv6, and the rules migration. They use this part's
  alias, category and group fields, and the Filter and DNat models.
- **Part 3: the legacy pages and the area's parity run.** These are:
  - Outbound NAT (`firewall_nat_out.php` and its edit page);
  - Schedules and Normalization (`firewall_schedule.php`, `firewall_scrub.php` and their
    edit pages);
  - Settings: Advanced (`system_advanced_firewall.php`);
  - `firewall_rule_lookup.php`.

**Architecture:** As the System and Interfaces plans (`2026-11-18-ferrowall-system-1.md` and
`2026-11-21-ferrowall-interfaces-1.md`, Architecture), which this plan extends:
- **Twins by path.**
  - `Firewall/Api/<Name>Controller.php` → `crates/ferrowall-api/src/firewall/<name>.rs`
    (`AliasUtilController` → `alias_util.rs`).
  - `Diagnostics/Api/FirewallController.php` → `src/diagnostics/firewall.rs`.
  - `TrafficShaper/Api/*` → `src/trafficshaper/`.
  - Volt views → `ui/src/views/firewall/<name>.tsx`, `ui/src/views/diagnostics/fw_*.tsx`
    and `ui/src/views/trafficshaper/{index,statistics}.tsx`, each registered in
    `ui/src/pages.ts`. Statistics is the existing `views/diagnostics/treeview.tsx` with the
    controller's tabs. General and Plain View are the existing log page, with `firewall`
    and `filter` added to `SYSTEM_LOGS`.
- **Field types.** `Firewall/FieldTypes/*` live in
  `crates/ferrowall-model/src/fields/firewall/`. This part needs only the ones that Alias
  and Group use. Category and TrafficShaper already load.
- **Every page here reaches the system through configd**, as its PHP does: no helper
  script, no `pluginctl`, no state file. The few files the PHP reads directly are read the
  same way, and listed in PORT.md's "What ferrowall reads directly":
  - `static_aliases/core.json`;
  - the contrib `iana/tzdata-iso3166.tab` and `tzdata-zone.tab` (AppState `contrib_dir`).
- **References are found in the raw config, as the models find them.**
  - `Alias::whereUsed`, `refactor` and `searchConfig` walk the sections that
    `getAliasSource()` lists. Category's and Group's `ruleIterator()` do the same with
    theirs.
  - These sections include the MVC Filter ones (`OPNsense/Firewall/Filter/...`), read as
    plain config. So part 1 needs no Filter model.

**Tech Stack:** As the System plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 7
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`, part 1 of 3. The split puts
the objects first because part 2's Filter and NAT models refer to them by field type.

## Global Constraints

- **Everything in the System and Interfaces plans' Global Constraints applies:**
  - no `unsafe`, `#[allow]`, `#[expect]`, `eslint-disable` or `ts-ignore`;
  - the commit author and trailer, pushes as `stephencox`;
  - the reference VM is not written to, and recordings are made only on the throwaway;
  - the PHP is the authority, never made-up data;
  - each page is compared with the stock GUI before its commit;
  - user input reaches configd only as parameters, and nothing builds a filesystem path
    from a request value;
  - `vtnet0` (LAN) is never relinked, deleted, or used as a parent or member.
- **Nothing on the throwaway downloads.**
  - The `url` and `urltable` aliases the seed and cases make point only at
    `https://192.0.2.1/...`. TEST-NET-1 never answers, so `filter refresh_aliases` fetches
    nothing.
  - No `asn` alias is applied there. Its checks are recorded as saves that the same case
    deletes before any reconfigure.
  - `/api/firewall/alias/update` (`filter update geoip|bogons`) is never sent to the
    throwaway. Its two answers come from the PHP source and the fake configd.
- **Nothing on the throwaway cuts the recorder's own connection.**
  - `flushStates`, `flushSources` and an unfiltered kill are never sent there. Their
    answers come from the PHP source and the fake configd.
  - Recorded kills use a filter that matches no state (`192.0.2.99`).
  - Shaper pipes are 1000 Mbit/s, and shaper rules match only source `192.0.2.0/24` on LAN,
    so no real traffic is shaped.
- **After a session that applied aliases, groups or the shaper, run `scratch.sh reset`.**
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md` (the "## Bugs" table; re-read
  the file before writing, since another session edits it too). Ported as PHP has it unless
  a ruling says otherwise.

## Review Focus

1. **Deleting an object in use.** Covered: an alias in a rule, a NAT rule, a scrub rule or
   another alias; a category on a rule; a group that is a rule's interface.
   - Each delete is refused with PHP's message (for an alias, `[reference] description`
     per use, escaped as `htmlspecialchars` does).
   - `config.xml` doesn't change.
   - A delete of several aliases at once stops at the first one in use and deletes none.
   - Pinned in Task 2 (`an_alias_in_use_is_not_deleted`) and Task 4
     (`a_category_or_group_in_use_is_not_deleted`).
2. **Renaming something rules refer to.** An alias, category or group renamed in the
   editor has every reference rewritten in the same save, as `refactor()` does: legacy
   filter, NAT and scrub rules, the MVC Filter sections, and other aliases' content. Nothing
   else changes. Pinned in Task 2 (`renaming_an_alias_rewrites_every_reference`) and Task 4
   (`renaming_a_category_or_group_rewrites_its_rules`).
3. **Shell and pf characters from the request.** Covered:
   - alias content with `;`, `$(id)`, a newline, `{` or `<`;
   - a table name in Diagnostics: Aliases such as `../x`, `lab hosts` or an unknown name;
   - an address with spaces;
   - a states filter with quotes.

   The content is refused by AliasContentField with PHP's message. Every name, address and
   filter reaches configd as one parameter, after PHP's `SanitizeFilter` where the PHP has
   one. Pinned in Task 2 (`hostile_alias_content_is_refused_as_php_refuses_it`), Task 5
   (`a_table_name_reaches_configd_as_one_parameter`) and Task 6
   (`a_states_filter_reaches_configd_sanitized`).
4. **An alias import that is malformed or collides.** Covered: missing `aliases.alias`, a
   name that is a static or internal alias, a nested alias that doesn't exist, a duplicate
   inside the file, an existing name, and a partly invalid file. Each answers PHP's
   counts and messages. Nothing is saved unless every alias validates, as `importAction`
   does. Pinned in Task 3 (`an_import_saves_all_or_nothing_as_php_does`).
5. **A backend step that fails.** Covered: `filter refresh_aliases` with messages,
   `shaper reload` or `ipfw reload` not answering `OK`, and configd down for the states
   and log reads. Each gives PHP's answer: the UserException's message and title, a
   `status` with the step's text, or `failed`. The saved config stays saved. Pinned in
   Task 2 (`a_failed_alias_refresh_reports_its_messages`), Task 6
   (`a_states_read_without_configd_answers_as_php_does`) and Task 8
   (`a_failed_shaper_reload_reports_its_step`).

---

### Task 1: Firewall field types, dynamic aliases, and the seed

**Files:**
- Create in `crates/ferrowall-model/src/fields/firewall/`, each the twin of
  `Firewall/FieldTypes/<Name>.php`:
  - `alias_content_field.rs`: the per-type validators (port, ASN, host, nested alias,
    network, partial IPv6 network, country, partial MAC, groups) with PHP's messages and
    order, `getSeparatorChar`, and the country codes from the contrib files;
  - `alias_field.rs`;
  - `alias_name_field.rs`: the reserved names, the static and dynamic aliases, and the
    pf-name rules;
  - `group_field.rs`, `group_name_field.rs` and `interface_field.rs`.
- Create in `crates/ferrowall-model/src/firewall/`:
  - `dynamic_aliases.rs`, the twins of
    `DynamicAliases/{StaticAliases,InterfaceNetworkAliases,CaptivePortalAliases}.php`;
  - `alias.rs` with `aliasIterator`, `getByName`, `whereUsed`, `refactor`, `searchConfig`
    (over `getAliasSource()`) and `performValidation()`;
  - `category.rs` (`isUsed`, `refactor`, `sync`) and `group.rs` (`whereUsed`, `refactor`),
    each over its own `ruleIterator()`.
- Create: `tools/goldens/firewall_refs.php`, run by `record.sh php`, which writes
  `crates/ferrowall-model/testdata/goldens/firewall_refs.json`: the models' answers and
  resulting configs over the seeded config.
- Modify:
  - `fields/mod.rs`, so that `.\` names resolve for `OPNsense\Firewall`;
  - `model_rules.rs`, with Alias's `performValidation()`;
  - `tests/models.rs`: Alias and Group leave `UNPORTED`, and the expected count follows.
- Create `tools/goldens/firewall_seed.sh`. It makes these through the stock GUI's own API
  on the throwaway, then copies their sections into `testdata/xml/lab.in.xml`:
  - an alias of each type but `internal` and `asn`: `lab_hosts` (host),
    `lab_nets` (network, v4 and v6), `lab_ports` (port, with a range), `lab_nested`
    (`lab_hosts,lab_nets`), `lab_macs` (mac), `lab_url` and `lab_table`
    (`https://192.0.2.1/...`), `lab_geo` (geoip `NZ`), `lab_group6` (dynipv6host),
    `lab_admins` (authgroup) and `lab_netgroup` (networkgroup);
  - a category `lab_cat`, and a group `lab_group` with member `lan`;
  - one MVC filter rule (`/api/firewall/filter/add_rule`) on `lab_group`, with source
    `lab_hosts` and category `lab_cat`;
  - a logged block rule `lab_block_log` (floating, outbound, destination `192.0.2.99`),
    so Task 7's log has lines the guest makes itself. The legacy references (a `<filter><rule>`, a
    `<nat><rule>` and a scrub rule using `lab_ports`) are written into the guest's config
    by the seed, as `interfaces_seed.sh interfaces-lab` writes its sections.
- Re-record: `record.sh models` and `record.sh fields` with the seed present.

**Interfaces:**
- Produces: the Alias and Group models load, validate and save as PHP does, for Tasks 2-5.
- Produces: `ferrowall_model::firewall::alias::{Alias, where_used, refactor}`, and the same
  for Category and Group (`category::{is_used, refactor}`, `group::{where_used,
  refactor}`), for Tasks 2 and 4.

- [ ] **Step 1: Write the failing tests:**
  - `model_matches_php_for_every_loadable_core_model`, with Alias and Group loading;
  - each new type's cases in `tools/goldens/fields.php`, recorded, each with its test in
    `tests/fields.rs` (`alias_content_field_matches_php` and so on). The
    AliasContentField cases cover every type's validator, including the hostile content
    of Review Focus 3;
  - `where_used_and_refactor_match_php`: the seed's references, from
    `firewall_refs.json`, for `whereUsed('lab_hosts')`, `whereUsed('lab_ports')`, the
    category's `isUsed`, the group's `whereUsed`, and each `refactor()`'s resulting
    config.
- [ ] **Step 2: Run them.** Expected: fail ("class OPNsense\Firewall\FieldTypes\AliasField
  missing").
- [ ] **Step 3: Implement** each field from its PHP class, and the model code from Alias.php,
  Category.php and Group.php.
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Commit.** Message: "Firewall: the alias and group field types, so their models
  load".

### Task 2: Aliases: the list, the editor and Apply

**Files:**
- Create: `crates/ferrowall-api/src/firewall/{mod.rs, alias.rs}`, the twin of
  `Firewall/Api/AliasController.php`. Actions:
  - `searchItem` (with the category filter and the dynamic aliases), `getItem`,
    `setItem`, `addItem`;
  - `delItem` (a comma list; refused at the first alias in use), `toggleItem`,
    `getAliasUUID`;
  - `listCategories`, `listCountries`, `listUserGroups`, `listNetworkAliases`;
  - `reconfigure`: in this order, `filter reload skip_alias`,
    `template reload OPNsense/Filter`, then `filter refresh_aliases`, whose `messages`
    raise a UserException with the title "Alias". Then `cron restart` detached.
- Create: `ui/src/views/firewall/alias.tsx` (grid, the editor dialog with the content
  widget per type, the category filter, Apply), registered for `/ui/firewall/alias` and
  `/ui/firewall/alias/index/<name>` (which opens that alias, as `indexAction($selected)`).
- Create: `tools/parity/sets/firewall.json`, which grows with each task.
- Test: `tests/http/firewall_alias.rs` and the UI tests.

**Interfaces:**
- Consumes: Task 1's Alias model and `where_used`/`refactor`.
- Produces: `firewall::routes(api: &mut Endpoints)`, called from `lib.rs`'s `endpoints()`,
  which Tasks 3-5 add to.

- [ ] **Step 1: Write the failing tests:**
  - `the_alias_controller_answers_like_php_in_sequence`, replaying the `http.sh
    firewall_alias_` recordings: search (all, by category), get, add of each type, set,
    toggle, the lists, `getAliasUUID`, reconfigure;
  - `an_alias_in_use_is_not_deleted` (Review Focus 1). This covers `lab_hosts`,
    `lab_ports` and `lab_nested`'s member, and `lab_hosts,lab_macs` together, which
    deletes neither. The messages are PHP's recorded ones, and the config is unchanged;
  - `renaming_an_alias_rewrites_every_reference` (Review Focus 2): the recorded config after
    renaming `lab_hosts`;
  - `hostile_alias_content_is_refused_as_php_refuses_it` (Review Focus 3);
  - `a_failed_alias_refresh_reports_its_messages` (Review Focus 5): the fake configd
    answers `filter refresh_aliases` with `{"messages":["x"]}`. The answer is PHP's
    UserException (`{"errorMessage":"x","errorTitle":"Alias"}`), and the save stays saved;
  - in the UI, `the_alias_page_lists_edits_and_applies`, and
    `the_alias_editor_shows_the_content_widget_for_each_type`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/firewall/alias`, `/ui/firewall/alias/index/lab_hosts`, and
  their calls in `sets/firewall.json` run with `--verify-config`. Expected: match.
- [ ] **Step 6: Commit.** Message: "Firewall: Aliases, the list, the editor and Apply".

### Task 3: Aliases: import, export, GeoIP and table sizes

**Files:**
- Modify: `crates/ferrowall-api/src/firewall/alias.rs`:
  - `export` (the JSON download, as PHP names and fills it);
  - `import` (all or nothing; `existing` and `new` counts; the uuid mapping for nested
    aliases; `internal` skipped; validation messages keyed as PHP keys them);
  - `getGeoIP` (the settings, the `usages` count, `subscription` from the firmware mirror,
    and `filter geoip stats` merged in), and the model's `set` for the GeoIP URL;
  - `getTableSize` (`filter diag table_size`);
  - `update` (`filter update` with `geoip` or `bogons` only; any other action answers
    "Error updating action").
- Modify: `ui/src/views/firewall/alias.tsx`: the import and export buttons, the GeoIP
  settings tab, and the table-size warning.
- Test: `tests/http/firewall_alias.rs` and the UI tests.

- [ ] **Step 1: Write the failing tests:**
  - `alias_export_and_geoip_answer_like_php`, replaying `http.sh firewall_alias_io_`;
  - `an_import_saves_all_or_nothing_as_php_does` (Review Focus 4): one recorded import per
    case named there. For each, the answer and the resulting config are PHP's;
  - `the_alias_update_runs_only_its_two_actions`: `geoip` and `bogons` each send one
    `filter update '<action>'`; `x`, a GET and an empty action send nothing and answer
    PHP's failure. The answers come from the PHP source, since the throwaway never runs
    them;
  - in the UI, `the_alias_page_imports_exports_and_saves_geoip`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** the alias page's GeoIP tab, and the import and export calls in
  `sets/firewall.json`. Expected: match.
- [ ] **Step 6: Commit.** Message: "Firewall: Aliases, import, export, GeoIP and table sizes".

### Task 4: Categories and Groups

**Files:**
- Create: `crates/ferrowall-api/src/firewall/{category.rs, group.rs}`.
  - Category:
    - `searchItem($add_empty)`, with the used flag and the empty row PHP adds;
    - `getItem`, `setItem`, `addItem`;
    - `delItem`, refused with "Cannot delete a category which is still in use." (title
      "Category in use");
    - `download` and `upload` (CSV, as the base controller's import);
    - a rename through `refactor()`.
  - Group:
    - `searchItem`, `getItem`, `addItem`;
    - `setItem`, which runs `interface invoke registration` when PHP does;
    - `delItem`, refused with "Cannot delete group. Currently in use by %s" and the uses;
    - `reconfigure`: `interface invoke registration`, then `filter reload skip_alias`;
    - a rename through `refactor()`.
- Create: `ui/src/views/firewall/{category,group}.tsx`, registered for
  `/ui/firewall/category` and `/ui/firewall/group`.
- Test: `tests/http/firewall_category.rs`, `tests/http/firewall_group.rs` and the UI tests.

- [ ] **Step 1: Write the failing tests:**
  - `the_category_controller_answers_like_php_in_sequence` and
    `the_group_controller_answers_like_php_in_sequence`, replaying `http.sh
    firewall_category_` and `firewall_group_`;
  - `a_category_or_group_in_use_is_not_deleted` (Review Focus 1);
  - `renaming_a_category_or_group_rewrites_its_rules` (Review Focus 2): the recorded
    configs after renaming `lab_cat` and `lab_group`;
  - `a_category_upload_answers_like_php`: a valid file, a row with a bad colour, and a
    duplicate name;
  - in the UI, `the_category_and_group_pages_list_edit_and_apply`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/firewall/category`, `/ui/firewall/group` and their calls.
  Expected: match.
- [ ] **Step 6: Commit.** Message: "Firewall: Categories and Groups".

### Task 5: Diagnostics: Aliases

**Files:**
- Create: `crates/ferrowall-api/src/firewall/alias_util.rs`, the twin of
  `AliasUtilController.php`:
  - `aliases` (`filter list tables`, with the descriptions and types from the model);
  - `list` (`filter list table`, the search and paging as PHP does them in PHP);
  - `flush` and `delete` (`filter delete table`);
  - `add` (`filter add table`). For an alias that isn't loaded yet, `delete` and `add`
    first run `template reload OPNsense/Filter`, as PHP does;
  - `findReferences` (`filter find_table_references`, with the address checked as PHP
    checks it).
- Create: `ui/src/views/firewall/alias_util.tsx`, registered for `/ui/firewall/alias_util/`
  and `/ui/firewall/alias_util/<name>`.
- Test: `tests/http/firewall_alias_util.rs` and the UI tests.

- [ ] **Step 1: Write the failing tests:**
  - `the_alias_util_controller_answers_like_php_in_sequence`, replaying `http.sh
    firewall_alias_util_`. Its configd answers are recorded on the throwaway: the
    tables, `lab_hosts`'s entries, an add, a delete, a flush, and the references to
    `192.0.2.10`;
  - `a_table_name_reaches_configd_as_one_parameter` (Review Focus 3): `../x`, `lab hosts`,
    `x;id` and an unknown name. Each is one escaped parameter or PHP's refusal, and none
    is ever a path;
  - in the UI, `the_alias_tables_page_lists_adds_deletes_and_flushes`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/firewall/alias_util/` and its calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Firewall: Diagnostics: Aliases".

### Task 6: Diagnostics: States and Sessions

**Files:**
- Create: `crates/ferrowall-api/src/diagnostics/firewall.rs`, the twin of
  `Diagnostics/Api/FirewallController.php` (this task's actions):
  - `queryStates` (`filter list states` with the phrase, the page and the rule id, as PHP
    sanitises and passes them);
  - `queryPfTop` (`filter diag top`, searched, sorted and paged in PHP's way);
  - `delState` (`filter kill state`, with the ids sanitised as `hexval`);
  - `killStates` (only with a filter or a rule id, else `failed`);
  - `flushStates`, `flushSources`, `listRuleIds`, and `pfStates` (`filter diag
    state_size`).
- Create: `ui/src/views/diagnostics/{fw_states,fw_pftop}.tsx`, registered for
  `/ui/diagnostics/firewall/states` and `/ui/diagnostics/firewall/pf_top`.
- Test: `tests/http/diagnostics_firewall.rs` and the UI tests.

**Interfaces:**
- Produces: `diagnostics::firewall`'s routes, which Task 7 adds to.

- [ ] **Step 1: Write the failing tests:**
  - `the_states_and_sessions_answer_like_php`, replaying `http.sh diagnostics_firewall_`:
    the states (all, by phrase, by rule id, page 2), pftop (sorted and searched), a kill
    with filter `192.0.2.99`, a `delState` of a recorded id, and the rule ids;
  - `flush_and_unfiltered_kill_answer_as_the_php_source_says`: answered from the fake
    configd, since the throwaway never runs them. Each POST sends its one action; each GET
    and each empty kill sends nothing and answers `failed`;
  - `a_states_filter_reaches_configd_sanitized` (Review Focus 3);
  - `a_states_read_without_configd_answers_as_php_does` (Review Focus 5);
  - in the UI, `the_states_page_searches_and_kills` and `the_sessions_page_sorts`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** both pages and their read calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Firewall: Diagnostics: States and Sessions".

### Task 7: Diagnostics: Statistics, and the Log Files

**Files:**
- Modify: `crates/ferrowall-api/src/diagnostics/firewall.rs`:
  - `pfStatistics($section)` (`filter diag info`);
  - `log` (`filter read log` with the limit and digest);
  - `streamLog` (`filter stream log`, through the existing configd stream and SSE answer
    in `diagnostics/log.rs`);
  - `logFilters` (the interface names and the rule labels the page filters by);
  - `stats`: the Overview's aggregation of `filter read log` by action, interface,
    protocol, source and destination, ported line for line.
- Create: `ui/src/views/diagnostics/{fw_log,fw_stats}.tsx`, registered for
  `/ui/diagnostics/firewall/log` and `/ui/diagnostics/firewall/stats`. Register
  `/ui/diagnostics/firewall/statistics` as the tree view with
  `FirewallController::statisticsAction`'s tabs. Add `firewall` and `filter` to
  `SYSTEM_LOGS` in `ui/src/pages.ts`.
- Test: `tests/http/diagnostics_firewall.rs` and the UI tests.

- [ ] **Step 1: Write the failing tests:**
  - `the_statistics_and_log_answer_like_php`, replaying `http.sh diagnostics_firewall_log_`
    and `_info_`. The log is recorded after the guest runs
    `nc -z -w1 192.0.2.99 9` a few times (an `http.sh` `guest` step), which
    `lab_block_log` blocks and logs;
  - `the_log_stream_relays_configd_as_sse`, against the fake configd's stream;
  - `the_overview_counts_as_php_counts`: `stats` over the recorded log, against PHP's
    recorded answer;
  - `the_firewall_log_scopes_answer_like_php`: `/api/diagnostics/log/core/firewall` and
    `.../filter`, search and download;
  - in the UI, `the_live_view_filters_and_pauses`, `the_overview_charts_the_counts` and
    `the_statistics_tabs_show_each_section`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** the Statistics, Live View, Overview, General and Plain View pages.
  Expected: match.
- [ ] **Step 6: Commit.** Message: "Firewall: Diagnostics: Statistics, and the Log Files".

### Task 8: Shaper

**Files:**
- Create: `crates/ferrowall-api/src/trafficshaper/{mod.rs, settings.rs, service.rs}`.
  - Settings: the pipes, queues and rules (`get`, `set`, `add` and `del`, plus `toggle` for
    pipes and queues, and `search`). Also `add`'s new pipe and queue numbers as the model
    makes them, the delete of a pipe or queue that rules use (as PHP does it), and
    `download` and `upload` for pipes and queues.
  - Service:
    - `reconfigure`: `template reload OPNsense/Shaper`, `template reload OPNsense/IPFW`,
      `shaper reload`, then `ipfw reload`. Each of the last two must answer `OK`, else
      PHP's `status`;
    - `flushreload`: `ipfw flush`, `shaper reload`, `ipfw reload`;
    - `statistics`: `shaper stats`, shaped as PHP shapes it.
- Create: `ui/src/views/trafficshaper/{index,statistics}.tsx`, registered for
  `/ui/trafficshaper` (with its `#pipes`, `#queues` and `#rules` tabs) and
  `/ui/trafficshaper/service/statistics`.
- Test: `tests/http/trafficshaper.rs` and the UI tests.

- [ ] **Step 1: Write the failing tests:**
  - `the_shaper_answers_like_php_in_sequence`, replaying `http.sh trafficshaper_`: a pipe,
    a queue on it, and a rule (source `192.0.2.0/24` on LAN). Then their edits, toggles,
    searches, the CSV round trip, reconfigure and statistics;
  - `a_failed_shaper_reload_reports_its_step` (Review Focus 5): `shaper reload`, then
    `ipfw reload`, each answering `ERR`. The status is PHP's, and the config stays saved;
  - in the UI, `the_shaper_tabs_list_edit_and_apply` and `the_shaper_status_lists_pipes`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** the four Shaper pages and their calls. Expected: match. Then
  `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "Firewall: the Shaper".

### Task 9: The part's parity, and the record

**Files:**
- Modify: `README.md` (Status: the Firewall objects, diagnostics and shaper done; Rules and
  NAT next).
- Modify: `PORT.md` ("What ferrowall reads directly": `static_aliases/core.json` and the
  contrib tz files).
- Modify: `tools/parity/pages.json`: add `/ui/firewall/alias/index/lab_hosts` and
  `/ui/firewall/alias_util/lab_hosts` if Tasks 2 and 5 didn't.

- [ ] **Step 1: Seed a fresh throwaway**, using `scratch.sh reset`, then `firewall_seed.sh`,
  and deploy this build.
- [ ] **Step 2: Run `bin/parity.mjs`** over this part's pages in `pages.json` (the Firewall
  entries but `/ui/firewall/{filter,source_nat,d_nat,one_to_one,npt}` and the legacy
  `.php` pages, which are parts 2 and 3). Then run `--self-check`. Expected: match, and
  every change detected.
- [ ] **Step 3: Run `bin/api.mjs --set sets/firewall.json --verify-config`.** Expected: every
  call matches, and `config.xml` is unchanged.
- [ ] **Step 4: Run `bin/menu.mjs`** as `root`, `limited` and `deutsch`. Expected: 0
  differences.
- [ ] **Step 5: Commit.** Message: "Parity: Firewall part 1" with the run's results. Push,
  check CI, then `scratch.sh reset`.
