# Design pass, step 4: measure on the gateway, then speed phase 2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Find, on the real gateway, every server call still slower than 300 ms and make it
fast (parallel configd calls, or a read cache no older than 5 s). Close step 3's carry-overs:
- the revisit gap on three GET-backed pages;
- full-screen dialogs and a reachable Save on a phone;
- the user-visible deferred minors.

**Architecture:**
- **One list of read requests**, `ui/src/readPosts.json`, used three ways:
  - by the UI's last-data store;
  - by the parity tool's read-only guard, which lets a run on the gateway send nothing but
    reads;
  - by the server, to know which requests drop its read cache.
- **A new tool** `tools/parity/bin/calls.mjs` times every API call per page.
- **Server, `ReadCache`** (`crates/ferrowall-api/src/read_cache.rs`): keeps the answer of a
  named slow read for at most 5 s, refreshes it in the background, and is emptied by any write
  through ferrowall.
- **Server, slow calls** that run several configd actions one after another run them together.
- Which endpoints get which treatment comes from the gateway measurement (Task 3), by a fixed
  rule.

**Tech Stack:**
- Rust 2024, hyper 1 and tokio;
- React 19, MUI 7, TypeScript strict, Vitest and Testing Library, Biome;
- Playwright 1.65.1 in `tools/parity`.

**Spec:** `docs/superpowers/specs/2026-12-12-design-pass-design.md`. This is step 4 of "Order of
work": "Measure on the gateway, then speed phase 2 where needed". Read the "Speed, phase 2" and
"Speed, phase 1 → Last data per page" sections, and "Forms and dialogs". Step 3's ledger is
`docs/superpowers/plans/2026-12-13-design-pass-step-3.ledger.md`. Its `Final:` lines carry the
revisit gap and the phone items into this plan.

**Spec change in this plan (Stephen approves it with the plan):**
- "Last data per page" says a GET's answer is never kept.
- Task 6 adds an exact-path allowlist of three GETs whose answers are kept: firmware info, the
  firewall live log and the firewall statistics. Each is verified to carry no secret, and the
  spec sentence is amended to name them.
- Without it, those three pages can't meet the "revisit under 100 ms" target, because every
  revisit is a fresh fetch (162–403 ms measured at 0.4.0).

## Global Constraints

- Same pages, fields, menu structure, wording and actions as stock. Only presentation and speed
  change. Every field stays reachable on a phone (anti-goal).
- UI text is OPNsense's own msgids only, through `useTranslations()`. This plan adds no new
  string; "Updating" is the existing one for kept data.
- `tools/parity/src/signature.js` is not changed. The tool only gains timing checks and the
  read-only guard (spec: "The tool only gains the new mobile and timing checks").
- Desktop parity stays at 246 pages with the same 12 known differences, detail lines identical
  to `tools/parity/out/step3b.log`.
- **Phase 2 (spec, verbatim):**
  - "every server call still over about 300 ms gets one of: running its configd actions in
    parallel where a call makes several; a short-lived server cache for read-only status […]
    refreshed in the background, dropped on any write or configd action through ferrowall."
  - Changes made outside ferrowall "show within **5 seconds at most**: no cached value is older
    than 5 s."
  - "Each cached call gets a test proving that after a change through ferrowall the next read
    shows it, and that a value never outlives 5 s."
- **The anti-goals stand:**
  - a form never edits values that weren't freshly loaded;
  - after any save or action the next read shows its effect;
  - data from a kept answer never drives an action.
- **The home gateway is read-only.** Only Task 3's guarded calls run touches it, and Stephen
  runs that run himself in his own terminal, with his sign-in in the environment. The
  controller never types or handles that password.
