# ferrowall Services, part 1: Unbound DNS: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The DNS pages work in ferrowall as in the stock 26.7.10 GUI, with the same API
answers and the same writes to `config.xml`:
- Services › Unbound DNS: General (`/ui/unbound/general`), Overrides (`/ui/unbound/overrides`:
  host overrides with their aliases as child rows, CSV export and import), Advanced
  (`/ui/unbound/advanced`), Access Lists (`/ui/unbound/acl`), Blocklists
  (`/ui/unbound/dnsbl/index`), Query Forwarding (`/ui/unbound/forward`), DNS over TLS
  (`/ui/unbound/dot`), Statistics (`/ui/unbound/stats`), Log File
  (`/ui/diagnostics/log/core/resolver`);
- Reporting › Unbound DNS (`/ui/unbound/overview`: the query charts, top domains, the query
  log, the blocklist quick actions);
- Services › OpenDNS (`/services_opendns.php`, legacy).

That is 11 of the 78 pages ferrowall doesn't serve yet, and the Unbound model, one of the 6
unported core models.

Services comes in three plans:
- **Part 1 (this plan): Unbound DNS**, with OpenDNS and the resolver log.
- Part 2: DHCP. Kea (Control Agent, DDNS, DHCPv4, DHCPv6, both lease pages), Dnsmasq (its
  seven settings tabs and leases), DHCP relay and Router Advertisements, with their logs;
  the KeaDhcpv4, KeaDhcpv6, Dnsmasq and Radvd models.
- Part 3: the rest and the area's parity run. NTP (`services_ntpd*.php` and status), Monit
  (settings and status), Intrusion Detection (administration, policies, the suricata log;
  the IDS model), captive portal (zones, sessions, vouchers, the portal log, the user
  portal); then every Services page, set and menu.

**Architecture:** As VPN part 3 (`2026-12-02-ferrowall-vpn-3.md`), on 26.7.10:
- **Twins by path.**
  - `Unbound/Api/<Name>Controller.php` → `crates/ferrowall-api/src/unbound/<name>.rs`
    (`settings.rs`, `service.rs`, `diagnostics.rs`, `overview.rs`).
  - `Unbound/FieldTypes/*` → `crates/ferrowall-model/src/fields/unbound/`
    (`unbound_interface_field.rs`, `alias_reflector.rs`); `Unbound.php`'s own code →
    `crates/ferrowall-model/src/unbound.rs`.
  - Volt views → `ui/src/views/unbound/<name>.tsx`, each registered in `ui/src/pages.ts`;
    `services_opendns.php` → `crates/ferrowall-api/src/www/services_opendns.rs` and
    `ui/src/www/services_opendns.tsx`.
