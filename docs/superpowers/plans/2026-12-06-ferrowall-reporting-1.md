# ferrowall Reporting part 1: Traffic and Health: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reporting › Traffic (`/ui/diagnostics/traffic`) and Reporting › Health
(`/ui/diagnostics/systemhealth`) work in ferrowall as in the stock 26.7.10 GUI, with their
controllers whole: `Diagnostics/Api/TrafficController.php` (`interface`, `stream`, `top`) and
`Diagnostics/Api/SystemhealthController.php` (the base's `get`/`set`, `reconfigure`,
`delRRD`, `getRrdList`, `getSystemHealth`, `getInterfaces`, `exportAsCSV`). Both pass their
parity run, and `reads.json` reaches 20/20 (its two System Health calls have been the
expected 404s).

Reporting is split by controller, as Services was: **part 1 (this plan)** Traffic and Health;
part 2 NetFlow and Insight (`NetflowController`, `NetworkinsightController`, their pages and a
NetFlow lab), planned after this one lands, from its ledger. Reporting › Unbound DNS landed
with Services part 3.

Areas come one plan each, in menu order: System, Interfaces, Firewall, VPN, Services, Power
(done 2026-12-06 at rebuild 5ee7de1), **Reporting (this plan and part 2)**, Lobby.

**Architecture:** As the area plans before it (their plans and ledgers' rulings), on 26.7.10:
- **Twins by path.** `Diagnostics/Api/TrafficController.php` →
  `crates/ferrowall-api/src/diagnostics/traffic.rs`; `Diagnostics/Api/SystemhealthController.php`
  → `crates/ferrowall-api/src/diagnostics/systemhealth.rs`; both registered in
  `diagnostics/mod.rs`. `views/OPNsense/Diagnostics/traffic.volt` →
  `ui/src/views/diagnostics/traffic.tsx`; `health.volt` with `www/js/opnsense_health.js` →
  `ui/src/views/diagnostics/health.tsx`; both registered in `ui/src/pages.ts`.
- **The data stays OPNsense's.** Every figure comes from configd (`interface show traffic`,
  `interface stream traffic`, `interface show top`, `health list`, `health fetch`,
  `health flush`); ferrowall ports only the controllers' part (the interface mapping, the
  list's grouping and sorting, the set picking, the titles and the CSV).