- No new npm or crate dependency (downloads need Stephen's permission). `cargo` runs with
  `--offline`; never `npm ci` or `npm install`.
- `#![forbid(unsafe_code)]`, clippy clean, Biome clean, TypeScript strict, and no lint
  exemptions, `#[allow]` or disable comments. Follow `STYLE.md` and `ui/STYLE.md`.
- Phone detection becomes `usePhone()` (Task 7), the same expression as today:
  `!useMediaQuery(theme.breakpoints.up("sm"), { defaultMatches: true, noSsr: true })`. Lists
  become cards below `sm`, and forms stack below `md`.
- **Commits:**
  - use `git -c user.name="Stephen Cox" -c user.email="stephencoxmail@gmail.com" commit`;
  - the message ends `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`;
  - stage explicit paths.
- **Tests:**
  - vitest runs from `ui/` with `--maxWorkers=2`;
  - parity tool tests are `npm test` in `tools/parity`;
  - Rust is `cargo test --offline -p ferrowall-api`.
- **Throwaway VM** (`sh ~/vm/opn-26.7/scratch.sh start|reset`):
  - wait for SSH on 10122 after `start`;
  - deploy: `cd ui && npx --no-install vite build`, then
    `sh ~/vm/opn-26.7/deploy-ferrowall.sh`;
  - stock is on `127.0.0.1:10540`, ferrowall on `127.0.0.1:10544`;
  - the login goes through `PARITY_USER`/`PARITY_PASS` only;
  - the build VM never runs at the same time.

## Review Focus

1. **A save through ferrowall, then an immediate read of a cached endpoint, shows the
   change.** That includes a save on a legacy `.php` page and an action such as a service
   restart, not only model saves. Test in Task 4 ("a write empties the cache") and per endpoint
   in Task 5.
2. **A change made outside ferrowall shows within 5 s.** A background refresh never lets a value
   be served when it was computed more than 5 s ago, even if the refresh is slow or fails. Test
   in Task 4 ("never older than 5 s").
3. **A failed configd answer (error or timeout) is never kept.** The next read asks again. Test
   in Task 4.
4. **Kept firmware data never drives an action.** While the packages or plugins tab shows a kept
   answer, Install/Remove/Lock/Unlock/Reinstall wait for the fresh one. Test in Task 6.
5. **The read-only guard stops every write on the gateway**, including a POST a page sends on
   load. It aborts the request and lists it, and the run still completes. Test in Task 1.

---

### Task 1: One read list, and a read-only guard for the parity tool

The read POST allowlist lives in `ui/src/lastData.ts` (`READ_POSTS`, with a comment per group).
It moves to JSON so that the tool and the server can read it.

**Files:**
- Create: `ui/src/readPosts.json`. This is an object mapping each exact path to the reason it's
  a read; the reason is today's comment for its group. `*` is still one segment of any name.
- Modify: `ui/src/lastData.ts`. `READ_POSTS` becomes `Object.keys(readPosts)`; `isRead` is
  unchanged.
- Create: `tools/parity/src/reads.js`.
- Modify: `tools/parity/bin/timing.mjs`, so it uses the guard on every run.
- Test: `ui/src/lastData.test.ts`, `tools/parity/test/reads.test.js`.

**Interfaces:**
- Produces:
  - `ui/src/readPosts.json`. Task 4 reads it from Rust; Task 6 adds its GET sibling.
  - From `tools/parity/src/reads.js`:
    - `isReadRequest(method: string, url: string): boolean`. It follows the same rule as
      `lastData.isRead`: a GET or HEAD; a POST to a search endpoint (`/search_`, `searchItem`,
      `/search` as `lastData` matches them); or a path in `readPosts.json`. Any `.php` POST is
      not a read.
    - `guardReads(page): { blocked: string[] }`. It routes every request; a non-read is aborted
      with `route.abort("blockedbyclient")` and its `METHOD path` is pushed to `blocked`.

- [ ] **Step 1: Write the failing tests:**
  - `reads.test.js`, "a read is a GET, a search or a listed POST":
    - `isReadRequest("GET", "/api/x/y")` is true;
    - `isReadRequest("POST", "/api/firewall/alias/search_item")` is true;
    - `isReadRequest("POST", "/api/ipsec/service/status")` is true (it is listed);
    - `isReadRequest("POST", "/api/firewall/alias/set_item/1")` is false;
    - `isReadRequest("POST", "/system_general.php")` is false.
  - `reads.test.js`, "the tool and the UI read the same list": the keys of `readPosts.json`
    equal the paths the tool loads, and the list has more than 20 entries.
  - `lastData.test.ts`: the existing `isRead` cases still pass, and `READ_POSTS` equals
    `Object.keys` of the JSON.
  - A guard test (Review Focus 5), using a stub `page.route` that records the handler:
    - a POST to `/api/core/service/restart/x` is aborted and listed in `blocked`;
    - a GET is continued.
- [ ] **Step 2:** Run both suites. Expected: FAIL (no `reads.js`, no JSON).
- [ ] **Step 3: Implement.**
  - `timing.mjs` calls `guardReads(page)` after login.
  - It prints `blocked: <n>` and the list at the end; `blocked` is 0 on the throwaway.
- [ ] **Step 4:** Run `npm test` in `tools/parity` and, in `ui/`, `vitest run src/lastData.test.ts
  src/api.test.ts`, then tsc and biome. Expected: PASS, clean.
- [ ] **Step 5: Commit**: "Reads: one list for the UI and the parity tool's read-only guard".

### Task 2: Time every server call, per page

**Files:**
- Create: `tools/parity/src/calls.js`, `tools/parity/bin/calls.mjs`.
- Test: `tools/parity/test/calls.test.js`.

**Interfaces:**
- Consumes: `guardReads` (Task 1); `contextOptions`, `login` and `selectPages` as
  `bin/timing.mjs` uses them.
- Produces:
  - `summarizeCalls(records: {page, method, path, ms}[]): {path, method, count, median, max,
    pages: string[]}[]`, sorted by median, slowest first.
    - `path` drops the query string, and replaces a UUID or a run of digits after the last `/`
      with `*`.
    - `pages` is unique, in first-seen order.
  - `bin/calls.mjs --rust <url> --out <file.json> [--only|--except]`. For each page in
    `pages.json` it:
    - logs in once;
    - loads the page and waits for the network to be idle (15 s cap);
    - records each `/api/` request that finished, with
      `ms = timing.responseEnd - timing.requestStart`;
    - on completion writes `{ when, base, records, summary, blocked }`;
    - prints the endpoints with a median of 300 ms or more as `slow: <median> ms <method>
      <path> (<count>×, e.g. <first page>)`, then `blocked: <n>`.

- [ ] **Step 1: Write the failing tests** for `summarizeCalls`:
  - records `[{page:"/a", method:"GET", path:"/api/x/get?y=1", ms:400}, {page:"/b",
    method:"GET", path:"/api/x/get?y=2", ms:200}]` give one entry, path `/api/x/get`,
    count 2, median 300, max 400, pages `["/a","/b"]`;
  - `/api/x/item/0b1c2d3e-…` and `/api/x/item/17` both group under `/api/x/item/*`;
  - with two endpoints, the slowest median comes first.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement** `calls.js` and `bin/calls.mjs`, with the usage comment at the top as
  the other `bin/` scripts have it.
- [ ] **Step 4:** Run `npm test` in `tools/parity`. Expected: PASS. Then, on the throwaway,
  run `node bin/calls.mjs --rust http://127.0.0.1:10544 --out out/calls-throwaway.json`.
  Expected: it completes with `blocked: 0`.
- [ ] **Step 5: Commit**: "Parity: time every server call per page".

### Task 3: Measure on the gateway (controller and Stephen)

This task has no code. Its output is a ledger table, which Tasks 5 and 6 act on.

- [ ] **Step 1: Throwaway baseline.**
  - Run `calls.mjs` and `timing.mjs` on the throwaway (deployed at HEAD):
    `out/calls-throwaway.json`, `out/timing-step4-base.json`.
  - Ledger their summary lines.
- [ ] **Step 2: The gateway run.**
  - Ask Stephen to run, in his own terminal (not through the session, so that his sign-in stays
    out of the transcript):
    `cd ~/code/ferrowall/tools/parity && PARITY_INSECURE=1 PARITY_USER=root PARITY_PASS=… node bin/calls.mjs --rust https://gateway.cox-home.net:8443 --out out/calls-gateway.json`.
  - The gateway runs ferrowall 0.2.1. The server code is the same as 0.4.0's: there is no
    `crates/` change between v0.2.1 and v0.4.0. So its call times are this release's.
  - Expected: it completes with `blocked: 0`. Any blocked request is ledgered with the page that
    sent it, and must be explained before step 4.
- [ ] **Step 3: The slow list.**
  - Every endpoint whose gateway median is 300 ms or more goes in the ledger. Each row gives
    method, path, median, max, count, pages, and the handler's file (from
    `crates/ferrowall-api/src`).
  - Each row also gets one treatment, by this rule, in order:
    1. **parallel:** the handler runs two or more configd actions (or other waits) one after
       another, and none needs another's answer.
    2. **cache:** the handler only reads (no configd action that changes anything, no config
       write), and its answer depends only on its path, query and box state, not on the
       session or the user. Name the configd actions or files it reads.
    3. **keep:** it must be fresh every time (a check for updates, a test that runs something,
       a diagnostic that performs work). It gets a `Ruling:` line saying why.
  - Note: the three GET pages (firmware info, firewall log, firewall stats) are handled by
    Task 6 as well, whatever this task gives them.
