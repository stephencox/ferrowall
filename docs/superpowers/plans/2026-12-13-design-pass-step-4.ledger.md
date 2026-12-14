# SDD ledger — plan: /home/stephen/code/ferrowall/docs/superpowers/plans/2026-12-13-design-pass-step-4.md

Spec: docs/superpowers/specs/2026-12-12-design-pass-design.md (read). Plan approved by Stephen 2026-12-13 ("approved, run it with subagents"), including Task 6's spec change.
Start: 3a44725 (plan commit) on rebuild.

## Pre-flight
| Tasks | Shared | Finding |
|---|---|---|
| T1→T2 | guardReads(page) | consistent |
| T1→T4 | ui/src/readPosts.json via include_str!("../../../ui/src/readPosts.json") | path resolves to repo/ui/src; distfile is `git archive` of the tag so ui/src ships in the port build — OK |
| T1→T6 | readPosts.json / readGets.json, lastData.isRead | consistent (tool treats every GET as a read) |
| T2→T3 | calls.mjs output | consistent |
| T3→T5 | slow list | T3 step 2 needs Stephen to run the gateway command — ordering ruling below |
| T4→T5 | ReadCache::get_or_run, forget_all | consistent |
| T7→T8 | usePhone(), ListTable.tsx | T8 after T7, consistent |
| T1 self | tests vs code | consistent |
| T2 self | tests vs code | consistent |
| T4 self | hook test "a read POST leaves a kept entry" but "No caller uses it yet" | conflict — ruling below |
| T5 self | depends on T3's table | OK |
| T6 self | log keyed without `digest` vs fw_log's 1 s incremental polls (digest=newest) | conflict — the poll's small answer would overwrite the kept seed; ruling below |
| T6 self | firmware info is fetched in views/core/firmware/controller.ts:356, not tabs.tsx | files list incomplete; implementer may touch controller.ts |
| T7 self | ui/src/phone.ts vs existing ui/src/test/phone.ts (test stub) | distinct modules, OK |
| T8 self | consistent | |
| T9 | consumes all | OK |