- **Charts stay ours.** Stock draws with Chart.js (realtime, bubble, timestack, zoom);
  ferrowall extends its own SVG `ui/src/charts/TimeChart.tsx` (Unbound overview's) with what
  these two pages need. No chart library is added.

**Tech Stack:** As the earlier area plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 11
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md` (Reporting).

## Global Constraints

- **Everything in the Power and Services plans' Global Constraints applies.** Their ledgers'
  rulings stand (`2026-12-05-ferrowall-power.ledger.md` and the three Services ledgers),
  among them:
  - only Errors and TypeErrors answer 500; an undefined key reads as null;
  - `rerecord.sh` runs `http.sh` once per prefix, and a test replays each prefix on its own lab;
  - configd's JSON is decoded with `php::assoc()`; `Configd::php_answer()` gives configd's
    answer as `configdRun()` returns it;
  - a `<case>_answer` configd case (`"php": true, "exact": true`) right before an HTTP case
    pins what the replay's configd answers, and moving numbers are masked (`live_numbers`),
    as `unbound_overview_` does;
  - a configd action that changes the box (`health flush`, `interface monitor configure`,
    `service restart cron`) is never recorded as a configd case; the replay answers it as
    configd answers a script action (`OK\n`);
  - the replay sends a case's own `content_type`;
  - no lint bypass of any kind; no `unsafe`; tunnels stopped by PID, never `pkill -f`.
- **26.7.10 is the target**, recorded and compared on the throwaway (`scratch.sh`, SSH 10122)
  from the `golden-2026-12-03` golden, never the reference VM. Reset after each session.
- **CI:** every task's last check is `sh tools/ci-local.sh`; a push follows only its pass,
  and `gh run list --branch rebuild` must be green after it.
- **vtnet0 is never relinked, deleted, or a parent or member** (iftop reading it for `top`
  is neither). **Nothing on the throwaway reaches out:** before recording `top`, check that
  the throwaway's `/etc/resolv.conf` names only `127.0.0.1`/`::1` (traffic_top.py looks up
  each address's name). If it names anything else, record no `top` HTTP case that resolves:
  pin `top` through configd cases only, and ledger the ruling. Don't change the box's DNS.
- **Helpers aren't copied.** `ksort()` is `ferrowall_model::php::compare_keys`, natural
  case-insensitive order is `ferrowall_model::php::strnatcasecmp` with a stable sort,
  `date("c")` is `crate::php::date_format("c", …, &state.zone)`, CSV is
  `crate::base::csv::{export, reply}`, streams are `crate::mvc::stream::configd_stream`. The
  tree already has three `natcasesort` copies; don't add a fourth.
- **The Health lab** (`tools/goldens/health_seed.sh lab`, files only, no config section):
  `/var/db/rrd/lab-traffic.rrd`, made with `rrdtool create` from the DS and RRA definitions
  of `scripts/health/library/OPNsense/RRD/Types/Traffic.php` (read them there; don't guess),
  `--step 60 --start 1767225540`, then fixed updates at 1767225600 + 60·k (k = 0…29) with
  counters rising by fixed amounts, and the first five updates leaving every DS after the
  first `U` (unknown). No interface is called `lab`, so the stock cron
  (`updaterrd.php`) never touches the file: every `health fetch lab-traffic.rrd` answers
  the same on every run. It is the traffic topic's item `lab` (listReports.py), described
  as `lab` (no such interface), and the leading unknowns exercise fetchData.py's `break`.
  `scratch.sh reset` undoes it.
- **Recipe states:** `health` (golden, `health_seed.sh lab`) for `diagnostics_systemhealth_`;
  `diagnostics_traffic_` on the golden line. Users: http_setup's `limited` (refused: no
  Reporting privilege) and `readonly` (page-all, user-config-readonly).
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md` (re-read the file before
  writing: another session edits it). Check each on the throwaway first; a confirmed one
  where ferrowall differs from stock is also a ledger ruling:
  - traffic.volt's Top talkers table reads `item['rate_bits'+dir]` (no underscore; the
    answer has `rate_bits_in`/`rate_bits_out`), so a row's current bps is `undefined`: the
    "In max(bps)"/"Out max(bps)" cells never move from `0b` and the sort by current use is
    `NaN`. ferrowall reads `rate_bits_in`/`_out` (the evident intent);
  - `getRrdListAction()` calls `ksort($healthList)` before its `is_array()` check: when
    `health list` answers something that isn't JSON (configd's `Execute error`, as when
    listReports.py fails), PHP 8 throws a TypeError (500) instead of the empty list. Check by
    making listReports.py unrunnable on the throwaway (`chmod -x`), then reset;
  - fetchData.py's leading-NaN `break` leaves the row's later DS out, so one file's DS lists
    differ in length; `exportAsCSVAction()` pairs them by index under the first DS's
    timestamps, so later columns land under the wrong times. Check with the lab file's
    export;
  - `streamAction($poll_interval)` adds 1 to the raw path value: `stream/abc` is a TypeError
    (500) in PHP 8 rather than a refusal. Recorded as a case either way.

## Review Focus