- [ ] **Step 4:** Commit nothing. The ledger is committed with the plan at the end.

### Task 4: The server's read cache

**Files:**
- Create: `crates/ferrowall-api/src/read_cache.rs`.
- Modify:
  - `crates/ferrowall-api/src/lib.rs`: `AppState` gains `pub reads: read_cache::ReadCache`.
  - In `handle`, before routing, every request that isn't a read calls
    `state.reads.forget_all()`:
    - a POST not matched by `readPosts.json`'s rule;
    - any `.php` POST;
    - a `.php` GET whose query has `act=`, since a legacy page may act through a link;
    - the read rule is `isReadRequest`'s, ported.
- Test: unit tests in `read_cache.rs`; `crates/ferrowall-api/tests/read_cache.rs` for the
  request hook.

**Interfaces:**
- Produces:
  - `ReadCache::new(max_age: Duration, clock: Arc<dyn Fn() -> Instant + Send + Sync>) ->
    ReadCache`. `ReadCache::installed()` uses 5 s and `Instant::now`.
  - `ReadCache::get_or_run(&self, key: &str, run: impl Fn() -> Result<String, Error> + Send +
    Sync + 'static) -> Result<String, Error>`. It returns the value computed for `key` if that
    value was computed less than `max_age` ago; otherwise it runs `run` now and keeps an `Ok`.
  - **Background refresh:** a hit on a value older than `max_age / 2` returns it and starts one
    refresh in the background (`tokio::task::spawn_blocking`, at most one per key at a time).
    The refresh replaces the value only if no `forget_all` happened since it started.
  - `ReadCache::forget_all(&self)`: empties every entry and bumps a generation counter, which
    stops in-flight refreshes from writing.
  - `pub fn is_read_request(method: &hyper::Method, path: &str) -> bool`, from
    `include_str!("../../../ui/src/readPosts.json")`, parsed once (`LazyLock`).
  - Entries are only `String`s: callers cache configd answers or rendered JSON text.