- **Every page reaches the system through configd**, as its PHP does: `unbound stats`,
  `unbound dumpcache|dumpinfra|listlocaldata|listlocalzones|listinsecure`, `unbound qstats
  rolling|clients|totals|details|query|reset`, `unbound dnsbl`, `unbound dnsblquick`,
  `unbound domain test`, `system list nameservers`, `service list`, `dns reload`,
  `dhcpd restart`, and the service base's `template reload OPNsense/Unbound/*` and `unbound
  start|stop|restart|status`.
- **AliasReflector edits another list of the model.** A host override's `aliases` field is
  volatile: its value is built after loading from the `aliases.alias` items that point at the
  host, and setting it adds and deletes those items. ferrowall does this in two places:
  - `Model::load` runs `unbound::init(&mut root)` for `OPNsense\Unbound\Unbound`, as it runs
    `network_interface::init` today: each host's `aliases` gets its items' names
    (`actionPostLoadingEvent()`), and that value is remembered as the field's loaded value;
  - `model_rules::derive` runs `unbound::reflect_aliases(root)`: for each host whose
    `aliases` differs from its loaded value, the items to delete and to add, as
    `AliasReflector::setValue()` computes them. The controller base already calls `derive`
    before validating and saving (VPN part 2), so the new items are validated and saved with
    the host, as PHP's are.
- **Forward and DNS over TLS share one list.** `SettingsController::__call()` sends every
  `*Dot*` action to its `*Forward*` twin with `type` = `dot`. ferrowall routes the six
  `*_dot` actions to the forward handlers with a `ForwardType::Dot` argument, and answers an
  unknown action under `settings` as `__call()` does (it returns nothing; record what the
  box answers).
- **Charts without a chart library.** The overview's line and donut charts are SVG drawn by
  two shared components, `ui/src/charts/LineChart.tsx` and `ui/src/charts/Donut.tsx`. The
  donut moves there from `ui/src/views/diagnostics/fw_stats.tsx`.
- **A grid with child rows.** `ModelGrid` gets `children?: (row: Row) => Row[]`: a row with
  children gets an expand control in the `tree` column, the children are drawn under it with
  their own commands, and the expanded rows are remembered per grid in `localStorage`
  (opnsense_bootgrid.js's `rememberTree`).

**Tech Stack:** As the earlier area plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 9
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md` (Services), part 1 of 3.
Reporting › Unbound DNS is item 11's menu, but its page and controller are Unbound's own
(`Unbound/OverviewController`, the Unbound model's stats switch and blocklists), so it is
carried here; Reporting's own pages (Health, Insight, NetFlow, Traffic) stay with item 11.

## Global Constraints

- **Everything in VPN part 3's Global Constraints applies**, including:
  - no `unsafe`, `#[allow]`, `#[expect]`, `eslint-disable`, `ts-ignore` or other lint
    bypass (shellcheck directives included);
  - the commit author and trailer, and pushes as `stephencox`;
  - recordings only on the throwaway (`scratch.sh`, SSH 10122), never the reference VM;
  - the PHP is the authority, never made-up data;
  - each page is compared with the stock GUI before its commit;
  - user input reaches configd only as quoted parameters.
- **26.7.10 is the target.** Copies, recordings and parity are from the 26.7.10 golden
  (`golden-2026-12-03`); the parity procedure is `tools/release/README.md` step 6 (its
  states, `--php`/`--rust` 10540/10544, `--ssh-port 10122`).
- **CI:** every task's last check is `sh tools/ci-local.sh`; a push follows only its pass, and
  `gh run list --branch rebuild` must be green after it.
- **Nothing on the throwaway reaches out.** The throwaway's user-mode network can reach the
  internet, so:
  - the lab's blocklist uses only its own allow and block entries, never a predefined list
    (`blocklists.py update` would download it). Before the first `unbound dnsbl` run, read
    `/usr/local/opnsense/scripts/unbound/blocklists.py` on the box and confirm it fetches
    nothing without one; rule it in the ledger;
  - forwarders and DoT servers point at TEST-NET addresses (`192.0.2.53`, `198.51.100.53`),
    and the lab's test queries ask only names Unbound answers itself (host overrides, local
    zones, blocked names);
  - **OpenDNS's Test is never run on the box.** It calls `opendns_register()`, which sends
    the account's username and password to OpenDNS. ferrowall reaches it through a port
    helper (Task 6), tested only against a fake configd. The recordings cover the page's
    load, validation and save.