1. **Leaving a page stops it.** Traffic polls `interface` every interval and `top` in a chain;
   Health has awaits in flight. After the page unmounts nothing more is fetched and no state
   is set (Power's final review found exactly this). Pinned in Task 4 by "leaving Traffic
   stops both pollers, even with a top call in flight" and in Task 5 by "leaving Health
   drops the answer still on its way".
2. **A slow `top` never overlaps itself.** traffic_top.py runs iftop for 2 s and resolves
   names; stock asks again only after the answer (or after the interval on a failure).
   Pinned in Task 4 by "a slow top answer is never asked twice at once".
3. **Rates follow the box's clock.** bps is `(bytes − last bytes) / (time − last time) · 8`,
   rounded, from the answers' own `time` (not the browser's interval), so a late answer
   doesn't spike the graph. Pinned in Task 4 by "the rate uses the box's time between
   answers".
4. **No data.** With no RRD files (Health disabled, or after Reset RRD data) the Health tab
   shows `No local data available.` and no chart, and the Settings tab still works. Pinned
   in Task 5 by "with no reports the graph says so and Settings still works".
5. **Stored choices that no longer fit.** A stored interface list naming interfaces that are
   gone, an interval outside 500–10000, or a `localStorage` that throws: the page falls back
   (`lan`,`wan`; 2000 ms clamped) and loads. Pinned in Task 4 by "stored choices that don't
   fit fall back".

---

### Task 1: `Diagnostics/Api/TrafficController`

**Files:**
- Create `crates/ferrowall-api/src/diagnostics/traffic.rs`; modify
  `crates/ferrowall-api/src/diagnostics/mod.rs`.
- Test: http cases `diagnostics_traffic_` (golden) in
  `crates/ferrowall-api/testdata/http/cases.json`, its prefix on the golden line of
  `tools/goldens/recipes.txt`; `crates/ferrowall-api/tests/http/diagnostics_traffic.rs` (and
  its `mod` in `tests/http/main.rs`).

**Interfaces:**
- Produces: `GET /api/diagnostics/traffic/interface` (configd's JSON as decoded:
  `{interfaces: {<name>: {name, "bytes received", "bytes transmitted", …}}, time}`),
  `GET /api/diagnostics/traffic/top/<names, comma-separated>` (`{<name>: {records: [{address,
  rname, rate_in, rate_out, rate_bits_in, rate_bits_out, cumulative_bytes_in,
  cumulative_bytes_out, …}], status?}}`, or `[]`), `GET /api/diagnostics/traffic/stream[/<poll>]`
  (server-sent events). Task 4 reads the first two. Tasks 4 and 5 declare these shapes as
  their own local types (`TrafficAnswer`, `TopAnswer`, `Talker`, `HealthAnswer`).

