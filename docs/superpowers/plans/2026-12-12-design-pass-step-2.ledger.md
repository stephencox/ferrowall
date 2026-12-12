# SDD ledger — plan: /home/stephen/code/ferrowall/docs/superpowers/plans/2026-12-12-design-pass-step-2.md
Spec: docs/superpowers/specs/2026-12-12-design-pass-design.md (read). Start HEAD 5b2ba0c.

## Pre-flight
| Tasks | Shared | Found |
|---|---|---|
| 0 ↔ 3 | ui/src/grid/ModelGrid.tsx | different regions (statusled cell vs result state/search effect); no conflict |
| 1 ↔ 4 | ui/src/shell/Shell.tsx | Task 1 adds main data-path; Task 4 restructures main's rendering → Task 4 must keep data-path in the first render (carry in dispatch) |
| 1 → 6 | data-path, [data-grid] rows | timing waits on progressbar "Loading"; Task 3's bar is "Updating" and goes with fresh data — consistent |
| 1b ↔ 3 | revisit metric | baseline revisit has no store (expected higher); fine |
| 2 → 3 | peek(method,url,body) | signatures match |
| 4 → 5 | preload?/preloadPage | match |
| 0 | self | tests (computed colour, class) match code change |
| 1 | self | marker + summarize + bin consistent |
| 2 | self | generation rule tested by the in-flight test |
| 3 | self | Review Focus 3/4 tests match the failure/edit behaviour |
| 4 | self | Pages preload optional keeps existing tests typed |
| 5 | self | 100 ms timer + focus; consistent |
Rulings: Task 0 and Task 1b and Task 6 runs on the VM are the controller's (as step 1).
Task 0: dispatched (BASE 5b2ba0c, implementer a16d7429be3215d54, sonnet)
Task 0: implementer DONE 61472ca; reviewer a077c5d02d7161d53 (sonnet)
Task 0: minor (deferred): SystemStatus aria-hidden redundant (SvgIcon sets it); vip test findByText("BACKUP") single-row fixture assumption; SystemStatus colour untested
Task 0: complete (commits 5b2ba0c..61472ca, review clean)
Task 1: dispatched (BASE 61472ca)
Task 1: implementer adddef5228e9176e0 (sonnet)
Task 1: implementer DONE_WITH_CONCERNS 15b2d26 (concern: never run live — Task 1b is its first run)
Task 1: reviewer a334da140e8f52ff4 (sonnet); Task 1b baseline running (deploy of 15b2d26 ok)
Task 1: review Needs fixes — I1 negative inflight; I2 revisit wrong page; controller-confirmed ⚠️: data-path includes ?search but selector used pathname (33 pages)
Task 1: Ruling: reviewer Minor 1 (revisit refetch bleeds into next page's data) re-graded Important — it corrupts the measurement this task exists for — cost if wrong: one extra wait per revisit
Task 1: minor (deferred): every page is warm when measured (it was the previous page's "away"); streaming endpoints give data null; away timeout not guarded
Task 1: baseline run bcx52313z stopped (would use the buggy script)
Task 1: fix round 1/5 (5 addressed, 0 open — negative inflight, revisit wrong page, query-string marker, revisit refetch bleed, finally close; commits 15b2d26..63059dc)
Task 1: controller live smoke on 63059dc: all samples null (layout never found) — fix round 2 sent (implementer may run against 127.0.0.1:10544, read-only)
Task 1: fix round 2 commit 3b423a2 (warm-up on a real page, rows selector, stream requests excluded); live smoke: layout p95 66, data p95 655, revisit alias 337
Task 1: Ruling: timing covers every pages.json page ferrowall draws itself (legacy URLs like /interfaces.php included), skipping only pages shown as "opens in the PHP GUI" — the spec says "loads every page" and isSpaUrl (/ui only) would drop 63 pages incl. the known-slow interfaces.php — cost if wrong: a longer run
Task 1: fix round 2/5 (1 addressed, 0 open — live nulls; commits 63059dc..3b423a2)
Task 1: minor (deferred): single --only page warms up on itself (layout ~0); countsAsData anchors /api|/ferrowall at path start (no prefix mount)
Task 1: round 3 (scope ruling: legacy-URL pages) in progress
Task 1: round 3 commit a939615 (every page; PHP GUI pages skipped via data-php-gui)
Task 1: fix round 3/5 (1 addressed, 0 open — legacy-URL coverage; commits 3b423a2..a939615); controller live check after redeploy: skipped (PHP GUI): 1, layout p95 73
Task 1: complete (commits 61472ca..a939615, review clean after 3 rounds)
Task 1b: baseline running (bvk0l1cnc) on deployed a939615
Task 2: dispatched (BASE a939615)
Task 2: implementer a737e534f6bd8564c (sonnet)
Task 1b: complete — baseline (deployed a939615) out/timing-base.json: "timing: 235 pages; layout p95 177 ms (target 200); data p95 1441 ms; revisit p95 1465 ms (target 100)"; skipped (PHP GUI) 11; 42 over lines; layout null 1 (/interfaces.php?if=opt2), data null 8, revisit measured on 37 pages. Worst data: unbound/overview 3001, diagnostics/activity 2235, status_wireless 1969, dashboard 1776, kea leases4 1622. Worst layout: firmware#packages 571, wireguard#configbuilder 283, firmware#changelog 246, interfaces.php?if=opt3 231
Task 2: implementer DONE_WITH_CONCERNS 37207b1 → trailer corrected by controller (amend msg only) = 8fd4555; full-suite count missing (exit 0)
Task 2: review (opus) Needs fixes — I1 end-of-write drop untested
Task 2: Ruling: bump generation when a write ends too (reviewer Minor 1 → Important) — anti-goal "after any save the next read shows its effect"; a read in flight across a write's end may predate it — cost if wrong: a few reads not kept
Task 2: Ruling: test form() POST to …/search is a write (reviewer Minor 3 → Important) — untested Global Constraint — cost: one test
Task 2: minor (deferred→folded into fix msg as comment correction): sign-in path never settles so no end-drop (harmless: page navigates)
Task 2: ⚠️ carried to Task 3: call() returns the same object it keeps — callers must not mutate (check ModelGrid resultHandler)
Task 2: fix round 1 commit 4d5ffc2; re-review ace345baad54aae66
Task 2: fix round 1/5 (4 addressed, 0 open — end-drop test, bump on write end, form search write, sign-in comment; commits 8fd4555..4d5ffc2)
Task 2: minor (deferred): deferredFetch helper duplicates inline resolver setup in an older test
Task 2: complete (commits a939615..4d5ffc2, review clean)
Task 3: dispatched (BASE 4d5ffc2)
Task 3: implementer aac9c20a2b57134f2 (opus — Review Focus 3/4 + onResult aliasing)
Task 2: controller full suite (started mid-fix-round) 691/692 — the 1 failure was the new in-flight test run against the pre-fix lastData.ts (race with the implementer's edits); re-run at 4d5ffc2: api+lastData 20/20. Full count to come from Task 3's suite run.
Task 3: implementer DONE_WITH_CONCERNS d020000 — suite 699/699 (160 files); forgetAll added to test/setup.ts afterEach; onResult handlers mutate nothing
Task 3: found pre-existing request loops: vip + ipsec tunnels phase-2 grid re-search every render (inline requestHandler + onResult setState): ~40 searches/0.5 s (vip), 44 searches + 46 status POSTs/1 s (tunnels)
Task 3: controller live check (deployed a939615): /ui/ipsec/tunnels after settle = 542 search_phase2 + 542 legacy_subsystem/status in 3 s (~360 req/s, ships in 0.3.0); /ui/diagnostics/vip 0 (lab has no VIPs)
Task 3: Ruling: fix the vip + ipsec tunnels request loops in Task 3's fix round, each with a test that counts searches after settle — it's a speed bug in a speed step, and Task 3's onResult-on-kept-data touches the same path — cost if wrong: none (pure fix)
Task 3: minor (deferred): legacy_subsystem/status is a read-only POST but counts as a write (empties the store) — spec rule is "any other POST"; revisit in step 4 if measured
Task 3: review (opus) Approved — no Critical/Important
Task 3: Ruling: onResult receives kept data once at mount (reviewer ⚠️) — filter_rule draws its tree from onResult; no onResult feeds a savable form; CARP actions are separate enable/disable endpoints — cost if wrong: a page detail (e.g. vip "Carp allowed") shows last values until fresh data, < ~1 s
Task 3: ⚠️ useFlexGap on the grid root → desktop parity in Task 6 must stay 246/12
Task 3: minor (deferred): held().answer splices before checking at<0; beforeEach(forgetAll) redundant with setup.ts afterEach; forgetAll doesn't bump generation (test-only leak window)
Task 3: loop-fix round (controller ruling) sent to aac9c20a2b57134f2
Task 3: loop round commit 86e4b32 — 7 pages stable handlers; suite 701/701 (160 files); kea 'Add Reservation by MAC' flaked once (12 reruns pass)
Task 3: controller live (deployed 86e4b32): tunnels + vip 0 requests in 3 s after settle (was 1084)
Task 3: fix round 1/5 (loops) (1 addressed, 0 open; commits d020000..86e4b32)
Task 3: minor (deferred): loop tests use real-time 300/500 ms waits; identity-means-new-search only documented; ipsec/connections inline handler in a render helper (no loop)
Task 3: controller live: alias revisit shows no kept rows (refreshing 0, rows 0 at 30 ms; revisit 323 vs 337 base); audit log revisit not marked refreshing → round 3 sent (investigate live)
Task 3: round 3 commit 07cadc3 — isRead ignored trailing-slash search URLs (38 grids counted as writes); suite 703/703. Causes live: alias's mount POST list_categories empties store (rule); log grids POST non-search (rule) + validFrom=Date.now() in body; service/status on 21 pages empties store
Task 3: Ruling: extend reads with an explicit READ_POSTS allowlist of exact paths verified read-only in upstream PHP (list_categories, */service/status, legacy_subsystem/status, diagnostics/log/*…) — the spec's "any other POST drops everything" was my call and as written defeats the feature on most pages; an allowlist keeps the anti-goal safe (a missed read costs speed only, never correctness) — cost if wrong: an entry that writes would hide a change → each entry cites the upstream action
Task 3: Ruling: log answers not specially keyed (validFrom makes them miss) — cost: log revisits stay slow
Task 3: Ruling: fix alias handler dropping request (phrase/sort/paging never sent since 4030cf7) with a test — real user-visible bug found in scope — cost: none
Task 3: controller live (07cadc3): revisit auth/user 71, group 42, priv 105, tunables 90 ms
Task 3: round 4 commits 95e0caa (READ_POSTS: 26 exact paths, each citing upstream action) + 218f4f7 (alias request) — suite 707/707
Task 3: Ruling: accept implementer's stricter departures — log pattern /api/diagnostics/log/*/* (prefix would match …/clear, a write) and service/status listed per service — both narrow R1 — cost: fewer pages keep data
Task 3: controller live (218f4f7): revisit auth/user 58, tunables 82, alias 216 (grid mounts only after list_categories answers — Task 6 to investigate), audit 229 (validFrom), cron n/a (no rows)
Task 3: fix rounds 2-4/5 (all addressed, 0 open — slash URLs, READ_POSTS allowlist (26 entries verified upstream per entry), alias request; commits 86e4b32..218f4f7)
Task 3: minor (deferred): READ_POSTS test checks count only (not entry→proving URL); no query-string/odd-length alias_util/list cases; READ_POSTS verified against upstream PHP, not ferrowall's Rust handlers (port mirrors them)
Task 3: complete (commits 4d5ffc2..218f4f7, review clean after 4 rounds)
Task 4: dispatched (BASE 218f4f7)
Task 4: implementer ae56ebcc120cecf17 (opus)
Task 4: implementer DONE_WITH_CONCERNS bf4f0c6 — suite 723/723 (161 files); Breadcrumbs gained optional hostname; PhpGuiPage also waits for catalogue; page mounts under shell/menu error alert
Task 4: review (opus) Approved
Task 4: minor (deferred): boot promises lack early no-op catch (fast network failure → "Uncaught (in promise)"); guard banner shifts a mounted page down during load; no test for page mounting under shell/menu failure alert; duplicated deferred() helper; "page waits for catalogue" test doesn't preload the code
Task 4: complete (commits 218f4f7..bf4f0c6, review clean)
Task 5: dispatched (BASE bf4f0c6)
Task 5: implementer a02a13e8c4c5196f5 (sonnet)
Task 5: implementer DONE e0be461 — suite 728/728 (161 files)
Task 6: started early — deployed e0be461; desktop parity bow440ilh → out/speed-1
Task 5: review (sonnet) Approved
Task 5: minor (deferred): no hover test with ?query or #tab link; no enter/leave/enter test; query strip duplicated (Menu/destination/useLocation); effect cleanup doesn't reset pending ref
Task 5: complete (commits bf4f0c6..e0be461, review clean)
Task 6 step 1: UI 728/728 (161 files), tsc ok, biome src + tools/parity clean
Task 6 step 1: parity tool npm test 87/87
Task 6 step 3: desktop parity out/speed-1 (e0be461): pages 246 ok 234 diff 12 — same 12 pages and identical detail lines as step 1's design-3
Task 6 step 4: phone check (e0be461): FAILED 6 pages — same 6 as step 1's phone-3 (firmware #status/#plugins/#packages, diagnostics/firewall/log, systemhealth, trafficshaper statistics); 65 skipped
Task 6 step 5: timing out/timing-1.json (e0be461): "timing: 235 pages; layout p95 204 ms (target 200); data p95 824 ms; revisit p95 1110 ms (target 100)"; revisit median 125, 19/38 over 100; layout >200 on 14 pages (firmware#packages 781, auth/priv 364, firmware#changelog 343, bridge 324 …). vs base: layout p95 177→204, data p95 1441→824, revisit p95 1465→1110. Smoke vs full disagree (tunables 82 vs 556, auth/user 58 vs 233) → something in the full run's order empties the store
Task 6: investigation dispatched (targets missed)
Task 6: investigation (task-6-investigation.md): no store-emptying POST on revisited pages; full-run misses = CPU contention (other session) + Playwright polling overhead (6-219 ms, median 38); 4 full runs layout p95 204/129/68/62, median 37-44 vs base 109 → layout target met, 177→204 was noise. In-page revisit misses: logs ×6 (validFrom), alias ×3 (grid behind list_categories), activity (server top ~2.1 s). Layout >200 only firmware#packages (already 571 in base)
Task 6: Ruling: timing measures revisit (and layout) inside the page (performance.now + MutationObserver) not by Playwright polling — the target is what the user sees; polling adds up to 219 ms — cost: script change, tools/parity only
Task 6: Ruling: log grids keep their answer keyed without validFrom (revisits Task 3 R2) — shown marked "Updating" and replaced by the fresh answer; anti-goal holds (kept data never editable, any write drops it) — cost: a log revisit shows lines up to the previous visit's window for <1 s
Task 6: Ruling: alias page draws with kept categories (list_categories is a READ_POSTS read) and refreshes them at once — categories only feed row dots + filter options; the edit dialog loads its own fresh options — cost: dots/filter counts from the last visit for <1 s
Task 6: Ruling: add migration count_rules/count_outbound to READ_POSTS (verified read-only upstream) — cost: none
Task 6: Ruling: activity (server-side top ~2.1 s) and firmware#packages layout (renders every package, was 571 in base) → step 4 / step 3, not fixed here; routes in-page under target
Task 6: fix implementer a063e6522ee951a52 (opus), BASE e0be461
Task 6: fixes 82ef5ec d5c8eaf ecd49ea 89c53e6 — UI 732/732, parity tool 92/92
Task 6: fix review (opus) Approved — keyBody/searchKey consistent; log key = request+severity+history (drops only validFrom); alias categories never reach the dialog; migration counts read-only upstream AND in ferrowall's migration.rs
Task 6: minor (deferred): probe stamps "in DOM" not "painted" (browser layout of big tables not counted); same-path hash revisit can find another tab's grid; data floor mixes page and Node clocks; no direct keyBody/searchKey unit tests; log.test local store() helper
Task 6 step 5 (final, deployed 89c53e6): out/timing-2.json "timing: 235 pages; layout p95 41 ms (target 200); data p95 510 ms; revisit p95 84 ms (target 100)" — medians layout 30, data 140, revisit 52 (34 revisits); only over: diagnostics/activity 2179 (server top → step 4); no null layouts. TARGETS MET
Task 6: complete (commits e0be461..89c53e6; targets met; parity re-run on 89c53e6 in progress btq9wl71t)
Final review: dispatched a3270edb5ec2ce0d0 (opus), package review-5b2ba0c..89c53e6.diff
Final review (opus): Ready with fixes. Important: (1) vip CARP maintenance is a flip upstream, label from kept onResult data, panel not marked, stays after failed refresh; (2) row toggles live on kept rows; (3) before/after numbers mix probes (base used polling). Review Focus 1,2,4,5 pass; 3 fails for page data from kept answers. Disagrees with Task 3 onResult ruling (premise wrong for maintenance)
Final: Ruling: Task 3 onResult ruling revised — onResult gets a {kept} flag; vip ignores kept answers (CARP panel waits for fresh) — premise "separate enable/disable endpoints" was wrong for maintenance — cost if wrong: vip CARP panel shows a moment later on revisit
Final: Ruling: while a grid shows kept rows (refreshing), row toggles, row delete and bulk actions are disabled; edit/clone stay (their dialogs load fresh) — anti-goal "never save values not freshly loaded" — cost: <1 s of disabled controls on revisit
Final: Ruling: store keeps only answers a peek can use (POST reads: search* + READ_POSTS); GETs are not kept (reviewer Minor 1 → folded: secrets like generated keys and the catalogue stay out of memory) — cost: none today (no GET consumer)
Final: Ruling: fold in cheap minors — boot promises get a no-op catch; trust/cert requestHandler keeps the request (same bug as alias, user-visible); spec amended to name READ_POSTS and the kept-data rules
Final: Ruling: controller re-measures the baseline build (a939615 UI) with the in-page probe so before/after use one method
Final: fix wave a8480fb2c874918a3 (opus) dispatched (FIX_BASE 89c53e6); baseline UI a939615 built in scratchpad worktree base-a939615 for re-measure after parity btq9wl71t
Final: fix wave commits 84d34af 3715e73 55dcd20 a63d7a8 14d3303 b244e98 — UI 741/741 (161 files), tsc + biome clean
Final: Ruling: page-drawn Delete via rowCommands (alias_util table entries, fw_states kill) stays live on kept rows — a delete targets the specific item shown and can't invert like a toggle; a missing item is a no-op — cost if wrong: deleting an entry that changed in the last <1 s
Final: minor (deferred): 7 pages with inline requestHandler re-search on unrelated re-renders (no loop); boot test reads process via a narrow local interface (no @types/node)
Final: re-review (opus): all 6 ADDRESSED, no new Critical/Important
Final: parked — spec "Last data per page" says row actions wait for fresh data; page-drawn rowCommands (alias_util delete, fw_states kill, ipsec sessions connect/disconnect) are excepted — Ruling: real, doc-only; fix the wording in step 3's spec touch — cost: the spec overstates by one clause
Final: Ruling: ipsec sessions connect/disconnect from kept row.connected stays — separate endpoints, the click does what its label says (unlike CARP's flip) — cost: a no-op connect/disconnect if state changed in the last <1 s
Final: minor (deferred): sessions onResult select(row) from kept rows starts a phase-2 search from stale selection; tunnels selected id from kept rows feeds the phase-2 add link (form loads fresh)
Final: parity on 89c53e6 stopped (superseded by fix wave); baseline UI a939615 swapped onto the throwaway (server unchanged a939615..b244e98); in-page re-timing brlflz5ps → out/timing-base2.json
Final: in-page baseline (a939615 UI) out/timing-base2.json: layout p95 38, data p95 554, revisit p95 564 (median 113) — vs final layout 41, data 510, revisit 84 (median 52): revisit is the real gain; SPA layout/data unchanged within noise (the script never measures a full load)
Final: cold load (page.goto → page drawn, median of 5, same probe both builds): alias 427→147, cron 467→133, auth/user 435→136, tunables 183→134, interfaces.php?if=lan 172→130, dashboard 443→180 ms — the parallel boot's gain
Final checks on b244e98: timing out/timing-3.json "layout p95 44 ms (target 200); data p95 522 ms; revisit p95 82 ms (target 100)"; phone FAILED 6 = same 6 step-3 pages; desktop parity out/speed-3 pages 246 ok 234 diff 12, details identical to design-3. Parity tool 92/92, UI 741/741
Final: local CI ok (rust 871, audit, lint, secrets, parity 92, ui 741, freebsd built)
