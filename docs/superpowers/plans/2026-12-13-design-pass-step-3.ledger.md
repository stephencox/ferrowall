# SDD ledger — plan: /home/stephen/code/ferrowall/docs/superpowers/plans/2026-12-13-design-pass-step-3.md

Start: rebuild f133ab8 (plan commit). Spec: docs/superpowers/specs/2026-12-12-design-pass-design.md (reachable).
Desktop parity baseline: tools/parity/out/speed-3.log (246 pages, 12 diff). Timing baseline: out/timing-3.json.

## Pre-flight scan
| Tasks | Shared | Finding |
|---|---|---|
| T2→T4,T5,T6,T7,T8 | ListTable props (columns/card marks, commands, open, isChild, detail, select, head, footer, empty, tableProps) | consistent: T4 uses head+footer, T5 commands+open, T6 isChild+detail+footer, T7 footer+commands, T8 commands+select+footer+detail |
| T3→T4,T5 | STACKED_ROW/STACKED_CELL/stackedLabel | consistent; T3 leaves firmware tabs.tsx:167 and fw_log.tsx:283 to T4/T5 |
| T3 / T8 | same files www/interfaces_ppps.tsx, www/system_authservers.tsx, www/firewall_schedule.tsx (T3: Row copies + scroll boxes; T8: list at :99/:513/:116) | different regions, sequential: no conflict |
| T2 / T9 | GridCards.tsx (T2 consumes, T9 modifies) | T9 adds sort chips; must not change CardItem's shape T2 relies on — carry to T9 dispatch |
| T1→T3,T10 | phone check's isOwnUrl / skip rule | consistent |
| T1 self | test isOwnUrl vs Step 3 skip rule | agree |
| T2 self | tests vs interface | agree (detail colSpan = column count) |
| T3 self | test of media-query CSS in jsdom | plan gives a fallback (computed style) and asks to ledger which — ok |
| T4 self | "frame before rows" via useDeferredValue may not be observable in jsdom | see Ruling P2 |
| T5 self | duplicate-key check via console.error | agree |
| T6..T9 self | tests vs code | agree |
| T10 self | needs VM | controller's |
Ruling P1: every VM step (T1 step 5 baseline, T3 step 5 live check, T10) is run by the controller, not the implementer — implementers can't reach the lab credentials and the VM is shared state — cost if wrong: none (controller time).
Ruling P2: T4's "frame before rows" test asserts the frame is present right after render and the rows appear via findAll; if jsdom renders deferred rows in the same pass, the test may pass without the deferral — the binding check is T10's live timing (firmware#packages layout < 200 ms) — cost if wrong: a weaker unit test.
Ruling P3: T7/T8 per-file tests: "create one test per file that has none" — implementer may group several small files' tests in one new test file per directory if that's how neighbouring tests are organised — cost: none.
Task 1: dispatched aa8c98b578425b2db (sonnet), BASE f133ab8
Task 1: DONE 46dc2c3 (parity 92/92); review a2d310ff47a72e22c (sonnet) dispatched; controller baseline phone run bfb1opdg5 (deploy rebuild HEAD UI)
Task 1: review Approved (no Crit/Imp); ⚠️ placeholder timing + redirect-to-.php → resolve from baseline bfb1opdg5; minor (deferred): no test for /a/b.php (false)
Task 2: dispatched a3d8427f451c98310 (opus), BASE 46dc2c3
Task 2: DONE_WITH_CONCERNS c8ef6ef (src/table 12/12, suite 753/753); concerns: head not drawn on phone; footer/detail/empty cells take no props; firmware SearchHeading would duplicate headers. Fixed GridCards child indent (useFlexGap)
Task 2: review (opus) Needs fixes — 6 Important, all plan-mandated (interface can't carry later pages' desktop markup / phone header controls)
Task 2: Ruling: ListTable interface grows before Task 4 — spec "desktop DOM keeps what the parity tool reads" + anti-goal "every field stays reachable on a phone" — cost if wrong: a wider interface than needed:
  - `export interface ListCell { node: ReactNode; props?: TableCellProps }`
  - `rowProps?: (row: T, index: number) => TableRowProps` (desktop only: fw_log status tint, statistics pipe tint)
  - `footer?: ListCell[][]` (rows of cells with props; phone: each row's non-empty nodes in one line of the footer Paper)
  - `detailCells?: (row: T) => ListCell[] | undefined` (desktop detail row's cells when given; else one colSpan=columns cell with `detail`); `detail` stays the phone content
  - `tail?: ListCell[][]` (desktop: body rows after the data rows, shown with rows present; phone: each row's nodes after the cards in a plain Box, links stay links)
  - `phoneHead?: ReactNode` (drawn above the cards on a phone only; `head` documented desktop-only)
Task 2: Ruling: plan Task 4 "SearchHeading is head" is wrong — the search field becomes column 0's `header`, and also `phoneHead`; carry to Task 4 dispatch — cost: none.
Task 2: Ruling: firmware's display:none rows → pages filter the rows instead (reads the same to parity) — carry to Task 4 — cost: if parity counts hidden rows, Task 10 shows it.
Task 2: minor (deferred): drawn() duplicates GridCards' rest filter (differs on booleans); no test for null footer entry / detail returning ""/false; select.all shows on phone with no rows; Children.map footer flattening (goes away with the new footer shape)
Task 2: ⚠️ data-grid on custom lists changes timing's first-grid target and phone desktopGrids pairing from Task 4 on — controller watches in T3/T10 live runs (not a gap now)
Task 1 step 5 (controller): out/phone-step3-base.log — FAILED 36 pages (all "sideways scroll"), skipped (PHP GUI) 7. TARGET LIST: /ui/diagnostics/systemhealth; /ui/core/firmware#status #plugins #packages; /ui/diagnostics/firewall/log; /ui/trafficshaper/service/statistics; /diag_authentication.php; /system_advanced_admin.php; /system_general.php (+?savemsg=); /system_advanced_misc.php; /interfaces_ppps.php; /interfaces_ppps_edit.php (+?id=, ?id=0); /firewall_scrub.php (+?savemsg=yes); /firewall_scrub_edit.php (+?dup=, ?id=, ?id=1, ?id=2, ?dup=0); /services_ntpd.php; /firewall_schedule_edit.php (+?dup=, ?id=, ?id=0..2, ?dup=1); /status_wireless.php?if=opt3; /system_authservers.php?act=edit&id=1..3, ?act=new
Task 1: ⚠️ resolved — no placeholder page or redirect-to-stock page among the 36 failures; 7 skipped as placeholders
Task 1: complete (commits f133ab8..46dc2c3, review clean)
Task 2: fix round 1/5 (6 addressed, 0 open; commits c8ef6ef..83e013e)
Task 2: minor (deferred): position keys `footer-${String(at)}` (position is identity; comment on CellRow); detailCells [] draws empty tr; test spacing
Task 2: complete (commits 46dc2c3..83e013e, review clean)
Task 3: dispatched a051821f67ca804ef (sonnet), BASE 83e013e
Task 3: DONE aa85c08 (suite 769/769); concerns: ppps port sub-tables not in scroll box; networkinsight header row hidden below md; full-help switch under title
Task 3: review Approved (no Crit/Imp); ⚠️ theme breakpoints: 3 mentions in theme.tsx
Task 3: ⚠️ resolved — theme.tsx uses breakpoints.down() but doesn't redefine values: MUI default md=900, so 899.95px literal matches
Task 3: minor (deferred): networkinsight Export cell lacks STACKED_CELL; ids AlertInfo "Configured action" row unstacked; 899.95px literal instead of theme value; toBeVisible doesn't prove phone visibility; ui/tsconfig.tsbuildinfo untracked (should be gitignored)
Task 3 step 5 (controller): out/phone-t3.log — FAILED 22 (from 36). Fixed: diag_authentication, system_advanced_admin, system_general(+savemsg), system_advanced_misc, interfaces_ppps_edit(+2), firewall_scrub_edit(+5). Still failing, form pages (Task 3's): services_ntpd (488px: section head th with full-help switch, nested networks headers Iburst/Do not use), firewall_schedule_edit ×7 (414px: calendar th "December_2026"), system_authservers ?act=edit/new ×4 (629px: Hostname input 597px — cell grows to content). Lists (Tasks 7/8): interfaces_ppps.php, firewall_scrub.php(+savemsg), status_wireless.php?if=opt3. /ui pages: Tasks 4-6.
Task 3: confirmed gap (live) → fix round 1: below md the table/head/body stay display:table, so cells size to content and the scroll boxes can't constrain — Ruling: add STACKED_TABLE (Table, TableHead, TableBody block below md; desktop unchanged) applied wherever STACKED_ROW is — cost if wrong: none on desktop
Task 3: fix round 1/5 (re-review: addressed; live 390px: ntpd 390, schedule_edit 390, ?id=1 390, earlier-fixed pages still 390, interfaces.php?if=lan 390; authservers edit/new still 630 — cause: help text "Example: OU=Freelancers,O=Company,DC=example,..." unbroken; commits aa85c08..a45bacd)
Task 3: minor (deferred): plain heading TableRows inside block groups (schedule/scrub/general/ntpd) get anonymous table boxes below md — glance in shots
Task 3: fix round 2 — Ruling: help text in form rows wraps anywhere below md only (overflowWrap {xs:"anywhere", md:"normal"}) so desktop min-content widths don't change — cost: none on desktop
Task 3: fix round 2 live: authservers edit id=1/2 + new 390, admin 390, ppps_edit 390 — all Task 3 form pages fit. minor (deferred): round 2 test written after code (no RED)
Task 2 ruling check: signature.js reads only visible elements (visible() = getClientRects) → firmware filtering rows instead of display:none reads the same to parity
Task 3: fix round 2/5 (1 addressed, 0 open; commits a45bacd..6342330)
Task 3: complete (commits 83e013e..6342330, review clean; live: every Task 3 form page 390/390)
Task 4: dispatched a47b3f86a9c25f1ab (opus), BASE 6342330; carried rulings: SearchHeading → column 0 header + phoneHead; display:none rows → filtered rows; link rows → tail; updates footer → footer ListCells
Task 4: DONE b09726c (tabs.test 4, firmware 12/12, suite 775/775); concerns: changelog rows have no link in stock (tail link tested instead); frame-before-rows via Profiler; scroll buttons class-only; search typing not deferred
Task 4 live (controller): every firmware tab scrollWidth 390/390 (tabs overflow inside the scrollable Tabs — intended); timing --only: firmware#packages layout 36 ms (was 202), #status 62; NEW: packages revisit 181 ms — measured now because ListTable carries data-grid; its rows come from GET /api/core/firmware/info, which step 2 never keeps (GETs not kept) → Task 10 rules on it
Task 4: review (opus) Approved, no Crit/Imp; ⚠️ VM items resolved by controller live run (phone 390 all tabs, packages layout 36 ms); parity at Task 10
Task 4: Ruling: re-grade Minor 1 (deferred packages list shows old rows ~200 ms after a refresh → a second Lock/Unlock click acts on the old state) to Important — an action driven by stale data (spec anti-goal, step 2's rule) — fix: defer only the first draw (`deferred === NO_PACKAGES ? deferred : installed`); its covering test is a search test (reviewer Minor 2) — cost if wrong: one small fix round
Task 4: minor (deferred): typing during the first deferral restarts the 500-row render; WRAP_HELP name reused for status values (rename later); scroll buttons class-only test
Task 4: fix round 1/5 (2 addressed, 0 open; commits b09726c..9d0c792)
Task 4: complete (commits 6342330..9d0c792, review clean; live: all firmware tabs 390, packages layout 36 ms)
Task 5: DONE 61a9a11 (fw_log 6/6, suite 780/780; desktop table outerHTML identical); concerns: cards untinted (no GridCards hook; status column carries action); details dialog table new sx classes
Task 5 live (controller): /ui/diagnostics/firewall/log scrollWidth 390/390 (was 897)
Task 5: review Approved, no Crit/Imp; ⚠️ resolved: signature.js reads only Bootstrap classes (bootstrap-select/btn-group/pull-*/fa-check-square-o), never emotion classes → dialog's new sx classes are parity-neutral; data-grid wrapper checked at Task 10 parity; setup.ts:14 unstubAllGlobals restores matchMedia
Task 5: minor (deferred): phone test doesn't check the second card opens its own record; cards untinted (no CardItem tint hook); ui/tsconfig.tsbuildinfo untracked and not git-ignored (Task 10: ignore it)
Task 5: complete (commits 9d0c792..61a9a11, review clean; live 390)
Task 6: Ruling: brief's model doesn't match statistics.tsx — pipes/queues are a flat list (no expand); flows show via "Show active flows" and rules via "Show rules" checkboxes; the footer is the Legend (Pipe/Queue/Rule icons), not a total → rows = items with their rules flattened after them (queue and rule rows isChild), flows = `detail` (phone: "header: value" lines per flow) with `detailCells` keeping the desktop colSpan 3 + colSpan 4 cells, pipe tint = rowProps, Legend = footer ListCells, Loading row = empty while items undefined; "footer total" test → the legend shows on a phone — cost if wrong: a rework of one page
Task 6: dispatched ace0580551b5a5851 (sonnet), BASE 61a9a11
Task 6: DONE 1d8a636 (suite 785/785; desktop outerHTML identical in 8 states); concerns: PieChart wrapped legend no row gap (pre-existing)
Task 6 live (controller): /ui/trafficshaper/statistics 390/390, /ui/diagnostics/systemhealth 390/390
Task 6: review Approved, no Crit/Imp; ⚠️ resolved: PieChart.tsx:191 already wraps (controller grep); desktop DOM identity → implementer's 8-state outerHTML compare + Task 10 parity
Task 6: minor (deferred): no repeated-name key test; garbled last test title; TimeChart test's closest("div") nesting; cellsOf(row)[at] position coupling; flowLines evaluated on desktop
Task 6: complete (commits 61a9a11..1d8a636, review clean; live 390 statistics + systemhealth)
Task 7: dispatched a05039ad563db6a17 (sonnet), BASE 1d8a636 (13 files, one batch)
Task 7: DONE b59d5b9 52c7f87 (14 RED→GREEN, suite 802/802; desktop outerHTML identical for 13 files on stubs); ListTable gained cellProps(row), bodyProps, bare, no colspan=1; concerns: backup diff one card per line uncoloured; cards lack headers (pcap SRC/DST by order); dns/traceroute box-in-box
Task 7 live (controller): all 13 pages 390/390 (backup history, dns, fw stats, pcap, traceroute, networkinsight, dnsbl, unbound overview, status_wireless opt3, interfaces overview, openvpn export, alias, activity); note: activity's TablePagination actions extend to 405 inside a clipped box (page 390) → Task 9 ModelGrid
Task 7: review (opus) Needs fixes — 2 Important; ⚠️ desktop identity → Task 10 parity; Concern 1-3,5 verified inert/identical
Task 7: Ruling: Important 1 (backup diff as cards loses colour/monospace/indent; the page was not in the baseline failures) → keep the diff a plain table on every width (pre-wrap, break-all as before) — brief listed it, but the spec goal is a usable phone page, and the old table already fit — cost if wrong: none
Task 7: Ruling: Important 2 (card values without headers: status_wireless stations unreadable, empty values shift positions) → ListColumn gains `card: "labelled"`: the value shows on line two as "header: value" using the column's existing header (no new string, CardItem unchanged); apply to status_wireless (stations + other number columns), overview_cells Small multi-key, dnsbl tester's non-self-describing columns, and packetcapture SRC/DST (same mechanism, cheap) — cost if wrong: a little card density
Task 7: minor (deferred): dns/traceroute box-in-box (outlined Paper, cards flush, phoneHead px mismatch); keyer() rowKeys impure if ListTable gains state; loose "> 0 cards" tests (5 files); DetailRow colSpan=1 inconsistency
Task 7: fix round 1 f760ac6 live: backup history (byte-identical to 1d8a636, controller diff --stat empty), status_wireless, interfaces overview, pcap, dnsbl all 390/390
Task 7: fix round 1/5 (2 addressed, 0 open; commits 52c7f87..f760ac6)
Task 7: minor (deferred): dnsbl labels self-describing columns too; an empty/null labelled header would render ": value" (no caller)
Task 7: complete (commits 1d8a636..f760ac6, review clean; live 390 all 13)
Task 8: dispatched a45fca46bf44f1c9f (sonnet), BASE f760ac6
Task 8: DONE a88087f (RED all 4 pages, 33 tests; suite 812/812; desktop outerHTML identical incl. scrub selection)
Task 8: Ruling: schedules' ranges cell switches itself (table on desktop, lines on phone) instead of `detail` — detail would add a desktop row — cost: none
Task 8: Ruling: scrub's Add / move-to-end / delete-selected are `phoneHead` on a phone, not `footer` — the desktop keeps them where they were; footer would add desktop rows — cost: none
Task 8 live (controller): interfaces_ppps, firewall_scrub (+savemsg), firewall_schedule, system_authservers all 390/390
Task 8: review (opus) Approved, no Crit/Imp; ⚠️ data-grid wrapper → Task 10 parity
Task 8: minor (deferred): schedule card's block range lines + inline " · " separator; authservers last-server rule written two ways; sixth copy of the phone-detection expression (no usePhone hook)
Task 8: complete (commits f760ac6..a88087f, review clean; live 390 all 5)
Task 9: dispatched a7307224d0e3ab5a1 (opus), BASE a88087f; carried: CardItem shape unchanged; activity pagination 405px gap folded in if ModelGrid
Task 9: DONE c2570c7 (5 RED→GREEN, grid 62/62, suite 819/819); concerns: shell bar really 48/64 (mixin wins) so top from mixin; square header corners vs Paper radius; chips 32px < 44px touch rule; measure every render
Task 9 live (controller): 1440 px — grids that fit (category, cron, trafficshaper ×3, syslog ×2, routes) th position sticky top 64px, no non-visible ancestor; activity (1177>1110) and alias (1585>1110) scroll sideways and stay static by design; app bar measures 65 px (64 + 1 border) → 1 px overlap, cosmetic. 390 px: activity + alias 390/390, 11 sort chips each.
Task 9: review (opus) Needs fixes — Important 1: sort chips 32 px < spec's 44 px touch targets
Task 9: Ruling: reviewer's "PHONE_PAGINATION is scope creep" — it was in the controller's dispatch (activity 405 px gap carried from Task 7) — keep — cost: none
Task 9: minor (deferred): no chip for a sortable column with an empty label; window resize across the fit boundary corrects a frame late; landscape 48 px top + rounded-corner overlap (look in Task 10 shots)
Task 9: fix round 1 f6df33c live: all sort chips 44 px (activity, alias), pages 390/390
Task 9: fix round 1/5 (1 addressed, 0 open; commits c2570c7..f6df33c)
Task 9: complete (commits a88087f..f6df33c, review clean; live sticky 64px on fitting grids, chips 44px)
Task 10: started (controller runs it: VM verification), BASE f6df33c; throwaway reset + start + deploy running
Task 10: Ruling: ui/tsconfig.tsbuildinfo (tsc -b output, never tracked) → *.tsbuildinfo in .gitignore, own commit 301a871 — every implementer had to avoid staging it — cost: none
Task 10 step 2: phone: ok (out/phone-step3.log; skipped PHP GUI 7; from 36 failing at baseline)
Task 10 step 3: parity out/step3: 246 pages, ok 234, diff 12, detail lines identical to out/speed-3.log
Task 10 step 4: timing out/timing-step3.json: 235 pages; layout p95 40 (target 200); firmware#packages layout 26 (was 202); no page's layout or revisit >50 ms over timing-3.json; revisit p95 403 — the revisit set grew 34→39 because ListTable's data-grid makes 5 pages measurable; over step 2's 34-page set p95 is 79 (<100)
Task 10: Ruling: revisit over target on the 3 newly-measured pages (firmware#packages 403, firewall/log 210, firewall/stats 162) — each reads by GET (firmware/info, firewall/log, firewall/stats), which the spec never keeps, so a revisit is a fresh fetch; not a regression (unmeasured before, not slower); headline revisit p95 reported over step 2's page set (79) with the new pages listed — cost if wrong: a later speed task keeps these GETs (spec change needed)
Task 10 step 6: spec "Last data per page" wording applied
Task 10 step 5: shots out/shots-3 (28: 7 pages × 1440/390 × light/dark) for Stephen's review
Task 10: FINDING (shots): system_general.php at 390 — stacked labels overlap the field above. Cause: theme.tsx:89 MuiTableCell root height 36; on a table-cell it is a minimum, on Task 3's display:block cells it is a hard height, so taller fields overflow into the next row. Every STACKED_CELL page is affected. Also the Task 3 deferred minor is visible: plain heading rows (SYSTEM, NETWORKING) inside block groups draw as narrow anonymous tables.
Task 10: Ruling: fix both now, through Task 3's implementer (a051821f67ca804ef): STACKED_CELL / stackedLabel height auto below md (theme's 36 kept from md); heading rows in stacked tables get STACKED_ROW/STACKED_CELL so they span the width — un-defers that Task 3 minor because the shot shows it — cost if wrong: one fix round
Task 10: follow-up e45b354 live: system_general rows content-height (Hostname 101 px), heads block; 8 stacked pages 390/390; shot re-taken, phone + desktop look right
Task 10: follow-up re-review: both addressed, no new breakage (commits 301a871..e45b354); spec commit 044db2a
Task 10: complete (commits f6df33c..044db2a; phone ok, parity 246/12 identical, timing ruled, shots out/shots-3)
Final review: dispatched a37bb18e0cc3bc2e8 (opus) on f133ab8..044db2a
Final review (opus): With fixes — 3 Important: (1) system_advanced_firewall rows not stacked inside the stacked table (+ ids AlertInfo "Configured action" row); (2) shaper statistics card numbers unlabelled and shift on null; (3) scrub cards don't show enabled state. Rulings: agrees with all but qualifies Task 10 heading fix (incomplete), Task 7 labelled (no sweep of Task 6), timing (record the gap beyond the ledger)
Final: Ruling: re-grade Minor 1 (overview_cells Small card loses the first key's name — "12" with no "packets") to Important — same unreadable-values defect as Task 7 Important 2 — cost: one more item in the fix wave
Final: Ruling: re-grade Minor 2 (diag_authentication networks joined with "," can widen the page at 390 after a passed test) to Important — a page scrolling sideways on a phone is the step's core check; fix with overflowWrap below md only, not join(", ") (would change desktop text) — cost: none
Final: Ruling: timing gap (3 GET-backed pages revisit 162–403 ms) — record in the ledger committed beside the plan and in the next release notes, for step 4 — cost: none
Final: minor (deferred): empty label block above button rows (common.tsx Row title=""); firmware updates Current/New versions unlabelled; scrub select.all shows with zero rules; plus the reviewer's fine-to-leave list (fw_log tint, box-in-box, schedule separator, usePhone hook, keyer purity, drawn() booleans, 899.95 literal, loose tests, 1 px bar overlap, empty-label chip, resize frame, authservers rule two ways, WRAP_HELP name, DetailRow colSpan, empty detailCells row, TreeView empty fields, phone second-card test)
Final: Ruling: declined-to-judge items (sticky Save bar on legacy forms, full-screen page-owned dialogs below md) are not in step 3's plan → step 4 candidates — cost: none now
Final: fix wave dispatched a84b8c8abd1cee8b4 (sonnet), FIX_BASE 044db2a, 5 items
Final: fix wave DONE 57e54d0 (7 files RED→GREEN, suite 826/826; desktop outerHTML identical, statistics phone-only props); ListTable gains status?(row); concerns: scrub icon title 'Enable' on disabled rule (matches desktop), statistics rule cards show empty '#:' 'Bandwidth:', Small cards empty title
Final: fix wave re-review: 5 addressed, status prop inert when unset (desktop never reads it), no new breakage
Final: minor (deferred): scrub status icon title names the action ("Enable") not the state, as desktop; statistics rule cards show empty "#:"/"Bandwidth:" labels; Small cards' empty title slot (no visible gap)
Task 10 re-run on e45b354: phone ok (out/phone-step3b.log); parity out/step3b 246/234/12, detail lines identical to speed-3
Final: fix wave live 57e54d0: parity --only 6 pages ok 6/6; all 6 at 390/390; shots re-taken (advanced firewall stacked)
Final: complete — fix wave reviewed clean; suite 826/826, parity tests 92/92, tsc + biome clean; ledger committed beside the plan; workspace deleted; throwaway reset