Ruling: T4's request-hook test seeds an entry with state.reads.get_or_run directly (counting runs), sends the request through the router, then checks whether the next get_or_run runs again — because no endpoint uses the cache until T5 — cost if wrong: none, the hook is what's under test.
Ruling: T6 keeps only fw_log's seed GET (empty digest, fixed limit; its URL is the same each visit), never a poll with a non-empty digest; no key rewriting — the plan's "keyed without digest" would let each 1 s poll's handful of entries replace the kept 10000 — cost if wrong: none for correctness; the kept seed is up to one visit old, shown with "Updating".
Ruling: order is T1, T2, T3 step 1 (throwaway baseline), then ask Stephen for the gateway run and carry on with T4, T6, T7, T8 while waiting; T3 steps 3 and T5 run when the gateway file exists; T9 last — the gateway run needs Stephen's own sign-in, which must not pass through the session — cost if wrong: none, T4/T6/T7/T8 don't consume T3.
Task 1: dispatched implementer ad3d8820fe522d356 (sonnet), BASE 3a44725
Task 1: implementer DONE a6dd91f; reviewer aa6a002ef8fe23240 (sonnet) on review-3a44725..a6dd91f.diff
Task 1: ⚠️ live blocked:0 and run-completes-with-abort → checked in Task 3 step 1 (throwaway run); accepted.
Task 1: minor (deferred): same-list test is tautological beyond >20 (assert known keys); route.continue/abort may throw after page close; reasons repeated per key.
Task 1: complete (commits 3a44725..a6dd91f, review clean)
Task 2: dispatched implementer a5f78a086e525a258 (sonnet), BASE a6dd91f; controller runs the VM half
Task 2: implementer DONE fea18f8; reviewer ad370b6679cf5b700 (sonnet)
Task 2: minor (deferred): late requests from the previous page can land on the next (finished.length=0 only); "blocked:" prefix shared by count and entries; no method-split/empty/record() tests.
Task 2: review clean; VM half (throwaway calls run) done by controller in Task 3 step 1.
Task 4: dispatched implementer a0790ae71bebccb19 (opus), BASE fea18f8 (out of order per pre-flight ruling, while the VM boots for Task 3)
Task 3: step 2 asked of Stephen 20:15; he started the gateway calls run 20:16 (out/calls-gateway.json)
Task 4: implementer DONE f6d9c5d (658 tests); concerns: dropped connection skips 2nd forget_all; no direct test of 2nd forget; no dedupe
Task 3: step 1 baseline running on the throwaway (deployed f6d9c5d)
Task 4: reviewer a4ef43b07ec1e6073 (opus). Task 6: dispatched implementer ab87e4eddba3ec8de (opus), BASE f6d9c5d (parallel with Task 4 review; Task 4 fix rounds, if any, are Rust-only)
Task 3: step 2 done — Stephen's gateway run 20:29 (out/calls-gateway.json): 216 pages, 665 records, 237 endpoints, 51 with median ≥300 ms (13 ≥1 s; top: GET firmware/info 9384 ms, traffic/top 3255, log configd/audit ~3000, activity 2344, firewall/log 1775). blocked: 1 — POST /api/core/firmware/check (sent on load by the firmware page; guard aborted it, gateway untouched). Slow list: workspace slow-gateway.md. First attempt exited on an empty PARITY_PASS (read -s gave no prompt); rerun with a prompt.
Task 3: step 3 classification dispatched to analysis agent a70c35d52f8ad3563 (opus) → slow-classified.md
Task 4: review a4ef43b07ec1e6073: Needs fixes — 1 Important (flaky refresh test, reproduced 1/300). Fix round 1 sent to a0790ae71bebccb19 (commit -o only its file; Task 6 implementer shares the worktree).
Task 4: minor (deferred): dropped client mid-write skips the 2nd forget_all (spawned work outlives handle; fix = forget after spawned work); hung refresh blocks further refreshes for its key until forget_all; unauthenticated non-reads empty the cache (scanners defeat it, perf → stock); JS-inherited rule treats a POST whose last segment starts "search" as a read; test MAX_AGE redeclared.
Task 4: ⚠️ detached configd actions (19 run_detached sites) land after both forget_alls → carried into Task 5 as a constraint: don't cache endpoints whose state a detached action changes (firmware status/info etc.) without forgetting when the job ends.
Task 4: fix round 1 → 685ae04 (test reads at 5.4 s; 500/500 loop); re-review a83bdf1d0aeb3e046 (sonnet)
Task 4: fix round 1/5 (1 addressed, 0 open — flaky refresh test; commits f6d9c5d..685ae04)
Task 4: complete (commits fea18f8..685ae04, review clean)
Task 3: step 1 done — throwaway (deployed f6d9c5d): calls out/calls-throwaway.json: 15 endpoints ≥300 ms (traffic/top 3485, activity 2169, firmware/info 557, service/search 551 …), blocked: 0. timing out/timing-step4-base.json: "235 pages; layout p95 67 ms; data p95 639 ms; revisit p95 985 ms", blocked: 0; over: core/service layout 215, activity revisit 2240, auth/priv 179, firmware#packages 985, tunables 101, firewall/log 244, firewall/stats 175. (Confirms Task 1's ⚠️: guard live, blocked 0, run completes.)
Task 3: step 3 done — classification slow-classified.md (analysis agent a70c35d52f8ad3563): parallel 16, cache 33, keep 2; families A service status, B/C model populate actions via with_context's PerRequest, D shared configd answers, E logs, F unbound qstats, G service list. firmware/check blocked on #checkupdate only — stock does the same (firmware.volt:666-680); guard right.
Ruling: Task 5 splits into 5a (configd-layer cache, allowlisted read-only actions, keyed by action text, consulted only by read requests) and 5b (parallel rows) — one area per implementer keeps each reviewable; rulings in task-5-rulings.md — cost if wrong: one extra review cycle.
Ruling: cache only from read requests (is_read_request), never inside a write — a write's own later status_of (reconfigure_now) would otherwise read a value cached earlier in the same write — cost if wrong: writes run uncached, as today.
Ruling: firmware (except feed) and ids actions never cached; other detached-action effects fall under the 5 s bound like outside changes — the firmware/IDS UIs reload the moment a job ends, other pages don't — cost if wrong: up to 5 s of a pre-job value on another page.
Ruling: no single-flight — two concurrent misses equal today's configd load — cost if wrong: dashboard cold load runs ifconfig twice, as now.
Ruling: dnsmasq/settings/get and ids/settings/get keep — cost is config parse, answer language-dependent.
Task 6: implementer DONE 5885eb1 (839 tests); concerns: kept log seed up to 10000 rows; raw if names briefly on revisit
Task 6: reviewer a24248dfc3383eefa (opus). Task 5a: dispatched implementer ad8b9d07202fc8df5 (opus), BASE 5885eb1 (Rust-only, commit -o; parallel with Task 6 review)
Task 6: review a24248dfc3383eefa: Needs fixes — 1 Important (fw_log Refresh fires from kept seed digest during the fresh seed → duplicate rows). Fix round 1 sent to ab87e4eddba3ec8de (commit -o).
Ruling: Task 6's extra disabling of the firmware status tab's audit/conflict menus while kept is accepted — both are drawn from info and run backend actions (anti-goal) — cost if wrong: two menus wait under a second on revisit.
Task 6: minor (deferred): untested failure paths (firmware kept info cleared on failed GET; fw_stats/fw_log kept cleared); no test for fw_stats stale-answer guard; StrictMode dev double-mount clears kept info; pre-existing: history-size change during pending seed overwritten, fw_stats unseen tab shows previous counts; 20000/30000 history sizes kept but never peeked (keptGet could require limit=10000); spec text needs rewrap.
Side request (Stephen 20:32): changelog on the package site — short design b2c3506 docs/superpowers/specs/2026-12-13-pkg-site-changelog-design.md (CHANGELOG.md, layout A), awaiting approval.
Side plan committed: docs/superpowers/plans/2026-12-13-pkg-site-changelog.md (run after step 4)
Side plan approved by Stephen 20:52 (run subagent-driven after step 4).
Task 6: fix round 1 → 64ea9ed (fetchNewer no-op while loading; 840 tests); re-review a29f7918423948350 (sonnet)
Task 6: fix round 1/5 (1 addressed, 0 open — fw_log Refresh from kept seed; commit 64ea9ed)
Task 6: complete (commits 685ae04..64ea9ed excluding docs b2c3506/b43ec98, review clean)
Task 7: dispatched implementer add1fdbbb0bf2c721 (opus), BASE 64ea9ed (UI; parallel with 5a Rust; commit -o)
Task 5a: implementer DONE 52f9cfb (684 tests); with_context(call,…), RequestConfigd, CACHED_ACTIONS; 7 with_fresh_context sites; found bug: DeviceField::set_value 500 when assign-opts lacks data (deferred)
Task 5a: reviewer aabda360137b7f400 (opus). Throwaway re-timing of 5a waits for Task 7's commit (deploy builds the UI from the working tree).
Task 7: implementer DONE 2b176f5 (849 tests); reviewer dispatched (sonnet)
Task 7: review aa1bea493c4fa7bf0: Approved. ⚠️ parity + browser sticky → Task 9.
Task 7: minor (deferred): interfaces.tsx Save/Cancel block→flex ActionBar (gap 8px vs " " ~4px) — watch in Task 9 parity; diag_backup Save sticky only within its section; ActionBar sx untested; sticky asserted only on SaveRow + system_general.
Task 7: complete (commits 52f9cfb..2b176f5, review clean)
Task 5a: review aabda360137b7f400: Needs fixes — 1 Important, a scope decision (get_tag_list 356 ms and ids search_policy_rule 373 ms untreated).
Ruling: dnsmasq/settings/get_tag_list → keep — its cost is the config parse and model build (no configd action), the same as dnsmasq/settings/get, ruled keep; caching rendered model answers is outside the configd-layer seam — cost if wrong: one 356 ms call stays.
Ruling: ids/settings/search_policy_rule → keep — its slow part is `ids list rules`, which the detached rule update changes and the IDS page re-reads; the firmware/IDS exclusion stands — cost if wrong: one 373 ms call stays.
Ruling: `'ids' status` (family A) stays cached and `interface gateways list -l` is accepted — read-only, and no detached job the UI re-reads on changes them; the "never ids …" ruling meant IDS's own actions, not the service status — cost if wrong: an IDS status up to 5 s old.
Task 5a: minor (deferred): replay_guided's blanket 5 s advance per configd answer would hide a misclassified write in replay sequences (make it opt-in to guest steps); endpoint tests missing for dhcrelay search_relay, health fetch, system openssl version, sysctl/locales variations; RequestConfigd::run_async duplicates Configd::run_async; DeviceField::set_value 500 when assign-opts lacks data (pre-existing, found by implementer).
Task 5a: complete (commits 2b176f5^..52f9cfb i.e. 52f9cfb, Important resolved by ruling)
Task 5b: dispatched implementer aeb4e7f6fb7cb7b36 (opus), BASE 2b176f5. Task 8: dispatched implementer a948145d8b2f5d2ff (sonnet), BASE 2b176f5 (UI vs Rust, commit -o).
Task 5a: throwaway re-time after 5a (out/calls-5a.json, blocked 0): 11 endpoints ≥300 ms (was 15). Gone: firmware/info 557, GET service/search 551 (dashboard ×6), list_rule_ids 493, interfaces_info 356, kea/ipsec/unbound status (×8–11 across pages), system log pkg. Left are single cold reads whose one configd action is inherent (activity 2127, traffic top 1745, states 455, pf_top 414, single-visit service statuses ~320-340) plus 5b rows (dnsmasq leases 552, system_information 345).
Task 8: implementer DONE 7baf923; full suite not re-run after last test fix → controller runs it
Task 8: review a843f7e8e88875e02: Approved, pending controller's suite/tsc/biome.
Task 8: minor (deferred): tool.test dns test name says desktop but asserts phone only; fw_log chip colour asserted for block only; empty-title Row not tested on a real page.
Task 8: controller verification at 7baf923: vitest 169 files / 856 tests pass; tsc 0; biome clean (429 files).
Task 8: complete (commits 2b176f5..7baf923, review clean)
Task 5b: implementer DONE 890d6cf e47bf71 (694 tests); Backend::prefetch + tokio::join!; concerns: configd-down logs x3; alias table_size outside prefetch
Task 5b: reviewer a5354c49320c3d753 (opus). Task 9: deployed e47bf71 to the throwaway; calls/timing/phone/parity chain running (out/calls-step4, timing-step4, phone-step4.log, step4)
Task 5b: review a5354c49320c3d753: Needs fixes — 1 Important (scoped prefetch threads lack tokio context → 5a background refresh never scheduled for prefetched actions). Fix round 1 sent to aeb4e7f6fb7cb7b36 (+ most_at_once pins, high-water reset).
Task 5b: minor (deferred): configd-down cold load logs the wait failure up to 3×; filter/search_rule's non_mvc_rules + rule stats still sequential after the model load (not in 5b's ruling).
Task 5b: fix round 1 → 1531108 (695 tests)
Task 5b: fix round 1/5 (2 addressed, 0 open — prefetch threads enter the tokio handle; most_at_once pins; commit 1531108)
Task 5b: complete (commits 7baf923..1531108, review clean)
Task 5: complete (5a 52f9cfb + 5b 890d6cf..1531108)
Task 9: first timing/calls run (deployed e47bf71) ran 22:12–22:18 while the 5b fix implementer ran the full cargo test suite on the same host: layout p95 229 ms (baseline 67, and layout is client-only), data p95 1909, 32 slow calls — host contention, not a measurement. Re-run on a quiet host after the final review's fix wave (out/calls-step4.json, timing-step4.json kept as the noisy run).
Final: whole-branch review dispatched a2294fceb37b7aa55 (opus) on review-3a44725..1531108.diff
Final: review a2294fceb37b7aa55: With fixes — Critical: ReadCache never evicts (live log digest polls, log searches' validFrom keys grow memory without a write); Important: `filter read log` polls with a digest cached → live log 1 s updates become ~3–4 s on a quiet log, against the amended spec.
Final: re-graded the reviewer's "must fix before release" 5a endpoint tests (dhcrelay search_relay, health fetch, system openssl version, sysctl/locales variations) to Important — the spec requires "each cached call gets a test" — enters the fix wave.
Final: Ruling: family E (log searches) stays allowlisted though its key (validFrom) never repeats — inherent cost, revisits are served by the UI's last-data; with eviction the entries are harmless — cost if wrong: gateway's configd/audit log searches stay ~3 s cold.
Final: minor (deferred): dropped client mid-write skips the 2nd forget_all (move it into the spawned task) — bounded 5 s; PerRequest::prefetch threads even when all would hit; InitialSetup special-cased by name in model.rs; ActionBar desktop spacing (interfaces.tsx etc.) — check in Task 9 parity.
Final: Declined-to-judge rulings: firmware/info parallel pkg queries' safety → Stephen's post-release gateway re-run (Task 9 step 8) + they are launcher.sh -u; detached-job ≤5 s staleness → existing ruling stands; other tabs' UI store per-tab by design; updates-tab buttons disabled while kept → plan-required; unauthenticated non-reads emptying cache → perf only; "search*" last segment rule → pre-existing, ledgered.
Final: fix wave dispatched ad171ad2ffdc6a0a9 (opus), FIX_BASE 1531108: eviction, live-log polls uncached, 5a endpoint tests
Final: fix wave DONE 201874f 97816dd d9a081c (706 tests)
Final: fix wave re-review a3050360a18bf7164: all 3 ADDRESSED, no new Critical/Important. Refreshing entries stay pinned ≤ ~132 s (configd 120 s deadline + 10 s connect), one per key.
Final: minor (deferred): read_cache module doc could state the ~132 s pin bound; per-limit stats keys (bounded by pruning).
Task 9: phone check at e47bf71 deploy: "phone: ok" (7 PHP GUI pages skipped).
Task 9: parity at e47bf71 (UI identical to HEAD; fix wave Rust-only): pages 246 ok 234 diff 12 — page list and detail lines identical to out/step3b.log (ActionBar spacing not flagged).
Task 9: deployed final d9a081c; host load 22 from other sessions' work (stockpred, fleet_server tests) — timing waits for loadavg < 5 (up to 60 min) before running (out/calls-step4-final, timing-step4-final)
Task 9: final calls/timing at d9a081c (out/calls-step4-final, timing-step4-final): host load 3.6 at start, 93 mid-run, 18 at end (other sessions) — still noisy. blocked 0 both.
Task 9: calls ≥300 ms, throwaway before (f6d9c5d) → after (d9a081c): 15 → 7. traffic/top 3485→1694; activity 2169→2081 (inherent, ruled keep); firmware/info 557→<300; service/search 551→<300; pf_top 525→454; list_rule_ids 493→<300; query_states 471→483 (search, per-phrase); dnsmasq leases 468→375; system_information 363→346 (two configd queries, now together); kea status 361→<300; interfaces_info 356→<300; ipsec status 354→<300; log/core/pkg 316→<300; captiveportal status 308→<300; unbound status 308→<300; new in after: firewall/stats 300 (borderline).
Task 9: timing final: layout p95 74 ms (target 200, base 67) ✓; data p95 544 (base 639); revisit p95 276 (base 985; target 100) ✗ on 39 revisit samples (p95 ≈ 2nd worst). Re-timed the 7 over-target pages 3× at load ~17: auth/priv 113–167 (base 179 quiet), firmware#packages 177–370 (base 985), activity 119–136, alias_util 102–126, monit 101–155, filter/#interface ≤109, log/core/system <100. firewall/log and firewall/stats revisits now under target ✓.
Task 9: Ruling: firmware#packages and auth/priv revisits stay over 100 ms — both now draw from kept data (packages 985 → ~180–370 under load); the rest is rendering hundreds of table rows, a render cost (virtualization/paging) outside step 4's data-speed scope; auth/priv's is pre-existing (179 on the quiet baseline) — cost if wrong: these two pages take ~0.2–0.3 s to redraw on return, and the plan's "revisit p95 < 100" is not met.
Task 9: Ruling: activity, alias_util, monit, filter/#interface revisits (100–155 ms) are counted as host-load noise, not regressions — the quiet baseline had them at 65–83, every re-time ran at load ~17 from other sessions, and no step-4 change touches their render path beyond kept data — cost if wrong: a real ~50 ms regression on those pages goes unseen until a quiet-host re-time.
Task 9: Ruling: authenticators::an_unreachable_server_fails_within_its_timeout_and_local_still_signs_in failed once (3.23 s vs its 3 s wall-clock bound) at host load ~20; pre-existing test (e693a8b, before step 4), untouched by the branch; passes 3/3 alone at load 3.5 — counted as load flake, not a step-4 regression — cost if wrong: a real sign-in slowdown with an unreachable RADIUS server goes unnoticed. Also: minor (deferred): that test's 1 s margin is load-sensitive.
Task 9: screenshots out/shots-4 (system_general, firewall/log, firmware#packages, dns_diagnostics, interfaces.php; 1440/390, light/dark): sticky Save on phone ✓, log status chip ✓, package cards ✓, DNS outline ✓; desktop interfaces unchanged.
Task 9: suites at d9a081c: cargo --workspace --no-fail-fast 939/939 (load 2–8); parity npm test 98/98; UI vitest 169 files / 856 tests; tsc 0; biome clean (432 files). Throwaway reset.
Task 9: complete (verification; step 8 — gateway re-run — after release, by Stephen)
Final: review clean after one fix wave (201874f..d9a081c). Plan complete.

## Appendix: slow endpoints classified (Task 3)

# Slow gateway endpoints, classified

Source: `slow-gateway.md` (51 rows, median >= 300 ms). Handler paths are under
`crates/ferrowall-api/src/` unless they start with `ferrowall-model/`, which means
`crates/ferrowall-model/src/`. The method was read-only analysis of the code at HEAD
(f6d9c5d), with no profiling. Where a cost is inferred rather than seen, the row says
"inferred". configd's own log on the gateway will confirm which actions each request runs.

Treatments:
- **parallel**: two or more independent configd actions (or other blocking reads) run one
  after another today. The count is given.
- **cache**: read-only, and the slow part depends only on box state. "configd layer" means
  the HTTP answer carries `gettext()` text (it depends on the user's language), so the key
  should be the configd action string (with its arguments), not the request.
- **keep**: as defined in the brief.

Nothing calls `state.reads.get_or_run` yet, apart from a test. Every row is still uncached.

| method | path | median | treatment | handler file:line | why (configd actions / files; one line) |
|---|---|---|---|---|---|
| GET | /api/core/firmware/info | 9384 | parallel (5) | core/firmware/info.rs:314 | `firmware tiers`, `firmware remote`, `firmware local`, `firmware changelog list`, `firmware product` run one after another; all are `launcher.sh -u` (unlocked), so they can run at once. The time is the slowest pkg query, so parallel caps it at that. Also cache at the configd layer (uses gettext "N/A"). |
| GET | /api/diagnostics/traffic/top/lan,wan | 3255 | cache | diagnostics/traffic.rs:78 | One action, `interface show top <devs>` (traffic_top.py runs `iftop -s 2` per interface), so about 2-3 s is inherent. Cache helps only polls and revisits within 5 s. |
| POST | /api/diagnostics/log/core/configd | 3072 | cache | diagnostics/log.rs:136 | One action, `system diag log <rows> <offset> <phrase> core configd <sev> <from>` (queryLog.py scans the log), so the time is inherent. The key includes the body. A free-text phrase will rarely hit; the first page will. |
| POST | /api/diagnostics/log/core/audit | 2930 | cache | diagnostics/log.rs:136 | Same as the configd log row (`system diag log ... core audit`). Inherent. |
| GET | /api/diagnostics/activity/get_activity | 2344 | cache | diagnostics/activity.rs:10 | One action, `system diag activity json` (activity.py samples `top`). Inherent. Cache helps only revisits within 5 s. |
| GET | /api/diagnostics/firewall/log/ | 1775 | cache | diagnostics/firewall.rs:111 | One action, `filter read log <limit> <digest>`. Inherent. The query is part of the key; the first load (no digest) hits on a revisit, but later polls with a new digest miss. |
| GET | /api/core/initial_setup/get | 1706 | parallel (4) | core/initial_setup.rs:27 (ferrowall-model/initial_setup.rs:51) | The InitialSetup model load runs `system list locales` and `system list timezones` (JsonKeyValueStoreField, no SourceFile), then `system sysctl gather` and `system sysctl defaults` (the Tunables model, tunable_field.rs:77), one after another through PerRequest. Also cache at the configd layer. |
| POST | /api/core/tunables/search_item/ | 1528 | parallel (2) | core/tunables.rs:33 (ferrowall-model/fields/core/tunable_field.rs:77) | `system sysctl gather` (the sysctl walk) then `system sysctl defaults`, independent. Also cache at the configd layer. |
| GET | /api/unbound/overview/rolling/* | 1521 | cache | unbound/overview.rs:110 | One action, `unbound qstats rolling <interval> <period>` (a duckdb query). The answer is the decoded JSON only, with no gettext, so the whole answer can be cached. |
| GET | /api/unbound/overview/rolling/24/* | 1448 | cache | unbound/overview.rs:110 | One action, `unbound qstats clients <interval> 24`. Same as the row above. |
| GET | /api/core/dashboard/product_info_feed | 1374 | cache | core/dashboard.rs:307 | One action, `firmware feed`, which fetches the forum RSS over the internet on every call (stock does too). Inherent. Cache helps the dashboard's repeated loads; a TTL of minutes would be the real fix, beyond the 5 s rule. |
| GET | /api/unbound/overview/totals/* | 1344 | cache | unbound/overview.rs:172 | `unbound qstats totals <n>` plus an Unbound model load. Blocklist categories are translated optgroups, so cache at the configd layer. |
| POST | /api/diagnostics/firewall/query_pf_top | 1000 | cache | diagnostics/firewall.rs:399 | One action, `filter diag top` (pftop.py), with no arguments. Search, paging and the rule filter run in Rust afterwards, so caching the configd answer serves every body. |
| POST | /api/diagnostics/firewall/query_states | 968 | cache | diagnostics/firewall.rs:329 | One action, `filter list states <phrase> <rows> <offset> <rule> <sort>` (its arguments come from the body). Interface naming uses gettext "loopback", so cache at the configd layer. |
| GET | /api/diagnostics/systemhealth/get_system_health/opt2-packets/* | 958 | cache | diagnostics/systemhealth.rs:258 | `health list` then `health fetch <file>`. They are dependent (the file comes from the list), so not parallel. `health list` is also asked by `get_rrd_list` on the same page. No gettext. |
| GET | /api/diagnostics/firewall/list_rule_ids | 909 | cache | diagnostics/firewall.rs:521 | One action, `filter list rule_ids`. Used by both the States and pf_top pages. No gettext. |
| POST | /api/dnsmasq/leases/search/ | 843 | parallel (3) | dnsmasq/leases.rs:170 | `dnsmasq list leases`, `interface list ifconfig` (its answer is unused, kept as PHP does) and `interface list macdb`, independent, plus a Dnsmasq model load. Also cache. |
| GET | /api/core/service/search | 745 | cache | core/service.rs:30 | One action, `service list` (pluginctl checks every service). Descriptions are gettext'd, so cache at the configd layer. Paging runs in Rust, so every body hits. The dashboard polls this. |
| POST | /api/core/service/search | 667 | cache | core/service.rs:30 | Same as the GET row. |
| GET | /api/diagnostics/firewall/stats | 645 | cache | diagnostics/firewall.rs:195 | One action, `filter read log 5000`, then counting in Rust. Labels "loopback" and "other" are gettext'd, so cache at the configd layer. Inherent. |
| GET | /api/diagnostics/system/system_temperature | 586 | cache | diagnostics/system.rs:309 | `system sensors` then `system sysctl values <names>`, dependent. `type_translated` uses gettext, so cache at the configd layer. The dashboard polls this. |
| POST | /api/captiveportal/service/status | 547 | cache | base/api_mutable_service_controller_base.rs:182 | Status family A. |
| POST | /api/firewall/filter/search_rule | 543 | parallel (4) | firewall/filter.rs:396 | `filter list non_mvc_rules`, plus the Filter model load's `filter list diverts`, `interface gateways list -g` and `interface gateways list` (family B), plus `filter rule stats` with show_all. Independent. Legacy fields are gettext'd, so also cache at the configd layer. |
| POST | /api/ipsec/service/status | 535 | cache | base/api_mutable_service_controller_base.rs:182 | Status family A (`'ipsec' status`). |
| POST | /api/unbound/service/status | 531 | cache | base/api_mutable_service_controller_base.rs:182 | Status family A. |
| POST | /api/kea/service/status | 531 | cache | base/api_mutable_service_controller_base.rs:182 | Status family A (the enabled check is `Enabled::Own`). |
| POST | /api/dhcrelay/settings/search_relay | 526 | cache | dhcrelay/settings.rs:85 | `service list dhcrelay` (pluginctl) plus a DHCRelay model search. Cache at the configd layer. |
| POST | /api/hostdiscovery/service/status | 524 | cache | base/api_mutable_service_controller_base.rs:182 | Status family A. |
| POST | /api/radvd/service/status | 522 | cache | base/api_mutable_service_controller_base.rs:182 | Status family A (the enabled check is `Enabled::Always`). |
| GET | /api/interfaces/overview/interfaces_info | 504 | parallel (3) | interfaces/overview.rs:326 (parse_if_info :125) | `interface list ifconfig`, `interface routes list -n json` and `interface address` (+ `interface list stats` when detailed), independent. Also cache at the configd layer (gettext "Unassigned Interface"). The dashboard polls this. |
| GET | /api/firewall/filter/list_categories | 500 | parallel (3, inferred) | firewall/filter_base.rs:331 | No action of its own. The FILTER load runs the 3 populate actions of family B one after another. The answer has no gettext, so the whole answer can be cached too. |
| POST | /api/kea/leases4/search/ | 432 | parallel (2) | kea/leases.rs:189 | `kea list leases4` and `interface list macdb`, independent. Also cache (no gettext). |
| POST | /api/kea/leases6/search/ | 426 | parallel (2) | kea/leases.rs:189 | `kea list leases6` and `interface list macdb`. Same as the leases4 row. |
| GET | /api/routing/settings/search_gateway | 415 | parallel (2) | routing/settings.rs:224 | `interface list ifconfig` and `interface gateways status`, independent. Status text is gettext'd ("Pending", warnings), so also cache at the configd layer. The dashboard polls this. |
| GET | /api/firewall/source_nat/list_categories | 402 | parallel (3, inferred) | firewall/filter_base.rs:331 | Same code as the filter list_categories row (family B). |
| GET | /api/diagnostics/system/system_mbuf | 395 | cache | diagnostics/system.rs:34 (passthrough :53) | One action, `system show mbuf` (netstat -m). No gettext, so the whole answer can be cached. The dashboard polls this. |
| POST | /api/interfaces/assignment/search_item/ | 390 | cache | interfaces/assignment.rs:34 | No action of its own. DeviceField post_load (ferrowall-model/fields/interfaces/device_field.rs:30) runs `interface list assign-opts`, and its optgroups are gettext'd, so cache at the configd layer. |
| POST | /api/dnsmasq/service/status | 389 | cache | base/api_mutable_service_controller_base.rs:182 | Status family A. |
| GET | /api/firewall/source_nat/get | 387 | parallel (3, inferred) | firewall/source_nat.rs:96 | A FILTER load for `general` only, so it runs the 3 populate actions of family B. Option labels are gettext'd, so also cache at the configd layer. |
| POST | /api/ipsec/spd/search | 386 | cache | ipsec/spd.rs:11 (status.rs:141) | `ipsec list spd`, plus the Swanctl model loaded twice (reqid_links calls swanctl_items twice, each in its own with_context). No gettext. |
| GET | /api/dnsmasq/settings/get | 383 | keep | dnsmasq/settings.rs:207 | The answer carries translated option labels (language). Its populate actions (`dnsmasq list dhcp_options(6)`) are `cache_ttl:-1` in configd already, so no slow action is left to cache below the answer. The cost is config parse and model build. It could be cached if the key carries the UI language. |
| POST | /api/ids/settings/search_policy_rule | 373 | cache | ids/settings.rs:125 (ferrowall-model/ids.rs:154) | `ids list rules` (query_rule_info) plus an IDS model load. Action labels are gettext'd, so cache at the configd layer. |
| POST | /api/ipsec/sad/search | 369 | cache | ipsec/sad.rs:15 (status.rs:141) | `ipsec list sad`. Same shape as the spd row. |
| GET | /api/dnsmasq/settings/get_tag_list | 356 | cache | dnsmasq/settings.rs:316 | No action of its own: config interfaces plus a Dnsmasq model load. Labels are config data with no gettext, so the whole answer can be cached. |
| POST | /api/firewall/one_to_one/search_rule | 335 | parallel (3, inferred) | firewall/one_to_one.rs:26 (filter_base.rs:261) | A FILTER load (family B), then a second with_context for Networks::new (the Alias and Category models). Also cache at the configd layer. |
| GET | /api/core/backup/backups/this | 329 | parallel (N files) | core/backup.rs:102 | Reads and fully parses every `/conf/backup/config-*.xml` one by one, only to read `<revision>`. Parse them at once, or better, stop at `</revision>`. The whole answer has no gettext, so it can also be cached (a save adds a backup, and that write empties the cache). |
| GET | /api/ids/settings/get | 321 | keep | ids/settings.rs:161 | IDS model `general` nodes with translated option labels (language), and no configd action in the handler. The cost is config parse and model build. It could be cached if the key carries the UI language. |
| GET | /api/diagnostics/system/system_information | 312 | parallel (2) | diagnostics/system.rs:134 | `firmware product` and `system openssl version`, independent. `updates` and "Licensed until" are gettext'd, so also cache at the configd layer (`firmware product` is shared with firmware/info). The dashboard polls this. |
| POST | /api/interfaces/overview/interfaces_info | 311 | parallel (3) | interfaces/overview.rs:326 | Same as the GET row. |
| GET | /api/diagnostics/system/memory | 304 | cache | diagnostics/system.rs:83 | One action, `system show vmstat_mem`. No gettext, so the whole answer can be cached. |
| POST | /api/ids/service/status | 304 | cache | base/api_mutable_service_controller_base.rs:182 | Status family A. |

Counts: **parallel 16**, **cache 33**, **keep 2**.

## Families (one shared treatment each)

**A. Service status: 8 rows** (captiveportal, ipsec, unbound, kea, hostdiscovery, radvd,
dnsmasq, ids; monit and syslog use the same code). The code is
`MutableServiceController::status` at `base/api_mutable_service_controller_base.rs:182`,
which calls `status_of` at :68. It runs configd `'<svc>' status` (an rc.d status or
pluginctl), plus a model load for `is_enabled` when the service isn't running.

Treatment: **cache** the `'<svc>' status` answer by that action string, inside `status()`
only. The widget captions are gettext'd, so the JSON must not be cached.
`reconfigure_now` (:129) also calls `status_of` and must keep reading fresh. A read sent
during a reconfigure runs under the new generation and may be kept, so a cached
`status_of` there could predate the reconfigure's own stop.

**B. Filter model load: 5 rows** (filter and source_nat `list_categories`, `source_nat/get`,
`one_to_one/search_rule`, and part of `filter/search_rule`).
- `FILTER` (`firewall/filter_base.rs:17`) loads `Filter.xml`, where `divert-to`, `gateway`
  and `replyto` are JsonKeyValueStoreFields with no SourceFile.
- Their `post_load` (`ferrowall-model/fields/json_key_value_store_field.rs:199`) runs
  `filter list diverts`, `interface gateways list -g` and `interface gateways list`.
- They run one after another, once per request, through `PerRequest` (`backend.rs:318`).
  This is inferred from the code; configd's log on the box will confirm it.

Treatment, primary **parallel (3)**: prefetch them concurrently. The better fix is the
seam below (C), so that every Filter load on every endpoint hits the cache.

**C. Model populate actions in general.** These are initial_setup (locales, timezones,
sysctl), tunables (sysctl gather and defaults), assignment (`interface list assign-opts`)
and family B. They all go through `with_context`
(`base/api_mutable_model_controller_base.rs:666`), which builds a fresh `PerRequest` over
`state.configd`. If `PerRequest` asked `state.reads` for a read-only action, one change
would cache every model's populate actions. These answers are language-free: translation
happens after, in the field. The parallel rows in this family would then mostly hit.

**D. Shared configd answers across endpoints.** Keyed by action string, one entry serves
several rows:
- `interface list ifconfig`: interfaces_info, search_gateway and dnsmasq leases. The
  dashboard fires the first two concurrently.
- `interface list macdb`: kea leases4/6 and dnsmasq leases.
- `firmware product`: firmware/info and system_information.
- `filter read log`: firewall/log and firewall/stats (different arguments, so separate
  keys).
- `health list`: get_system_health and get_rrd_list.

`ReadCache::get_or_run` has no single-flight: two concurrent misses both run the action.
That matters for the dashboard's simultaneous calls.

**E. Logs** (`diagnostics/log/*/*`, `log.rs:136`): one `system diag log`, keyed by the
body. **F. Unbound qstats** (`unbound/overview.rs:110`, `:172`). **G. `service list`**
(`core/service.rs:30`), the GET and the POST.

## firmware/check on load

`ui/src/views/core/firmware/controller.ts:173-194` (`start(hash)`) sends `GET running`.
Only when the hash is `checkupdate` (the dashboard's "Click to check for updates" link) and
nothing is busy does it wait 2 s, send `GET running` again, and then
`backend("check")`, which is `POST /api/core/firmware/check`. `#status` never sends it.

Stock does the same: `firmware.volt:666-680` (opnsense/core) runs `backend('check')`
after 2 s only for `#checkupdate`. Stock differs in one place: when an action is already
busy, it reattaches with `backend('audit')`, a POST. Ferrowall's `reattach()` only tracks
and sends no POST. The check really starts an update check, so the guard was right to
block it.

## Appendix: Task 5 rulings

# Task 5: controller rulings on Task 3's slow list (read with task-5-brief.md)

The slow list is the gateway run (Stephen, 2026-12-13): `slow-gateway.md` (51 endpoints with median ≥ 300 ms) and its classification `slow-classified.md` (same directory). Task 5 is split into two implementer tasks, run one after the other:

- **5a — the configd-layer read cache** (all "cache" rows and families A, B/C, D, E, F, G).
- **5b — parallel actions** (the "parallel" rows).

## 5a: cache at the configd layer, for read requests only

1. **The seam.** Add a backend wrapper that serves an allowlisted, read-only configd action through `state.reads.get_or_run(<action text>, …)`. Everything else passes straight through to configd.
   - The key is the exact action text, arguments included.
   - The cached value is configd's raw answer. That keeps translated text, and the session and user, out of the cache, because translation happens after, in Rust.
   - The `run` closure must be `'static`. `Configd` is `Clone`, so clone it in.
2. **Only read requests use it.** A request where `read_cache::is_read_request(method, path)` is false never consults the cache; it always runs fresh.
   - Why: a write runs `forget_all` at its start. A cached read inside the same write would then be kept under the new generation and served again later in that write. An example is `reconfigure_now`'s `status_of` after its own stop.
   - Carry the read flag to where `with_context` builds `PerRequest`, and to any handler that calls configd directly. Find the cleanest way, for example a field on the request or context the handlers already get.
3. **Where it applies.**
   - `with_context`'s `PerRequest` wraps the cached backend. This puts every model's populate actions behind it: family B and C, Filter diverts and gateways, locales, timezones, sysctl, assign-opts.
   - Each "cache" row's handler calls configd through it.
   - Families A, D, E, F and G as listed.
4. **The allowlist.** It is an explicit list in one place, matching exact action texts or exact prefixes up to an argument.
   - **Allowed (read-only):**
     - `<svc> status`;
     - `service list`;
     - the `interface list …` reads: `ifconfig`, `macdb`, `assign-opts`, `stats`;
     - `interface routes list -n json`, `interface address`;
     - `interface gateways list`, `interface gateways list -g`, `interface gateways status`;
     - `interface show top …`;
     - `filter list diverts`, `filter list rule_ids`, `filter list states …`, `filter list non_mvc_rules`, `filter diag top`, `filter read log …`;
     - `system list locales`, `system list timezones`;
     - `system sysctl gather`, `system sysctl defaults`, `system sysctl values …`;
     - `system show mbuf`, `system show vmstat_mem`, `system sensors`, `system diag activity json`, `system diag log …`, `system openssl version`;
     - `health list`, `health fetch …`;
     - `unbound qstats …`;
     - `ipsec list spd`, `ipsec list sad`;
     - `kea list leases4`, `kea list leases6`, `dnsmasq list leases`;
     - `firmware feed`.

     Check each against how ferrowall actually spells the action.
   - **Never allowed:** any other `firmware …` action, and any `ids …` action. A detached firmware or IDS job changes their answers after the request's `forget_all`, and the UI reloads them the moment the job ends.
   - For each allowed action, check the detached-action sites (`grep -rn "run_detached\|detached(" crates/ferrowall-api/src`). If a detached action changes that action's answer and the UI re-reads it right when the job ends, drop the action from the list and note it in the report. Otherwise the 5 s bound covers it.
5. **No single-flight.** Two concurrent misses both run configd, which is the same load as today.
6. **Tests.** Follow the brief's Step 1, per family, through the router with a stub configd:
   - "after a change through ferrowall the next read shows it": a write POST in between, and the stub's answer changes;
   - "never outlives 5 s";
   - plus "a write request never reads a cached answer": a write that runs an allowlisted action calls configd even when the cache holds that action;
   - plus "a non-allowlisted action is never cached".

   One family-level test is enough where endpoints share the same code path. Say which endpoints each test covers.

## 5b: parallel

- Run the independent actions together, for:
  - `firmware/info` (5);
  - `interfaces_info` (3, or 4 when detailed);
  - `dnsmasq/leases/search` (3);
  - `kea/leases4/search` and `kea/leases6/search` (2);
  - `routing/settings/search_gateway` (2);
  - `diagnostics/system/system_information` (2);
  - `initial_setup/get` (its independent model populates);
  - `tunables/search_item` (gather and defaults).
- The `core/backup/backups/this` revision read should stop parsing at `</revision>`, or parse the files at once; pick the simpler of the two.
- Family B's prefetch is not needed once 5a caches it, but the first, cold load still runs three actions one after another. Prefetch them together if it can be done without restructuring the model load. Otherwise leave it and say so.
- Each answer, and the response, stays byte-for-byte what it was. Test as the brief's Step 1 "parallel" case says: a stub sleeping 200 ms per action gives under `200 × n − 100` ms, and the body equals the existing expectation.

## Keep (no change)

- `dnsmasq/settings/get` and `ids/settings/get`: the cost is the config parse and model build, and the answer is language-dependent.

## After release (Task 9 step 8)

Task 9: step 8 done 2026-12-14 — Stephen's gateway run with 0.4.2 (the step 4 server code; 0.4.1 to 0.4.2 changed no speed path), `tools/parity/out/calls-gateway-042.json` against the 0.4.0 baseline `out/calls-gateway.json`: 216 pages both, 652 records (665), blocked 1 both (POST /api/core/firmware/check, the guard). Endpoints with median ≥300 ms 51 → 38, ≥1 s 13 → 9. firmware/info 9384 → 5621 ms (the pkg queries run together; 3 samples 5.6–6.2 s); the services' status 530 → 20–35 ms median (first page of an area ~550 ms, the next pages within 5 s from the read cache: ipsec 11 calls, kea 8, unbound, …); interfaces_info 504 → 164, search_gateway 415 → 183, system_mbuf 395 → 188, backups/this 329 → 64. Unchanged (configd's own work on a first load, cached only for polls and revisits within 5 s): traffic/top 3255 → 4056 (3 samples 3.3–5.1 s, iftop's sampling; the call's only change is the cache routing), activity ~2.3 s, firewall/log ~1.8 s, initial_setup ~1.5 s, tunables ~1.5 s, unbound overview ~1.3–1.4 s. Not credited to step 4: log/core/configd 3072 → 491 and log/core/audit 2930 → 427 (one read each, no step 4 change on that path: the logs' size), product_info_feed 1374 → 667.