- [ ] **Step 1: Record the cases** (`diagnostics_traffic_`, golden): `interface_answer`
  (configd `interface show traffic`) then `interface`; `top_answer` (configd
  `interface show top 'vtnet0'`) then `top_lan` (`/top/lan`); `top_lan_lo` (`/top/lan,lo0`,
  with its own `_answer`, `'vtnet0,lo0'`); `top_unknown` (`/top/nosuch`: `[]`, no configd
  call); `top_absent` (`/top/opt9`: not in config, `[]`); `stream_word` (`/stream/abc`:
  stock's answer, see the bug list); `limited_refused` (`limited`, `/interface`). Never
  record a numeric `stream` (it doesn't end). If the resolver check fails, record only the
  configd cases for `top` (see the Global Constraints).
- [ ] **Step 2: Write the failing tests** in `tests/http/diagnostics_traffic.rs`:
  - `traffic_answers_like_php`: replays `diagnostics_traffic_` with `live_numbers` and the
    records of each `top` answer masked to `[]` on both sides (iftop's hosts differ run to
    run); asserts the case count;
  - `top_maps_devices_back_to_interface_names`: configd answers `interface show top
    'vtnet0'` with `{"vtnet0": {"records": [{"address": "192.0.2.1"}]}, "vtnet9":
    {"records": []}}`; `/top/lan` answers `{"lan": {"records": [{"address": "192.0.2.1"}]}}`
    (the unknown device dropped); configd answering `nonsense` gives `[]`;
  - `the_stream_relays_configd_as_events`: as `the_log_stream_relays_configd_as_sse`:
    `/stream/2` asks configd `interface stream traffic '2'` with a 3 s poll timeout and sends
    `text/event-stream`, `no-cache`; `/stream` asks with `'1'`.
- [ ] **Step 3: Run them.** `cargo test --offline -q --test http diagnostics_traffic`.
  Expected: FAIL (404).
- [ ] **Step 4: Implement** in `diagnostics/traffic.rs`: `pub(super) fn routes(api: &mut
  Endpoints)`, `async fn interface(call: Call) -> Reply`, `async fn stream(call: Call) ->
  Reply`, `async fn top(call: Call) -> Reply`, each following its PHP action line by line
  (`top`: an interface counts when it's in `<interfaces>` with a non-empty `if` and a
  non-empty `enable`; configd is asked only when one does, with
  `configdp("interface show top", [devices joined by ","])`; `stream`: the poll value as the
  parameter and `poll + 1` seconds as the timeout, a non-numeric value answered as stock's
  recording shows).
- [ ] **Step 5: Run them.** Expected: PASS. Then `sh tools/goldens/test_recipes.sh`.
  Expected: every case has its state.
- [ ] **Step 6: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 7: Commit.** Message: "Reporting: Diagnostics/Api/TrafficController".

### Task 2: The Health lab and `Diagnostics/Api/SystemhealthController`

**Files:**
- Create `tools/goldens/health_seed.sh` (mode `lab`, as the Global Constraints' lab); modify
  `tools/goldens/rerecord.sh` (state `health`), `tools/goldens/recipes.txt` (the state's
  comment line and `health diagnostics_systemhealth_`), `tools/goldens/test_recipes.sh`
  (`health` in its states).
- Create `crates/ferrowall-api/src/diagnostics/systemhealth.rs`; modify `diagnostics/mod.rs`.
- Test: http cases `diagnostics_systemhealth_` (state `health`);
  `crates/ferrowall-api/tests/http/diagnostics_systemhealth.rs` with
  `with_health_lab(&lab)` (in `tests/http/lab.rs`: answers `health flush …`,
  `interface monitor configure` and `service restart cron` with `OK\n`).

**Interfaces:**
- Produces: `GET|POST /api/diagnostics/systemhealth/{get,set}` (model `systemhealth`,
  `OPNsense\Diagnostics\SystemHealth`), `POST …/reconfigure`, `POST …/del_rrd[/<file>]`,
  `GET …/get_rrd_list` (`{data: {<topic>: [<item>…]}, files: [{key, filename}], interfaces:
  {<name>: {descr}}, result: "ok"}`), `GET …/get_system_health/<item>-<topic>/<detail>`
  (`{set: {count, data: [{key, values: [[ms, value|null]…]}], step_size}, title,
  y-axis_label, axis_formats, axis_labels, field_axes, field_scales, field_units,
  tooltip_formats, step, lastupdate}`), `GET …/get_interfaces`, `GET
  …/export_as_csv/<item>-<topic>/<detail>` (`;`-separated CSV, `iso_time` first). Task 5
  reads them all.

- [ ] **Step 1: The lab.** Write `health_seed.sh lab` and run it on a reset throwaway; check
  `configctl health fetch lab-traffic.rrd` answers the same twice, a minute apart, and that
  its first DS has five more values than the others.
- [ ] **Step 2: Record the cases** (`diagnostics_systemhealth_`, state `health`), in this
  order:
  - `list_answer` (configd `health list`, `live_numbers` not needed: the file set is fixed)
    then `rrd_list`; `interfaces`; `get`;
  - `fetch_answer` (configd `health fetch 'lab-traffic.rrd'`) then `lab_0`
    (`get_system_health/lab-traffic/0`), `lab_1`, `lab_9` (no such set: `count` 0);
  - `unknown` (`get_system_health/nosuch-traffic/0`: the error set) and `no_detail`
    (`get_system_health/lab-traffic`: detail -1);
  - `export_lab` (`export_as_csv/lab-traffic/0`: headers and the CSV), `export_unknown`;
  - `limited_refused` (`limited`, `get_rrd_list`); `set_readonly` (`readonly`, `set`);
  - `set_off` (`{"systemhealth": {"enabled": "0"}}`), `get_after`, `set_on`, `set_invalid`
    (`enabled: "x"`), `reconfigure_get` (`failed`), `reconfigure`, `del_get`;
  - `del_lab` (POST `del_rrd/lab-traffic.rrd`), `rrd_list_after` (with its own `_answer`),
    then `del_all` (POST `del_rrd`) last.
  If stock's `reconfigure` doesn't answer `OK` on the throwaway, record what it answers and
  ledger it.
- [ ] **Step 3: Write the failing tests** in `tests/http/diagnostics_systemhealth.rs`:
  - `system_health_answers_like_php_in_sequence`: replays the prefix on `with_health_lab`,
    the `get_rrd_list` answers unmasked; asserts the case count;
  - `the_list_groups_and_sorts_as_php`: the lab's config given `opt2` (descr `b`) and
    `opt10` (descr `A`) beside `lan` (no descr: its key), configd's `health list` answering
    `lan-traffic`, `opt2-traffic`, `opt10-traffic`, `system-processor`, `system-memory` and
    `ntpd`: `data` is `{"services": ["ntpd"], "system": ["memory", "processor"],
    "traffic": ["opt10", "opt2", "lan"]}` (traffic by description, `strnatcasecmp`: `A`,
    `b`, `lan`), `files` in `ksort` order, `interfaces` every configured interface's description;
  - `an_unreadable_list_answers_as_php`: configd answering `Execute error` gives what stock's
    recording of the check gave (a 500 if the bug is confirmed);
  - `del_rrd_flushes_the_named_report_or_all`: POST `del_rrd/x.rrd` asks `health flush
    'x.rrd'`, POST `del_rrd` asks `health flush *`; configd answering `Error` gives the
    UserException `failed to flush RRD data` (500 with its message).
  And in `systemhealth.rs`'s own tests, `csv_pairs_values_by_index_as_php`: two DS of
  lengths 3 and 1 give three rows, the second column empty in the last two.
- [ ] **Step 4: Run them.** `cargo test --offline -q --test http diagnostics_systemhealth`.
  Expected: FAIL (404).
- [ ] **Step 5: Implement** in `diagnostics/systemhealth.rs`: `const SYSTEM_HEALTH:
  ModelController` (`class: r"OPNsense\Diagnostics\SystemHealth"`, `name: "systemhealth"`),
  `pub(super) fn routes(api: &mut Endpoints)` (`get` and `set` through
  `SYSTEM_HEALTH.get`/`.set`, as `core/hasync.rs` does), `async fn reconfigure`, `async fn del_rrd`,
  `async fn get_rrd_list`, `async fn get_system_health`, `async fn get_interfaces`,
  `async fn export_as_csv` (each `(call: Call) -> Reply`), and `fn rrd_details(list:
  &Map<String, Value>, rrd: &str) -> Value` and `fn system_health(state: &AppState, rrd:
  &str, detail: &str) -> Value` shared by the last two. Each follows its PHP action line by
  line: `getRRDdetails` matches `itemName . '-' . topic`; `getSystemHealth` asks `health
  fetch` with the matched filename (`''` when none), keeps `sets[detail]`'s `ds` as
  `set.data`, drops `sets`, builds `title` (`<title> | <Item>` with `ucfirst`) and copies
  the seven metadata fields; `exportAsCSV` answers nothing for an empty set (as stock's
  recording shows).
- [ ] **Step 6: Run them.** Expected: PASS. Then `sh tools/goldens/test_recipes.sh`.
  Expected: every case has its state.
- [ ] **Step 7: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 8: Commit.** Message: "Reporting: the Health lab and
  Diagnostics/Api/SystemhealthController".

### Task 3: TimeChart for Traffic and Health

**Files:**
- Modify `ui/src/charts/TimeChart.tsx` and `ui/src/charts/TimeChart.test.tsx`.

**Interfaces:**
- Consumes: nothing new.
- Produces (all optional, existing callers unchanged): on `Series`, `color?: string`,
  `axis?: "y" | "y1"`, `unit?: string`, `format?: "metric"`; on `TimeChart`,
  `axisLabels?: { y?: string; y1?: string }`, `stacked?: boolean` (linear only),
  `stepped?: boolean`, `max?: number` (the y axis's top), `window?: number` (show only the
  last `window` ms, as Chart.js realtime's `duration`), `zoom?: { range: [number, number] |
  null; minRange: number; onRange: (range: [number, number] | null) => void }`, and
  `readout?: boolean`; `export function metric(value: number): string`
  (`HealthGraph._formatMetricValue`) and `export const CLASSIC_TEN: string[]`
  (colorschemes' `tableau.Classic10`).

- [ ] **Step 1: Write the failing tests** in `TimeChart.test.tsx`:
  - "a second axis draws on the right with its own label": two series, one `axis: "y1"`,
    `axisLabels` `{y: "Count", y1: "Rate"}` → both labels shown, the right axis's ticks
    from the y1 series' own maximum;
  - "stacked series add up": two series of 1 and 2 at the same times → the top line at 3;
    `stacked` with `logarithmic` doesn't stack;
  - "a stepped line holds each value until the next": the path uses horizontal then
    vertical segments;
  - "max fixes the axis's top and window keeps the last part": values above `max` are
    clipped to it; points older than `last − window` aren't drawn;
  - "dragging selects a range, narrower ones widen to minRange": a drag across the plot
    calls `onRange` with the dragged times; a drag shorter than `minRange` calls it with a
    `minRange`-wide range around its middle; with `range` set only points in it are drawn;
  - "the readout lists every series at the hovered time": hovering shows
    `label: value unit` per series (`%` without a space), metric values through `metric`;
  - "metric() reads as HealthGraph's": 999 → `999`, 0.12345 → `0.123`, 1.6 → `2`; 1500 and
    -2500 → what stock's `byteFormat(value, 0, true).trim()` gives (read `byteFormat` in
    `www/js/opnsense.js` and put its exact text in the test).
- [ ] **Step 2: Run them.** `cd ui && npx vitest run src/charts`. Expected: FAIL.
- [ ] **Step 3: Implement** them in `TimeChart.tsx`, keeping the existing tests green and
  the file's SVG approach; split the axis drawing into its own function if the component
  grows hard to read.
- [ ] **Step 4: Run them.** Expected: PASS; then `npx vitest run`, `npm run lint`,
  `npm run typecheck`. Expected: all pass.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Charts: a second axis, stacking, steps, zoom and a
  readout for Reporting".

### Task 4: Reporting › Traffic

**Files:**
- Create `ui/src/views/diagnostics/traffic.tsx` and `traffic.test.tsx`; modify
  `ui/src/pages.ts` (`/ui/diagnostics/traffic`).

**Interfaces:**
- Consumes: Task 1's `interface` and `top`; Task 3's `TimeChart` (`window`, `max`, `color`,
  `bubbles`) and `CLASSIC_TEN`.
- Produces: `export function rates(previous: TrafficAnswer, next: TrafficAnswer, field:
  "bytes received" | "bytes transmitted"): Map<string, number>` and `export function
  talkers(rows: Talker[], answer: TopAnswer, now: number, shown: string[]): Talker[]` (the
  Top talkers table's rows after one answer), both tested directly.

- [ ] **Step 1: Write the failing tests** (`traffic.test.tsx`, fake timers, answers from
  Task 1's recordings):
  - "the rate uses the box's time between answers": `time` 100.0 then 102.0, `bytes
    received` 1000 then 3000 → `rates` gives 8000 for that interface, whatever the browser's
    interval;
  - "the graphs plot the selected interfaces": with the stored choice absent, `lan` is
    selected (and `wan` when there is one); four charts titled `In (bps)`, `Out (bps)`,
    `Top hosts in (bps)`, `Top hosts out (bps)`; `interface` is asked every 2 s; the
    interval select offers 500 ms to 10 s and the max selects `Auto in`/`Auto out` to
    100 Gbps, each kept in `localStorage` under stock's keys
    (`api.diagnostics.traffic.interval`, `.max_in_bps`, `.max_out_bps`, `.interface`);
  - "a slow top answer is never asked twice at once": `top/lan` held unanswered for 10 s →
    asked once; answered → asked again at once; a failed answer → asked again after the
    interval; no interface selected → not asked;
  - "Top talkers keeps, sums and sorts rows as traffic.volt": `talkers` over two answers:
    totals add `cumulative_bytes_in/out`, the max columns follow `rate_bits_in/out` (the
    bug-list fix), a row missing from an answer shows `0b` current, a row unseen for 120 s
    goes, rows of a deselected interface go, the order is current in+out, then last seen;
    the table's columns are `Address`, `In (bps)`, `Out (bps)`, `In max(bps)`,
    `Out max(bps)`, `Total In`, `Total Out`, `Timestamp`, with `rname (address)` when named;
  - "stored choices that don't fit fall back": a stored interface list of `gone` → nothing
    selected and no `top` asked (as stock); a stored interval that isn't one of the select's
    options → 2 s; a `localStorage` whose `getItem` throws → `lan` and 2 s. The page loads
    in each;
  - "leaving Traffic stops both pollers, even with a top call in flight": unmount with
    `top` pending → no fetch after, the pending answer sets nothing.
- [ ] **Step 2: Run them.** `cd ui && npx vitest run src/views/diagnostics/traffic`.
  Expected: FAIL (no module).
- [ ] **Step 3: Implement** `traffic.tsx` as traffic.volt is: tabs `Graph` and
  `Top talkers`; interface colours from `CLASSIC_TEN` in the answer's order; the rate charts
  over the last 20 s, the top-host bubbles (radius 4) over the last 40 s, their readout
  naming the address; the pollers stop on unmount (an `alive` ref and an
  `AbortController`, as Power's fix did); `Promise`s never left unhandled.
- [ ] **Step 4: Run them.** Expected: PASS; then the whole UI suite, lint and typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Reporting: the Traffic page".

### Task 5: Reporting › Health

**Files:**
- Create `ui/src/views/diagnostics/health.tsx` and `health.test.tsx`; modify
  `ui/src/pages.ts` (`/ui/diagnostics/systemhealth`).

**Interfaces:**
- Consumes: Task 2's actions; Task 3's `TimeChart` (`axis`, `axisLabels`, `stacked`,
  `stepped`, `zoom`, `readout`, `logarithmic`) and `metric`; `forms/ModelForm` and
  `forms/useForm("OPNsense", "Diagnostics", "systemhealth")`.
- Produces: `export function healthSeries(answer: HealthAnswer, logarithmic: boolean):
  Series[]` (`_formatData`: `field_scales` applied, a value ≤ 0 dropped on a log scale,
  `axis`/`unit`/`format` from the metadata) and `export function minRange(stepMs: number):
  number` (`_getMinRange`), both tested directly.

- [ ] **Step 1: Write the failing tests** (`health.test.tsx`, answers from Task 2's
  recordings):
  - "the first category and subject load first": `diagnostics_systemhealth_rrd_list` →
    Category selects the first topic (shown capitalised), Subject its first item (an
    interface by its description), and `get_system_health/<item>-<topic>/0` is asked; the
    chart's title is the answer's `title`;
  - "granularity, stacked and logarithmic ask or redraw as opnsense_health.js": Granularity
    offers `1 minute (Default)`, `5 minutes`, `1 hour`, `24 hours` (values 0–3) and asks
    again with the new detail; Stacked and Logarithmic redraw without asking; choosing
    another subject clears Logarithmic; the axis label gains ` (logarithmic scale)`;
  - "healthSeries and minRange read as opnsense_health.js": `field_scales` 8 multiplies,
    log drops 0 and negatives, nulls stay gaps; `minRange` 60 000 → 300 000, 300 000 →
    1 800 000, 3 600 000 → 21 600 000, 86 400 000 → 604 800 000, more → 2 592 000 000;
  - "Export and Reset zoom": Export opens `export_as_csv/<item>-<topic>/<detail>`; after a
    drag, Reset zoom shows the whole range;
  - "the Settings tab saves, applies and manages reports": the `Enabled` checkbox from
    `get`; Apply posts `set` then `reconfigure`; `Show collected reports` lists `files` by
    `key` with a search box filtering by key and a delete posting `del_rrd/<filename>` then
    reloading the graph; `Reset RRD data` asks `Do you really want to reset the RRD graphs?
    This will erase all graph data.` and posts `del_rrd`;
  - "with no reports the graph says so and Settings still works": an empty `data` →
    `No local data available.`, no chart, no header controls; the Settings tab loads;
  - "leaving Health drops the answer still on its way": unmount with `get_system_health`
    pending → nothing set after.
- [ ] **Step 2: Run them.** Expected: FAIL (no module).
- [ ] **Step 3: Implement** `health.tsx` as health.volt and opnsense_health.js are: tabs
  `Health` and `Settings` (the apply bar on Settings only, as `data_exclude_scope` keeps it
  off the graph); the chart stepped, gaps spanned, the y1 axis on the right, the readout on
  hover; a Reset RRD data that also reloads the graph (stock leaves the old chart: ledger
  it as a ruling).
- [ ] **Step 4: Run them.** Expected: PASS; then the whole UI suite, lint and typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Reporting: the Health page".

### Task 6: Parity for Traffic and Health

**Files:**
- Create `tools/parity/sets/reporting.json`: every read and refusal of both prefixes that
  changes nothing (`interface`, `top/lan`, `top/nosuch`, `stream/abc`, `get_rrd_list`,
  `get_interfaces`, `get`, the `lab-traffic` and `nosuch` sets, `export_as_csv/lab-traffic/0`,
  `reconfigure` and `del_rrd` as GETs); no POST.
- Modify `tools/parity/src/masks.js` (`shape: true` for `/api/diagnostics/traffic/interface`
  and `/top/*`, whose numbers and hosts move), `README.md` (Status: Reporting part 1),
  `tools/release/README.md` (the `health` state and the set).

- [ ] **Step 1: The health state**, from a reset: `health_seed.sh lab`, http_setup's users,
  `port/test/configure.sh`, the wizard trigger cleared, this build deployed. Copy
  `/conf/config.xml`, then:
  - `bin/parity.mjs` over `/ui/diagnostics/traffic` and `/ui/diagnostics/systemhealth`;
    then `--self-check` on its `sigs.jsonl`;
  - `bin/api.mjs --set sets/reporting.json --ssh-port 10122 --verify-config <copy>`.
  Expected: match, every change detected, `config.xml` unchanged. A live difference the
  masks can't hold (a chart's clock ticks, the talkers' hosts) is a ruling naming it.
- [ ] **Step 2: The golden state again:** `reads.json` with `--verify-config` (its two
  System Health calls now answered) and the menus with `bin/menu.mjs` as `root`, `limited`
  and `deutsch`. Expected: reads 20/20, menus 0 differences.
- [ ] **Step 3: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 4: Commit.** Message: "Parity: Reporting part 1" with the run's results. Push,
  check `gh run list --branch rebuild`, then run `scratch.sh reset`.