- [ ] **Step 1: Write the failing tests** (a fake clock you advance):
  - "a value is kept for less than max_age": a run counter shows `run` once for two reads
    1 s apart.
  - "never older than 5 s" (Review Focus 2): at 4.9 s the value is served; at 5.0 s `run` runs
    again. With a background refresh that blocks, reading at 5.1 s doesn't serve the old value:
    it runs (or waits for) a fresh one.
  - "a failure is never kept" (Review Focus 3): `run` returns `Err` once, then `Ok("b")`. The
    first read is the error, the second runs again and returns `"b"`.
  - "a write empties the cache" (Review Focus 1): `forget_all()` after a read makes the next read
    run again. A refresh started before `forget_all` doesn't put its value back.
  - "the request hook": in `tests/read_cache.rs`, through the router, with a stub backend that
    counts configd calls:
    - a read POST (`/api/ipsec/service/status`) leaves a kept entry;
    - `POST /api/core/service/restart/x` empties it;
    - `POST /system_general.php` empties it;
    - `GET /firewall_schedule.php?act=del&id=0` empties it.
  - `is_read_request`: the same cases as Task 1's `isReadRequest` test.
- [ ] **Step 2:** Run `cargo test --offline -p ferrowall-api read_cache`. Expected: FAIL.
- [ ] **Step 3: Implement.** Use a `Mutex<HashMap<String, Entry>>` with `Entry { value, at,
  refreshing }`. No caller uses it yet.
- [ ] **Step 4:** Run `cargo test --offline -p ferrowall-api`, `cargo clippy --offline
  --all-targets -- -D warnings` and `cargo fmt --check`. Expected: PASS, clean.
- [ ] **Step 5: Commit**: "Server: a read cache no older than 5 s, emptied by any write".

### Task 5: Make the slow list fast

**Files:** each handler named in Task 3's slow list, plus a test beside each handler's existing
tests (`crates/ferrowall-api/tests/`).

**Interfaces:**
- Consumes: `state.reads.get_or_run` (Task 4), and `Configd::run_async` for parallel actions.
- **For each row of Task 3's list, by its treatment:**
  - **parallel:** start the independent actions together (`tokio::join!` over `run_async`, or
    `std::thread::scope` in sync code). Keep each answer's handling and the response
    byte-for-byte as before.
  - **cache:** wrap the slow read (the configd action text, or the rendered answer) in
    `state.reads.get_or_run(key, …)`. The key is the configd action text, or the method, path
    and query. Never put the session or the user in a cached value.
  - **keep:** no change.