- **Secrets.** The OpenDNS password is masked as `masked-password` in every recording: a
  new mask in `tools/goldens/legacy.sh` and `http.sh` (the `<password>` of `<opendns>` and
  the page's `password` field), and `lab-opendns-pass` listed in a lab secrets file
  `~/vm/opn-26.7/unbound_lab.secrets` (0600) that `LAB_SECRETS` adds, so `no_keys` refuses
  it. No secret goes into a configd argument (the helper reads a 0600 input file, as the
  Trust, OpenVPN and IPsec helpers do).
- **The lab's Unbound on the throwaway** (Task 1's seed, `tools/goldens/unbound_seed.sh`):
  - `general.enabled` 1, `general.stats` 1 (the overview's DuckDB), DNSSEC off, the default
    port 53;
  - host overrides `lab-a.lab.internal` (A `192.0.2.10`, with aliases `alias-a` in the
    host's domain and `alias-b.other.internal`), `lab-mx.lab.internal` (MX), `lab-off`
    (disabled), and a wildcard `*.wild.internal`;
  - a forward `lab.forward` → `192.0.2.53`, a DoT server `198.51.100.53` port 853 with a
    verify CN, a disabled forward;
  - ACLs: `lab_allow` (allow `198.51.100.0/24`) and `lab_deny` (deny `203.0.113.0/24`);
  - a blocklist policy `lab_policy` (enabled, no predefined list, block entries
    `blocked.lab.internal` and `ads.lab.internal`, allow entry `ok.lab.internal`, source
    nets `192.0.2.0/24`), applied with `unbound dnsbl`;
  - a few queries through `drill @127.0.0.1` (`lab-a.lab.internal`, `alias-a.lab.internal`,
    `blocked.lab.internal`), so the overview and the cache have entries of their own;
  - OpenDNS left disabled, with a lab username, password `lab-opendns-pass` and host
    `lab-net`.

  The seed's modes are those of `wireguard_seed.sh` (`seed`, `record`, `lab`, `start`,
  `combine`); the lab's sections are recorded masked in
  `crates/ferrowall-model/testdata/xml/unbound_lab.xml`.
- **After a session that reconfigured Unbound, run `scratch.sh reset`.**
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md`; re-read the file before
  writing, because another session edits it. Each is ported as PHP has it unless a ruling
  says otherwise. Check these on the throwaway first:
  - `OverviewController::searchQueriesAction()` tests `is_int()` on `timeStart` and `timeEnd`,
    which come from the request as strings, so the per-client query path never runs;
  - `SettingsController::updateBlocklistAction()` takes `type` from the request unchecked
    and writes the domain into `$node->$type` (e.g. `type=description`);
  - `Unbound::performValidation()` iterates `json_decode(configdpRun('service list'))`
    without a null check when configd answers nothing;
  - `isBlockListEnabledAction()` is marked "deprecated and to be removed for 26.7" and is
    still there.

## Review Focus

1. **A host's aliases edited through the host.** Covered: adding `alias-c` to a host's
   `aliases` creates one `aliases.alias` item (enabled, host = the host's uuid, domain empty
   when it is the host's own); removing one deletes only that item; an alias in another
   domain keeps its domain; a value with spaces and a trailing dot (`" alias-a. "`); setting
   the same value twice changes nothing; deleting the host deletes its aliases; the search
   lists the aliases as `_children` with `isAlias`. Pinned in Task 1
   (`aliases_are_reflected_as_php_does`) and Task 2 (`unbound_settings_hosts_*` recordings).
2. **Forward and DoT kept apart.** Covered: a DoT search lists only `type` = dot; a DoT add
   or set stores `type` = dot whatever the posted `type`; a forward toggle of a DoT entry; an
   unknown `settings` action answers as `__call()` does. Pinned in Task 2
   (`forward_and_dot_share_a_list_as_php_does`).
3. **Blocklist quick actions.** Covered: `update_blocklist` with an unknown uuid, a domain
   already listed, a trailing dot, a domain moved from the block to the allow list, a `type`
   other than `allowlists`/`blocklists`, a read-only user, and configd's `99` (locked) answer
   becoming the UserException. Pinned in Task 2 (`update_blocklist_answers_as_php_does`).
4. **Unbound stopped, stats off, configd silent.** Covered: `stats`, the dumps and lists,
   `rolling`, `totals` and `search_queries` when configd answers nothing or not JSON
   (`{"status":"failed"}`, `[]`), `is_enabled` with stats off, `totals` naming an unknown
   blocklist type. Pinned in Task 4 (`unbound_none_*` recordings, golden state with Unbound
   stopped) and Task 5 (`the_overview_without_data_answers_as_php_does`).
5. **OpenDNS's secrets and its test.** Covered: the password reaches no configd argument
   and no log line; the helper's input file is 0600 and removed on every path; the Test
   button posts through the helper and shows its answer lines; with the lab's fake configd
   the helper is called once and nothing else runs. Pinned in Task 6
   (`the_opendns_test_keeps_its_password_out_of_configd_and_logs`).

---

### Task 1: The Unbound field types and model, and the lab

**Files:**
- Create in `crates/ferrowall-model/src/fields/unbound/`: `unbound_interface_field.rs`
  (every non-virtual interface by its description or upper-cased name, then each OpenVPN
  server and client as `ovpn<s|c><vpnid>` "OpenVPN server|client (<description or
  vpnid>)", sorted as `natcasesort()`), `alias_reflector.rs` (a HostnameField with
  `defaultValidationMessage` "[%s] is not a valid host/domain name."); registered in
  `fields/unbound/mod.rs`.
- Create `crates/ferrowall-model/src/unbound.rs`: `pub const UNBOUND`,
  `pub fn init(root: &mut Field)`, `pub fn reflect_aliases(root: &mut Field)`,
  `pub fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message>`
  (`performValidation()`: the port another service's `dns_ports` uses, the blocklist's
  mixed sizes and families, a host name ending in a dot); wired in `model.rs` (load) and
  `model_rules.rs` (derive, validate, `derives()`).
- Modify `crates/ferrowall-model/tests/models.rs`: Unbound leaves `UNPORTED`; the README's
  model count to 54 of 59.
- Create `tools/goldens/unbound_seed.sh` (Global Constraints) and
  `tools/goldens/unbound_rules.php` with `unbound_rules.cases.json` (validation and the
  alias reflection over the lab, recorded in `testdata/goldens/`); a recipe state `unbound`
  in `recipes.txt` (golden, then `unbound_seed.sh lab` and `start`).

**Interfaces:**
- Produces: `ferrowall_model::unbound::{UNBOUND, init, reflect_aliases, validation}`; the
  Unbound model loads, validates and saves as PHP does, for Tasks 2–5.

- [ ] **Step 1: Write the failing tests:**
  - `model_matches_php_for_every_loadable_core_model`, with Unbound loading over the lab;
  - each field type's cases in `tools/goldens/fields.php`, recorded, with its test in
    `tests/fields.rs` (an OpenVPN server and client in the options; a virtual interface
    left out; AliasReflector's message for `bad host!`);
  - `unbound_validation_matches_php`: a port 53 conflict from a faked `service list`
    answer (`[{"name":"dnsmasq","description":"Dnsmasq DNS/DHCP","dns_ports":["53"]}]`,
    message "Dnsmasq DNS/DHCP is currently using this port."), a faulty `dns_ports` (skipped),
    `source_nets` `192.0.2.0/24,198.51.100.0/25` ("All offered networks should be equally
    sized to avoid overlaps.") and `192.0.2.0/24,2001:db8::/24` ("All offered networks
    should use the same IP protocol."), a host name `lab.`;
  - `aliases_are_reflected_as_php_does` (Review Focus 1), each case's resulting
    `aliases.alias` items compared with the recorded ones.
- [ ] **Step 2: Run them.** Expected: fail ("class
  OPNsense\Unbound\FieldTypes\UnboundInterfaceField missing").
- [ ] **Step 3: Implement** each field from its PHP class, `init` and `reflect_aliases` from
  AliasReflector (`splitHostDomain()`, the host-domain rule, `array_diff` both ways), and the
  validation from Unbound.php.
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Commit.** Message: "Unbound: the field types and model, so Unbound loads".

### Task 2: The settings and service API

**Files:**
- Create `crates/ferrowall-api/src/unbound/{mod.rs, settings.rs, service.rs}`:
  - settings: `get`, `set`; the base actions for forwards (`dots.dot`), host overrides
    (`hosts.host`, the search with `_children` and `isAlias`, the delete taking the host's
    aliases with it), host aliases (`aliases.alias`, `?host=` on search and get), ACLs
    (`acls.acl`) and blocklists (`dnsbl.blocklist`, search fields `enabled`, `list`,
    `source_net`, `description`); `download_host_overrides`, `upload_host_overrides`
    (`@uuid`); `update_blocklist`; `get_nameservers`; the six `*_dot` actions as
    `ForwardType::Dot`;
  - service: the service base (`unbound`, `general.enabled`), `dnsbl`,
    `reconfigure_general` (`dns reload`, the base's reconfigure, `dhcpd restart`).
- Modify `crates/ferrowall-api/src/lib.rs` (routes), `tools/goldens/recipes.txt` (prefixes
  `unbound_settings_`, `unbound_service_` on `unbound`), and add the cases to
  `testdata/http/cases.json`: every action above, with refused saves (a bad ACL network, a
  DoT without a server, a blocklist with mixed nets), a read-only user, a GET where PHP
  wants a POST.
- Test: `crates/ferrowall-api/tests/http/unbound_settings.rs`, `unbound_service.rs`.

**Interfaces:**
- Consumes: Task 1's model.
- Produces: the routes Tasks 3 and 5 call; `unbound::settings::ForwardType { Forward, Dot }`.

- [ ] **Step 1: Record the cases** on the `unbound` state (`rerecord.sh unbound`), then write
  the replays: `the_settings_controller_answers_like_php_in_sequence`,
  `forward_and_dot_share_a_list_as_php_does` (Review Focus 2),
  `update_blocklist_answers_as_php_does` (Review Focus 3, the `99` answer from the lab's
  fake configd), `the_service_controller_answers_like_php_in_sequence` with the configd
  actions each call sends.
- [ ] **Step 2: Run them.** Expected: fail (404 on `/api/unbound/settings/get`).
- [ ] **Step 3: Implement** each action from SettingsController.php and
  ServiceController.php.
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Commit.** Message: "Unbound: the settings and service API".

### Task 3: The settings pages

**Files:**
- Create in `ui/src/views/unbound/`: `general.tsx` (General's form and the
  `reconfigure_general` Apply), `advanced.tsx`, `acl.tsx` (the default action form over the
  ACL grid), `dnsbl.tsx` (the policies grid, `dnsbl` Apply), `forward.tsx` and `dot.tsx`
  (one component with the type), `overrides.tsx` (the host grid with alias children and
  their own commands, add-alias from a host row, CSV import and export); each registered in
  `ui/src/pages.ts` with its menu URL.
- Modify `ui/src/grid/ModelGrid.tsx`: `children` (Architecture), tested in
  `ui/src/grid/ModelGrid.test.tsx`.
- Test: `ui/src/views/unbound/*.test.tsx` over the Task 2 recordings.

**Interfaces:**
- Consumes: Task 2's routes; `ModelGrid`'s `children?: (row: Row) => Row[]`.

- [ ] **Step 1: Write the failing UI tests**, one behaviour each: the overrides grid shows
  `alias-a` under `lab-a` and its toggle calls `toggle_host_alias`; a collapsed host stays
  collapsed after a reload; the DoT page's add posts to `add_dot`; General's Apply posts
  `reconfigure_general`; the blocklist page's Apply posts `service/dnsbl`;
  `ModelGrid`'s `children` draws nothing extra for a row without them.
- [ ] **Step 2: Run them.** Expected: fail (no such page).
- [ ] **Step 3: Implement** each view from its volt and form.
- [ ] **Step 4: Parity:** the 7 settings pages, then `--self-check`. Expected: match.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Unbound: the settings pages".

### Task 4: Statistics, diagnostics and the log

**Files:**
- Create `crates/ferrowall-api/src/unbound/diagnostics.rs`: `stats`, `dumpcache`,
  `dumpinfra`, `listlocaldata`, `listlocalzones`, `listinsecure`, `test_blocklist`
  (`src` defaulting to `127.0.0.1`, the policy and type names put in as PHP does).
- Create `ui/src/views/unbound/stats.tsx`; add `resolver` to `SYSTEM_LOGS` in
  `ui/src/pages.ts`.
- Cases: `unbound_diag_` on `unbound`; `unbound_none_` on golden with Unbound stopped
  (Review Focus 4) — a new recipe state `unbound_stopped` (golden, then `configctl unbound
  stop`).
- Test: `crates/ferrowall-api/tests/http/unbound_diagnostics.rs`,
  `ui/src/views/unbound/stats.test.tsx`.

**Interfaces:**
- Consumes: Task 1's model (policy names).

- [ ] **Step 1: Record and write the replays** (`the_diagnostics_answer_like_php`, and the
  `unbound_none_` cases), and the stats page test (the counters table from
  `unbound_diag_stats`).
- [ ] **Step 2: Run them.** Expected: fail (404).
- [ ] **Step 3: Implement** them from DiagnosticsController.php and stats.volt.
- [ ] **Step 4: Parity:** Statistics and the resolver log. Expected: match.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Unbound: statistics, diagnostics and the log".

### Task 5: The Reporting overview

**Files:**
- Create `crates/ferrowall-api/src/unbound/overview.rs`: `is_enabled`,
  `is_block_list_enabled`, `rolling/<timeperiod>[/<clients>]` (interval 60 for a period of
  1, else 600), `totals/<maximum>` (each blocked domain's category and list name from the
  blocklist type's options), `search_queries` (the details path, `status` 0–4 as PHP maps
  it, the search over the records), `get_policies`, `reset` (POST only).
- Create `ui/src/charts/Donut.tsx` (moved from `fw_stats.tsx`, which then imports it) and
  `ui/src/charts/LineChart.tsx` (time on x, a series per key, a linear or logarithmic y);
  `ui/src/views/unbound/overview.tsx` (the totals, the two rolling charts with their period
  and log-scale switches, top passed and blocked, the query log grid with its quick
  block/allow commands calling `settings/update_blocklist`, the reset button).
- Cases: `unbound_overview_` on `unbound`, compared by shape where live (the masks in
  `tools/parity/src/masks.js` and the replay's own).
- Test: `crates/ferrowall-api/tests/http/unbound_overview.rs`,
  `ui/src/charts/*.test.tsx`, `ui/src/views/unbound/overview.test.tsx`.

**Interfaces:**
- Consumes: Task 2's `update_blocklist`.
- Produces: `Donut({ counts }: { counts: Count[] })`,
  `LineChart({ series, logarithmic }: { series: Series[]; logarithmic: boolean })` with
  `Series = { label: string; points: [number, number][] }`.

- [ ] **Step 1: Record and write the tests:** `the_overview_answers_like_php` (shapes for
  the live answers), `the_overview_without_data_answers_as_php_does` (Review Focus 4, fake
  configd: nothing, `not json`, a `top_blocked` entry with an unknown list), the charts'
  paths for two known series, the query log's block command posting `type=blocklists`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement** them from OverviewController.php and overview.volt.
- [ ] **Step 4: Parity:** `/ui/unbound/overview`. Expected: match (the live values masked as
  the other live pages are).
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Unbound: the Reporting overview".

### Task 6: OpenDNS

**Files:**
- Create `crates/ferrowall-api/src/www/services_opendns.rs` (the GET's fields, the POST's
  validation in PHP's order, the save with `system.dnsserver` and `dnsallowoverride` as PHP
  sets them for standalone, enabled and disabled, `dns reload` and `plugins configure dhcp`
  after `write_config`), `ui/src/www/services_opendns.tsx`, registered in `pages.ts`.
- Create `port/files/ferrowall-opendns.php`, the ninth port helper: `register <input>`
  (`opendns_register()` of the input's `username`, `password`, `host`; its answer lines);
  its action in `actions_ferrowall.conf` (`allowed_groups:wheel`), its section in PORT.md,
  and a check in `port/test/configure.sh` that only lints it (never runs `register`).
- Cases: `opendns_` in `legacy.cases.json` (load, enable without fields, a bad host, the
  three saves), the password masked.
- Test: `crates/ferrowall-api/tests/http/legacy_opendns.rs`,
  `ui/src/www/services_opendns.test.tsx`.

**Interfaces:**
- Consumes: the legacy page base (`www/legacy.rs`), the helper pattern
  (`trust::helper(…)`).

- [ ] **Step 1: Record and write the tests:** the replays, and
  `the_opendns_test_keeps_its_password_out_of_configd_and_logs` (Review Focus 5) on the fake
  configd.
- [ ] **Step 2: Run them.** Expected: fail (404).
- [ ] **Step 3: Implement** them from services_opendns.php and `opendns.inc`.
- [ ] **Step 4: Parity:** `/services_opendns.php`. Expected: match.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "OpenDNS: the legacy page".

### Task 7: Parity for DNS, and the record

**Files:**
- Create `tools/parity/sets/services.json`: every read of Tasks 2, 4 and 5 and the refused
  saves (no succeeding save, no `reset`, no `dnsbl`: each would act twice on the one
  guest).
- Modify `README.md` (Status: Unbound and OpenDNS served, 54 of 59 models), `PORT.md`.

- [ ] **Step 1: Seed a fresh throwaway** in the `unbound` state, install the helpers
  (`port/test/configure.sh`), clear the wizard trigger, deploy this build.
- [ ] **Step 2: Run `bin/parity.mjs`** over the 11 pages, then `--self-check`. Expected:
  match, and every change detected.
- [ ] **Step 3: Run `bin/api.mjs --set sets/services.json --verify-config`.** Expected: every
  call matches, `config.xml` unchanged.
- [ ] **Step 4: Run `bin/menu.mjs`** as `root`, `limited` and `deutsch`. Expected: 0
  differences.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Parity: Unbound DNS" with the run's results. Push, check
  `gh run list --branch rebuild`, then run `scratch.sh reset`.
