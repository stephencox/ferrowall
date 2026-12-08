# ferrowall Reporting part 2: NetFlow and Insight: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reporting › NetFlow (`/ui/diagnostics/netflow`) and Reporting › Insight
(`/ui/diagnostics/networkinsight`) work in ferrowall as in the stock 26.7.10 GUI, with their
controllers whole: `Diagnostics/Api/NetflowController.php` (`isEnabled`, `getconfig`,
`setconfig`, `reconfigure`, `status`, `cacheStats`, `reset`) with the `Netflow` model's own
validation, and `Diagnostics/Api/NetworkinsightController.php` (`timeserie`, `top`,
`getMetadata`, `getInterfaces`, `getProtocols`, `getServices`, `export`). Both pass their
parity run; with part 1 and Services part 3's Unbound DNS, every Reporting page matches.

Reporting part 1 (Traffic, Health) landed 2026-12-06 at rebuild 8ca6e3f. Areas come one plan
each, in menu order: System, Interfaces, Firewall, VPN, Services, Power, **Reporting (part 1
done, this is part 2)**, Lobby.

**Architecture:** As part 1 (its plan and ledger's rulings), on 26.7.10:
- **Twins by path.** `Diagnostics/Api/NetflowController.php` →
  `crates/ferrowall-api/src/diagnostics/netflow.rs`; `NetworkinsightController.php` →
  `crates/ferrowall-api/src/diagnostics/networkinsight.rs`; both registered in
  `diagnostics/mod.rs`. `models/OPNsense/Diagnostics/Netflow.php`'s `performValidation()` →
  `crates/ferrowall-model/src/netflow.rs`, registered in `model_rules.rs` (as `radvd.rs` is).
  `views/OPNsense/Diagnostics/{netflow,networkinsight}.volt` →
  `ui/src/views/diagnostics/{netflow,networkinsight}.tsx`, registered in `ui/src/pages.ts`.
- **The data stays OPNsense's.** Capture runs through `rc.d/netflow` (ng_netflow), the
  collector through flowd, the aggregates through `flowd_aggregate.py`'s SQLite files; every
  figure comes from configd (`netflow …`, `netflow aggregate fetch|top|metadata|export`).
  ferrowall ports only the controllers' part.
- **Charts stay ours.** Insight's stacked interface totals use part 1's `TimeChart`; its two
  nv.d3 pies become a new SVG `ui/src/charts/PieChart.tsx`. No chart library is added.

**Tech Stack:** As the earlier area plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 11
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md` (Reporting).

## Global Constraints

- **Everything in part 1's Global Constraints applies**, and its ledger's rulings stand
  (`2026-12-06-ferrowall-reporting-1.ledger.md`), among them: a `<case>_answer` configd case
  before an HTTP case pins configd's answer; actions that change the box are never recorded
  as configd cases and the replay answers them `OK\n`; `with_<state>_lab()` lives in its
  test file; helpers aren't copied; no lint bypass, no `unsafe`; tunnels stopped by PID.
- **26.7.10 is the target**, recorded and compared on the throwaway (`scratch.sh`, SSH
  10122) from `golden-2026-12-03`, never the reference VM. Reset after each session.
- **CI:** every task's last check is `sh tools/ci-local.sh`; a push follows only its pass,
  and `gh run list --branch rebuild` must be green after it.
- **vtnet0 is never a capture interface** (ng_netflow splices a netgraph node into the
  interface's packet path). The lab captures on **vtnet2**, a spare NIC of the throwaway
  (`-netdev user,restrict=on`: it can't reach out). **Nothing reaches out:** the only export
  target is the local collector, `127.0.0.1:2056` (setconfig adds it); every flow address
  is TEST-NET or 10.0.3.0/24 (Unbound answers their reverse lookups from its local zones).
- **Helpers aren't copied.** `SanitizeFilter`'s `int`, `string` and `alnum` are
  `crate::php::sanitized_int` and two new `crate::php::sanitize_string` (htmlspecialchars,
  `ENT_QUOTES | ENT_HTML401`: move `ids/settings.rs`'s private `htmlspecialchars_quotes`
  there) and `crate::php::sanitize_alnum`; `/etc/protocols` and `/etc/services` are
  `state.system.protocols()`/`.services()` (make `protocols()` `pub`); `date('Y-m-d H:i:s')`
  is `crate::php::date_format`; the model's get/set/validate/save are the model layer's, as
  `ModelController` uses them.
- **The NetFlow lab** (`tools/goldens/netflow_seed.sh`):
  - `lab`: puts `crates/ferrowall-model/testdata/xml/netflow_lab.xml`'s sections into the
    box's `config.xml` (as `unbound_seed.sh lab` does): `<interfaces><opt2>` (`if` vtnet2,
    `descr` FLOWLAB, `enable` 1, no address) and `<OPNsense><Netflow>` (capture interfaces
    `opt2`, egress_only empty, version `v9`, targets `127.0.0.1:2056`, collect enable 1,
    activeTimeout 1800, inactiveTimeout 15). Nothing is started: `netflow status` answers
    inactive until a recorded `reconfigure`.
  - `data`: runs `tools/goldens/netflow_lab.py` on the box (`python3`, with
    `/usr/local/opnsense/scripts/netflow` on its path), which feeds these flows to every
    aggregator class of `lib.aggregates` at every one of its resolutions, commits them and
    sets `AggMetadata`'s sync time, as `flowd_aggregate.py` does (read it for the loop):
    1. 10.0.3.10:50000 → 192.0.2.80:443, TCP (6), 600000 octets, 400 packets;
    2. 192.0.2.80:443 → 10.0.3.10:50000, TCP, 1200000 octets, 800 packets;
    3. 10.0.3.11:50001 → 198.51.100.53:53, UDP (17), 30000 octets, 200 packets;
    4. 10.0.3.10:50002 → 203.0.113.25:25, TCP, 90000 octets, 60 packets.
    Flows 1, 3 and 4 come in on vtnet2 and leave on vtnet0, flow 2 the other way. Each runs
    10 minutes (`duration_ms` 600000), once from **1767225600** (2026-01-01 00:00 UTC, the
    block the recordings ask by fixed times) and once from the start of the hour two hours
    before the seed runs (the block the pages show under "Last 2 hours").
  - No daemon runs during the reads, so flowd_aggregate's cleanup never expires the fixed
    block. `scratch.sh reset` undoes it all.
- **Recipe states:** `netflow` (golden, `netflow_seed.sh lab`, `data`) for
  `diagnostics_networkinsight_` then `diagnostics_netflow_` (in that order on the line:
  NetFlow's `reconfigure` starts the aggregator and `reset` flushes `/var/netflow`;
  `rerecord.sh` runs `netflow_seed.sh data` again before `diagnostics_networkinsight_`, as
  it re-seeds Power). `diagnostics_netflow_none_` on the golden line (nothing configured).
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md` (re-read it before writing).
  Check each on the throwaway first:
  - `topAction()` puts `filter_field`/`filter_value` from the request into its configd
    command unsanitized, inside `'…'`, and pairs fields and values by splitting both on
    `,`: a Details filter typed with a space, a quote or a comma (`192.0.2.80, 10.0.3.10`)
    gives no rows or the wrong filter. Record what stock answers;
  - `statusAction()` names the number after `active (flows : N)` `collectors`; check what
    `rc.d/netflow status` prints with one capture interface, and log only if the name
    misleads a reader of the answer;
  - `timeserieAction()` sends five parameters to an action that takes six (`--sample %s`);
    check configd's command line (`configd.log`) and that the answer is still right.

## Review Focus

1. **The Insight page with local capture off.** `is_enabled.local` 0 (NetFlow off, or
   capture without "Capture local"): only the Info tab, its message and the link to NetFlow;
   nothing else is asked. Pinned in Task 5 by "with local capture off only Info shows".
2. **No flows yet.** Empty aggregates (a fresh box, or after Reset Netflow Data): the
   totals charts and pies draw empty, the totals table shows 0, Details shows no rows and
   `Total (selection)` 0; nothing throws. Pinned in Task 4 by "an empty pie draws nothing
   and says so" and in Task 5 by "no flows: everything empty, nothing broken".
3. **NetFlow settings that don't fit.** A NAT interface not among the listening ones, a
   timeout outside 1..86400, "Capture local" turned on with no destinations: the stock
   messages under the right fields, nothing saved; `127.0.0.1:2056` added once, never twice.
   Pinned in Task 1 by the `setconfig` cases and in Task 3 by "validation messages show
   under their fields".
4. **Details typed by hand.** A port, an address with spaces around it, or two values with a
   comma: ferrowall sends what stock sends (the bug list's finding stands either way).
   Pinned in Task 2 by `top_filters_reach_configd_as_php_sends_them` and in Task 5 by
   "Details sends the typed filters as stock does".
5. **Leaving a page with calls on their way.** Insight asks several things per choice; a
   late answer for an earlier choice, or after leaving, sets nothing (part 1's final review
   found both). Pinned in Task 5 by "a slower answer for an earlier time range is dropped".

---

### Task 1: The NetFlow lab, `Diagnostics/Api/NetflowController` and the model's validation

**Files:**
- Create `tools/goldens/netflow_seed.sh` (`lab`, `data`), `tools/goldens/netflow_lab.py`,
  `crates/ferrowall-model/testdata/xml/netflow_lab.xml` (made on a reset throwaway: the
  `lab` sections as stock saves them, through `setconfig` for the Netflow part); modify
  `tools/goldens/rerecord.sh` (state `netflow`, the `data` re-run before
  `diagnostics_networkinsight_`), `recipes.txt`, `test_recipes.sh`.
- Create `crates/ferrowall-model/src/netflow.rs`; modify `model_rules.rs`, `lib.rs`.
- Create `crates/ferrowall-api/src/diagnostics/netflow.rs`; modify `diagnostics/mod.rs`.
- Test: http cases `diagnostics_netflow_` (state `netflow`) and `diagnostics_netflow_none_`
  (golden); `crates/ferrowall-api/tests/http/diagnostics_netflow.rs` with
  `with_netflow_lab(&lab)` (puts `netflow_lab.xml`'s sections into the lab's config, as
  `with_unbound_lab` does, and answers `netflow stop|start|flush`, `template reload
  OPNsense/Netflow`, `netflow collect start|stop`, `netflow aggregate restart|stop` with
  `OK\n`).

**Interfaces:**
- Produces: `GET /api/diagnostics/netflow/is_enabled` (`{netflow: 0|1, local: 0|1}`), `GET
  …/getconfig` (`{netflow: <the model's nodes>}`, `[]` for a POST), `POST …/setconfig`
  (`{"netflow": {…}}` → `{"result": "saved"}` or `{"result": "failed", "validations":
  {"netflow.<field>": msg}}`), `POST …/reconfigure` (`{"status": "ok"}`, GET `error`),
  `GET …/status` (`{status: "active", collectors}` or `{status: "inactive"}`), `GET
  …/cache_stats` (configd's JSON, or `[]`), `POST …/reset` (`{"status": <configd's
  answer>}`). Tasks 3 and 5 read them; Task 2 reuses nothing here.

- [ ] **Step 1: The lab.** On a reset throwaway: set the lab through the stock GUI (opt2 by
  editing `config.xml` with PHP's `Config`, as `parity_state.sh` clears the wizard trigger;
  the Netflow section through `setconfig`), copy the sections into `netflow_lab.xml`, then
  write `netflow_seed.sh lab` to install that file. Write `netflow_lab.py` and run `data`;
  check `configctl netflow aggregate fetch FlowInterfaceTotals 1767225600 1767232800 30
  if,direction` answers the flows' rates twice the same.
- [ ] **Step 2: Record the cases.** `diagnostics_netflow_none_` (golden): `is_enabled`,
  `getconfig`, `status`, `cache_stats`. `diagnostics_netflow_` (`netflow`), in this order:
  - `is_enabled`, `getconfig`, `getconfig_post` (`[]`), `status` (with its `_answer`),
    `cache_stats` (with its `_answer`: nothing running, so configd's empty answer);
  - `set_readonly` (`readonly`); `set_egress_missing` (egress_only `lan`, interfaces `opt2`:
    the model's message under `netflow.capture.interfaces`); `set_timeout_low` (activeTimeout
    `0`), `set_timeout_word` (inactiveTimeout `x`); `set_target_bad` (targets `nohost`);
    `set_local_again` (collect enable 1, targets `127.0.0.1:2056`: not added twice);
    `set_local_off` (collect enable 0, targets `127.0.0.1:2056`: kept); `get_after`;
    `set_lab` (the lab's values again);
  - `limited_refused` (`limited`, `is_enabled`);
  - `reconfigure_get`, `reconfigure` (POST: capture on vtnet2, flowd and the aggregator
    started), `status_running` and `cache_stats_running` (each with its `_answer`), then
    `reset_get` and `reset` (POST, last).
- [ ] **Step 3: Write the failing tests** in `tests/http/diagnostics_netflow.rs`:
  - `netflow_answers_like_php_in_sequence`: the prefix on `with_netflow_lab`, the running
    cache stats masked with `live_numbers`; asserts the case count;
  - `netflow_with_nothing_configured_answers_like_php`: `diagnostics_netflow_none_` on the
    golden lab;
  - `reconfigure_runs_configd_as_php_does`: with collect enable 1 and configd answering
    `netflow collect status` `flowd is not running.`, a POST sends `netflow stop`, `template
    reload OPNsense/Netflow`, `netflow start`, `netflow collect status`, `netflow collect
    start`, `netflow aggregate restart` in that order; with `flowd is running as pid 9.` no
    `collect start`; with collect enable 0, `netflow collect stop` and `netflow aggregate
    stop`;
  - `status_reads_the_count_after_the_colon`: `netflow is active (flows : 12)` →
    `{"status":"active","collectors":"12"}`; `netflow is not active` → inactive.
  And in `crates/ferrowall-model/src/netflow.rs`'s tests,
  `egress_interfaces_must_be_listening`: interfaces `opt2`, egress `lan,opt2` → one message
  `WAN interfaces missing in listening interfaces: lan` on `capture.interfaces`; egress
  `opt2` → none; nothing changed (not full) → none.
- [ ] **Step 4: Run them.** `cargo test --offline -q -p ferrowall-api --test http
  diagnostics_netflow` and `cargo test --offline -q -p ferrowall-model netflow`. Expected:
  FAIL (404; no module).
- [ ] **Step 5: Implement** `crates/ferrowall-model/src/netflow.rs` (`pub const CLASS:
  &str = r"OPNsense\Diagnostics\Netflow"`, `pub fn validation(root: &Field, ctx: &Context,
  full: bool) -> Vec<Message>`, the message through gettext with `%s` the missing names
  joined by `, `) and `diagnostics/netflow.rs` (`pub(super) fn routes`, an action per PHP
  action, each following it line by line: `isEnabled` reads the model; `setconfig` sets the
  nodes, adds `127.0.0.1:2056` when collect is enabled and the targets don't contain it as a
  substring, validates changed fields with `netflow.` prefixed, saves; `reconfigure` as
  the test lists; `status` splits on the first `:` then `)`; `reset` returns configd's
  answer untrimmed).
- [ ] **Step 6: Run them.** Expected: PASS. Then `sh tools/goldens/test_recipes.sh`.
- [ ] **Step 7: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 8: Commit.** Message: "Reporting: the NetFlow lab and
  Diagnostics/Api/NetflowController".

### Task 2: `Diagnostics/Api/NetworkinsightController`

**Files:**
- Create `crates/ferrowall-api/src/diagnostics/networkinsight.rs`; modify
  `diagnostics/mod.rs`, `crates/ferrowall-api/src/php.rs` (`sanitize_string`,
  `sanitize_alnum`, the moved `htmlspecialchars_quotes`), `ids/settings.rs` (uses them),
  `crates/ferrowall-model/src/fields/mod.rs` (`protocols()` pub).
- Test: http cases `diagnostics_networkinsight_` (state `netflow`);
  `crates/ferrowall-api/tests/http/diagnostics_networkinsight.rs` (with
  `with_netflow_lab`, from Task 1's test file made `pub(crate)`).

**Interfaces:**
- Consumes: Task 1's lab.
- Produces: `GET /api/diagnostics/networkinsight/timeserie/<provider>/<measure>/<from>/<to>/
  <resolution>/<fields>` (`[{key, values: [[ms, value]…], interface?, direction?}]`), `GET
  …/top/<provider>/<from>/<to>/<fields>/<measure>/<max>?filter_field=…&filter_value=…`
  (configd's records, port records with `label` and `last_seen_str`), `GET
  …/get_metadata`, `…/get_interfaces` (`{<device>: <descr or key>}`), `…/get_protocols`,
  `…/get_services`, `…/export/<provider>/<from>/<to>/<resolution>` (CSV as configd gives
  it, `application/octet-stream`, `attachment; filename=<provider>.csv`). Task 5 reads them.

- [ ] **Step 1: Record the cases** (`diagnostics_networkinsight_`, `netflow`; `T0` =
  1767225600, `T1` = T0 + 7200): `interfaces`, `protocols`, `services`, `metadata` (with
  its `_answer`); `timeserie_bps` (`FlowInterfaceTotals/bps/T0/T1/30/if,direction`, with its
  `_answer`), `timeserie_octets`, `timeserie_packets_ps` and `timeserie_unknown_measure`
  (`…/nosuch/…`: zeros) at 300; `timeserie_ports` (`FlowDstPortTotals/octets/…/300/
  dst_port,protocol`: no interface keys); `timeserie_post` (POST: `[]`);
  `top_ports` (`FlowDstPortTotals/T0/T1/dst_port,protocol/octets/25/` with `filter_field=if
  &filter_value=vtnet2`), `top_sources` (`FlowSourceAddrTotals/…/src_addr/octets/25/`),
  `top_totals` (`FlowInterfaceTotals/…/direction/packets/25/`), `top_details`
  (`FlowSourceAddrDetails/…/service_port,protocol,if,src_addr,dst_addr/octets/100/`, no
  filter), `top_details_filtered` (`filter_field=if,dst_addr&filter_value=vtnet2,192.0.2.80`),
  `top_filter_space` (`filter_value= 192.0.2.80`), `top_filter_quote` (`filter_value=19'2`),
  `top_filter_comma` (`filter_field=dst_addr&filter_value=192.0.2.80,198.51.100.53`), each
  with its `_answer`; `export` (`FlowInterfaceTotals/T0/T1/300`), `export_no_resolution`
  (`""`); `limited_refused`.
- [ ] **Step 2: Write the failing tests** in `tests/http/diagnostics_networkinsight.rs`:
  - `insight_answers_like_php`: the prefix on `with_netflow_lab`; asserts the case count;
  - `top_filters_reach_configd_as_php_sends_them`: `filter_field=if,dst_addr&filter_value=
    vtnet2,192.0.2.80` asks configd `netflow aggregate top FlowSourceAddrDetails T0 T1
    service_port,protocol,if,src_addr,dst_addr octets 'if=vtnet2,dst_addr=192.0.2.80' 100`
    (exactly that text); no filter sends `''`; a field without its value is dropped from
    the filter (`'if=vtnet2'`);
  - `the_path_is_sanitized_as_php_sanitizes_it`: provider `Flow<b>Totals` reaches configd as
    `FlowbTotals`, measure `a'b` as `a&#039;b`, from `12abc` as `12`;
  - `port_labels_read_services_and_protocols`: configd answering `[{"dst_port": 443,
    "protocol": 6, "last_seen": 1767226200}, {"dst_port": 65000, "protocol": 99}]` gives
    labels `https (tcp)` and `65000` from the model crate's testdata services and
    protocols, and `last_seen_str` `2026-01-01 00:10:00` (UTC lab) and `""`.
- [ ] **Step 3: Run them.** `cargo test --offline -q -p ferrowall-api --test http
  diagnostics_networkinsight`. Expected: FAIL (404).
- [ ] **Step 4: Implement** `networkinsight.rs` (`pub(super) fn routes`, an action per PHP
  action, line by line: `timeserie` collects every key over all samples first and zeroes a
  missing one, PHP's `/` (an integer when it divides exactly, `crate::php::float`), adds
  `interface` (when the device is known) and `direction` for FlowInterfaceTotals only;
  `top` builds the filter as stock does; `getServices` keeps the last name a port has;
  `export` sends configd's text as it is).
- [ ] **Step 5: Run them.** Expected: PASS. Then `sh tools/goldens/test_recipes.sh`.
- [ ] **Step 6: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 7: Commit.** Message: "Reporting: Diagnostics/Api/NetworkinsightController".

### Task 3: Reporting › NetFlow

**Files:**
- Create `ui/src/views/diagnostics/netflow.tsx` and `netflow.test.tsx`; modify
  `ui/src/pages.ts` (`/ui/diagnostics/netflow`).

**Interfaces:**
- Consumes: Task 1's actions; `forms/ModelForm`, `forms/useForm("OPNsense", "Diagnostics",
  "netflow_capture")`.

- [ ] **Step 1: Write the failing tests** (`netflow.test.tsx`, Task 1's recordings through
  `serveRecorded`):
  - "Capture shows the form; Apply saves then reconfigures": Listening interfaces,
    NAT interfaces, Capture local, Version, Destinations, Active Timeout, Inactive Timeout
    from `getconfig`; Apply posts `setconfig` then `reconfigure`;
  - "validation messages show under their fields": `setconfig` answering
    `diagnostics_netflow_set_egress_missing` shows `WAN interfaces missing in listening
    interfaces: lan` under Listening interfaces and doesn't reconfigure;
  - "Cache lists each node sorted, asked when the tab opens and on Refresh": the
    `cache_stats_running` answer gives rows Flow / Interface / Destinations / Sources / Pkts
    by node name; an empty answer shows no rows;
  - "Reset Netflow Data asks first": `Do you really want to reset the netflow data? This
    will erase all Insight graph data.`; Yes posts `reset`; No posts nothing.
- [ ] **Step 2: Run them.** Expected: FAIL (no module).
- [ ] **Step 3: Implement** `netflow.tsx` as netflow.volt is (tabs Capture and Cache; the
  apply bar and Reset Netflow Data on Capture only, as `data_exclude_scope` keeps them off
  Cache).
- [ ] **Step 4: Run them.** Expected: PASS; then the whole UI suite, lint, typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Reporting: the NetFlow page".

### Task 4: PieChart

**Files:**
- Create `ui/src/charts/PieChart.tsx` and `PieChart.test.tsx`.

**Interfaces:**
- Produces: `export interface Slice { label: string; value: number; color?: string }`,
  `export function PieChart(props: { title: string; slices: Slice[]; format: (value:
  number) => string; onSlice?: (slice: Slice) => void; empty: string })` (an SVG donut with
  a legend, as nv.d3's `pieChart` with `showLabels` draws Insight's), and `export function
  arcPath(start: number, end: number, radius: number, inner: number): string`.

- [ ] **Step 1: Write the failing tests** (`PieChart.test.tsx`):
  - "slices take their share of the circle": values 1, 1, 2 → three paths whose arcs span
    90°, 90° and 180° (`arcPath` checked directly at 0→π/2 for radius 100, inner 50);
  - "each slice is named in the legend and its title, a click picks it": legend entries
    `label` with `format(value)`; clicking a slice calls `onSlice` with it;
  - "an empty pie draws nothing and says so": no slices (or all 0) → no paths, the
    `empty` text shown;
  - "one slice is a whole ring": a single value draws a full donut (not an empty arc).
- [ ] **Step 2: Run them.** Expected: FAIL (no module).
- [ ] **Step 3: Implement** `PieChart.tsx` (colours from `DARK_TWO`, as the stock pies'
  colorschemes default; labels on slices of at least 5 %).
- [ ] **Step 4: Run them.** Expected: PASS; lint, typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Charts: a pie for Insight".

### Task 5: Reporting › Insight

**Files:**
- Create `ui/src/views/diagnostics/networkinsight.tsx` and `networkinsight.test.tsx`;
  modify `ui/src/pages.ts` (`/ui/diagnostics/networkinsight`).

**Interfaces:**
- Consumes: Task 1's `is_enabled`; Task 2's actions; `/api/diagnostics/dns/reverse_lookup`
  (ported); part 1's `TimeChart` (`stepped`, `readout`) and Task 4's `PieChart`.
- Produces: `export function timeRange(choice: string, now: number): { from: number; to:
  number; resolution: number }` (`get_time_select()`: from rounded down to the hour) and
  `export function detailDays(now: number): Array<{ from: number; to: number; label:
  string }>` (the 62 UTC days, newest first), tested directly.

- [ ] **Step 1: Write the failing tests** (`networkinsight.test.tsx`, Task 2's recordings):
  - "with local capture off only Info shows": `is_enabled` `{"netflow":0,"local":0}` → the
    Info tab with `Local data collection is not enabled at the moment, please configure
    netflow first` and the link `Go to netflow configuration` to `/ui/diagnostics/netflow`;
    no other call;
  - "timeRange and detailDays read as the volt": each of the ten choices (`Last 2 hours, 30
    second average` … `Last year, 24 hour average`) gives its duration and resolution, from
    rounded down to the hour; `detailDays` gives 62 days, the first today's 00:00:00 to
    23:59:59 UTC, labelled `YYYY-MM-DD`;
  - "Totals: the interface charts, the pies and the totals table": `Interface totals
    (bits/sec)` IN and OUT charts from `timeserie/FlowInterfaceTotals/bps/…/if,direction`
    (values truncated, series by interface); `Top usage ports / sources (bytes)` pies for the
    selected interface from `top_ports` and `top_sources`; the Packets and Bytes rows
    (In, Out, Total) from `top/FlowInterfaceTotals/…/direction/<packets|octets>/25/`;
  - "Reverse lookup names the sources": ticking it asks `dns/reverse_lookup` with the
    sources and relabels the source slices;
  - "a pie slice opens Details filtered by it": a port slice sets `(dst) Port`, a source
    slice `(src) Address`, and Details asks `top/FlowSourceAddrDetails/…` with them;
  - "Details sends the typed filters as stock does": Interface, `(dst) Port`, `(dst)
    Address` and `(src) Address` joined into `filter_field`/`filter_value` as `grid_details()`
    joins them (a value sent as typed, spaces and commas kept); rows Service / Source /
    Destination / Bytes / Last seen / % and `Total (selection)`; Enter in a field refreshes;
  - "Export downloads the chosen collection": Collection and Resolution from `get_metadata`,
    the date range from `detailDays`; Export goes to `export/<provider>/<from>/<to>/
    <resolution>`;
  - "no flows: everything empty, nothing broken": every answer `[]` → empty charts, the pies'
    empty text, 0 totals, no detail rows and a `Total (selection)` of 0;
  - "a slower answer for an earlier time range is dropped": two time choices answered in
    reverse order → the later choice's charts stay.
- [ ] **Step 2: Run them.** Expected: FAIL (no module).
- [ ] **Step 3: Implement** `networkinsight.tsx` as networkinsight.volt is: tabs Info
  (hidden unless local capture is off), Totals, Details, Export; each effect drops answers
  for an earlier choice or after unmount (a per-request `current` flag, as part 1's fix).
- [ ] **Step 4: Run them.** Expected: PASS; then the whole UI suite, lint, typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Reporting: the Insight page".

### Task 6: Parity for NetFlow and Insight

**Files:**
- Create `tools/parity/sets/netflow.json`: every read and refusal of both prefixes that
  changes nothing (Task 2's reads with the fixed times, NetFlow's `is_enabled`, `getconfig`,
  `status`, `cache_stats`, the GETs of `setconfig`, `reconfigure` and `reset`, and the
  invalid `setconfig` posts, which save nothing); no valid save, no POST `reconfigure` or
  `reset`.
- Modify `tools/parity/src/masks.js` only for what moves between two calls on one box
  (`cache_stats` once running: `shape: true`), `README.md` (Status: Reporting part 2, the
  area done), `tools/release/README.md` (the `netflow` state and its set).

- [ ] **Step 1: The netflow state**, from a reset: `netflow_seed.sh lab` and `data`,
  http_setup's users, `port/test/configure.sh`, the wizard trigger cleared, this build
  deployed (`parity_state.sh` gains `netflow`). Copy `/conf/config.xml`, then:
  - `bin/parity.mjs` over `/ui/diagnostics/netflow` and `/ui/diagnostics/networkinsight`
    (the recent block under "Last 2 hours"); then `--self-check` on its `sigs.jsonl`;
  - `bin/api.mjs --set sets/netflow.json --ssh-port 10122 --verify-config <copy>`.
  Expected: match, every change detected, `config.xml` unchanged.
- [ ] **Step 2: The golden state again:** `reads.json` with `--verify-config`, the menus as
  `root`, `limited` and `deutsch`, and both pages (Insight's Info tab). Expected: reads
  20/20, menus 0 differences, pages match.
- [ ] **Step 3: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 4: Commit.** Message: "Parity: Reporting part 2" with the run's results. Push,
  check `gh run list --branch rebuild`, then run `scratch.sh reset`.