- [ ] **Step 1: Write the failing tests, per endpoint.**
  - **cache:** "after a change through ferrowall the next read shows it":
    1. a stub configd answers `A`;
    2. the endpoint is read;
    3. a write POST is sent through the router;
    4. the stub now answers `B`;
    5. the next read shows `B`.

    Also "never outlives 5 s": with the fake clock advanced 5 s and no write, the next read
    shows `B`.
  - **parallel:** a stub configd whose every action sleeps 200 ms. The endpoint answers in under
    `200 × n − 100` ms, and its body equals the sequential version's (golden or the existing
    test's expectation).
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement**, one commit per area if the list spans several.
- [ ] **Step 4:** Run `cargo test --offline -p ferrowall-api`, clippy and fmt. Expected: PASS,
  clean. Deploy to the throwaway and re-run `calls.mjs`: each changed endpoint's median is
  under 300 ms, or the ledger says why not.
- [ ] **Step 5: Commit**: "Server: the slow reads are cached or run in parallel".

### Task 6: The three GET pages keep their last answer

**Files:**
- Modify:
  - `docs/superpowers/specs/2026-12-12-design-pass-design.md`, "Last data per page": "Only POST
    reads are kept" becomes "POST reads and the GETs in `READ_GETS` are kept", followed by: "a
    GET in `READ_GETS` is listed by exact path and carries no secret (firmware info, the
    firewall live log, the firewall statistics); every other GET's answer is never kept".
  - `ui/src/readPosts.json` gains its sibling `ui/src/readGets.json`, with exact paths:
    `/api/core/firmware/info`, `/api/diagnostics/firewall/log` and
    `/api/diagnostics/firewall/stats`, each with its reason.
  - `ui/src/lastData.ts`: `begin` keeps a GET whose path is in `READ_GETS`. The log's answer
    is keyed without its `digest` query, so a revisit finds the first page's answer.
  - `ui/src/views/core/firmware/tabs.tsx`, `ui/src/views/diagnostics/fw_log.tsx`,
    `ui/src/views/diagnostics/fw_stats.tsx`: each peeks its kept answer and shows it at once
    with the "Updating" marker ModelGrid uses (`aria-label={t("Updating")}`), until the fresh
    answer replaces it.
- Test: `ui/src/lastData.test.ts`, the three pages' tests.

**Interfaces:**
- Consumes: `peek` and `call` as `ModelGrid` and `alias.tsx` use them.
- On the packages and plugins tabs, while the rows come from a kept answer, every row command
  (Install, Remove, Reinstall, Lock, Unlock) and the updates tab's buttons are disabled. They
  enable when the fresh answer arrives (anti-goal; Review Focus 4).

- [ ] **Step 1: Write the failing tests:**
  - `lastData`:
    - a GET to `/api/core/firmware/info` is kept;
    - a GET to `/api/core/firmware/status` isn't;
    - two GETs to the log path, differing only in `digest`, share one key.
  - Each page: on a second render, with the kept answer present and the fresh one held, the
    kept rows show at once with the "Updating" marker.
  - Packages: while kept, the Lock command is disabled; after the fresh answer it's enabled.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement**, with the spec sentence changed in the same commit.
- [ ] **Step 4:** Run the touched tests, the suite, tsc and biome. Expected: PASS, clean.
- [ ] **Step 5: Commit**: "UI: firmware, the live log and the firewall statistics show their
  last answer on return".

### Task 7: Dialogs and Save on a phone

**Files:**
- Create: `ui/src/phone.ts`, exporting `usePhone(): boolean` (the expression in Global
  Constraints). Test: `ui/src/phone.test.ts`.
- Modify:
  - The six copies of the expression, to use `usePhone()`: `shell/Shell.tsx`,
    `grid/ModelGrid.tsx`, `grid/EditDialog.tsx`, `views/firewall/alias.tsx`,
    `www/firewall_schedule.tsx`, `table/ListTable.tsx`.
  - Every page-owned dialog whose content is a form, a details table or a list gets
    `fullScreen={usePhone()}`. A confirmation (a message and its buttons) stays as it is.
    - The candidates are the 44 files that draw a `<Dialog>`.
    - The final review named these: `fw_log` details, the ids alert info, the interface
      details, `TreeView`, the alias import and the unbound policies.
    - Classify every dialog and list each in the report.
  - `ui/src/table/stack.ts` gains `STICKY_SAVE`. Below `md` it is `position: sticky`,
    `bottom: 0`, `zIndex: 1`, `bgcolor: "background.paper"`, `borderTop: 1`,
    `borderColor: "divider"`; from `md`, nothing changes.
    - `legacy_page.tsx` `SaveRow` applies it to its row.
    - So does every legacy page whose Save row is its own: `system_general`,
      `system_advanced_admin`, `system_advanced_firewall`, `system_advanced_misc`,
      `firewall_scrub`, `firewall_schedule`, `interfaces_ppps`, `interfaces`,
      `system_authservers`, `services_opendns`, `diag_backup`, `views/core/firmware/settings`,
      `views/ids/index`, `views/ipsec/connections` and `views/wireguard/peer_generator`.
    - A Save outside a stacked table uses `forms/ActionBar` instead.
- Test:
  - `ui/src/table/stack.test.ts` for `STICKY_SAVE`'s CSS (sticky under `max-width:899.95px`,
    none from `min-width:900px`);
  - a phone test per named dialog (`.MuiDialog-paperFullScreen` present on a phone, absent on a
    desktop);
  - `legacy_page` and `system_general` tests: the Save row carries the sticky rule.

- [ ] **Step 1: Write the failing tests** listed above.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement.** The desktop markup stays the same: `fullScreen` is false there,
  and `STICKY_SAVE` is phone-only CSS.
- [ ] **Step 4:** Run the suite, tsc and biome. Expected: PASS, clean.
- [ ] **Step 5: Commit**: "UI: dialogs fill a phone, and Save stays in reach".

### Task 8: Phone polish from step 3's deferred minors

**Files and changes:**
- `ui/src/table/ListTable.tsx`:
  - `select.all` isn't drawn on a phone when there are no rows;
  - a `labelled` column whose header is empty or `null` shows its bare value (no `": "`).
- `ui/src/www/interfaces/common.tsx` `Row`: an empty `title` draws no label block below `md`,
  as `legacy_page`'s `SaveRow` already hides its empty cell.
- `ui/src/views/core/firmware/tabs.tsx`: the updates list's current and new version columns
  are `card: "labelled"`.
- `ui/src/views/diagnostics/dns_diagnostics.tsx`, `traceroute.tsx`: the outer `Paper` has no
  outline below `sm`, so the cards don't sit in a box inside a box. Use `variant` from
  `usePhone()`, or `sx` border `{ xs: 0, sm: 1 }`.
- `ui/src/views/diagnostics/fw_log.tsx`: the card's status is the action as a coloured chip, in
  `STATUS_COLORS`' colour, through `ListTable`'s `status` prop (added in step 3's final fix).
- Tests: one per change, in the files' existing tests.

- [ ] **Step 1: Write the failing tests.**
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement.** Desktop markup is unchanged.
- [ ] **Step 4:** Run the suite, tsc and biome. Expected: PASS, clean.
- [ ] **Step 5: Commit**: "UI: phone polish (select-all, empty labels, versions, outlines,
  log status)".

### Task 9: Verify on the throwaway (controller)

- [ ] **Step 1:** Reset and start the throwaway, wait for SSH, build and deploy HEAD.
- [ ] **Step 2: Phone check.** `bin/phone.mjs` gives `phone: ok`.
- [ ] **Step 3: Parity.** 246 pages, the same 12 differences, with detail lines identical to
  `out/step3b.log`'s.
- [ ] **Step 4: Timing.** `bin/timing.mjs` gives:
  - layout p95 under 200 ms;
  - revisit p95 under 100 ms over every measured page, including firmware#packages,
    firewall/log and firewall/stats;
  - `blocked: 0`.

  Ledger any page over its target, with a ruling.
- [ ] **Step 5: Calls.** `bin/calls.mjs`: every endpoint on Task 3's list that is now cached or
  parallel has a median under 300 ms. Ledger the before and after for each.
- [ ] **Step 6: Screenshots.** `bin/shots.mjs --out out/shots-4`, at 1440 and 390, light and
  dark, for:
  - `/system_general.php` (with the sticky Save);
  - `/ui/diagnostics/firewall/log` with its details dialog open, if `shots.mjs` can't open it
    then just the page;
  - `/ui/core/firmware#packages`;
  - `/ui/diagnostics/dns_diagnostics`.

  Look at the phone ones.
- [ ] **Step 7:** Run `cargo test --offline`, `npm test` in `tools/parity`, and the UI suite.
  Reset the throwaway.
- [ ] **Step 8: After release (Stephen):** once the gateway runs this release, he re-runs
  Task 3's gateway command, and the before and after go in the release notes ("the timing
  script's results recorded per release").
