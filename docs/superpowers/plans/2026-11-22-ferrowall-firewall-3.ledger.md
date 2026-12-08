# SDD ledger — plan: /home/stephen/code/opnsense-rs/docs/superpowers/plans/2026-11-22-ferrowall-firewall-3.md
Spec: docs/superpowers/specs/2026-11-16-upstream-submission-design.md (reachable)
Pre-flight: T1→T2,T3,T4: filter_inc helpers (move_config_list_items, list_aliases, alias_description, is_specialnet, specialnets, is_portrange, is_portoralias, is_ipaddroralias, tos_values) consumed by the later pages; consistent. T5's helper is independent.
Task 1: Ruling: the helpers' PHP was read from the master checkout while the VM was lent out; filter_inc.json (284 calls on 26.7) is the authority — none.
Task 1: Ruling: move_config_list_items gives None where PHP copies a null (a numeric id that is not a key, "01"); the pages only pass a key or the count — none.
Task 1: Ruling: the scrub cases seed two more rules by "replace" (a hostile description; a created stamp) beside the rules lab's one — none.
Task 1: Ruling: revision stamps' <time> is "{time}" in the recorder, the tests and legacy_compare.sh — the %0.2f time itself is never compared.
Task 1: Ruling: is_ipaddr/is_ipaddrv4/is_ipaddrv6 moved from the API's legacy_util to filter_inc, re-exported, one port for both crates — none.
Task 1: Ruling: serde_json's Map::remove is a swap-remove; the pages use shift_remove so an unset keeps PHP's order — none.
Task 1: Ruling: scrub_hostile_descr is refused by PHP (the form's mask 128 on an IPv4 address); scrub_hostile_descr_saved (mask 32) records the save — none.
Task 1: Ruling: TDD slip: the scrub UI, then its mask hook, written before their tests; RED shown against a stub page and against the version without the hook — none.
Task 1: Ruling: values the stock list prints raw (interface descriptions) or escaped (rule text) are shown as React text — markup in a description shows as text.
Task 1: Ruling: the interface picker's summary joins the chosen descriptions with " , ", as the stock selectpicker shows its options' text — cosmetic.
Task 1: Ruling: pages.json gains /firewall_scrub_edit.php?id=1, ?id=2 and ?dup=0 (its entries had empty ids); the throwaway held the rules lab plus the seed and a stock dup — the self-check grows by 3.
Task 1: parity 8/8 scrub pages; legacy_compare scrub_ 30/30 same config; VM reset after.
Task 1: complete (commits 7f49b35..c2b147f, tests: sh -c 'cargo test --offline --workspace -q 2>&1 | grep -E "^test result" | awk "{s+=\$4; f+=\$6} END {print \"rust passed\", s, \"failed\", f; exit f>0}" && cd ui && npx vitest run 2>&1 | grep -E "Tests " && npm run -s lint >/dev/null && cd .. && cargo clippy --offline --workspace --all-targets -q 2>&1 | grep -c warning | xargs test 0 -eq' →       Tests  201 passed (201))
Task 2: Ruling: both schedule pages' UI is one file, firewall_schedule.tsx (the plan named two), as the PPP pages share one; the script's logic is schedule_calendar.ts — none.
Task 2: Ruling: the script's alert() and confirm() are a page Alert and a Confirm dialog, untranslated as the script's strings are — cosmetic.
Task 2: Ruling: dayToggle stops looking for a weekday after week 54, where the script loops forever — none (the stock page would hang).
Task 2: Ruling: dates and weekdays added together share the script's one counter, so the post keeps the weekdays, as PHP keeps a repeated field's last value — ported as is (a stock bug in the browser).
Task 2: Ruling: a crafted day list ("1,2;ls") is described with PHP's leading-number arithmetic; PHP's string increment of such text isn't ported — a crafted range may read differently in the list.
Task 2: Ruling: #45 (the list deletes a schedule only an MVC rule uses) and #46 (a post renames one in use) are ported as PHP has them — they stay until upstream fixes them.
Task 2: Ruling: the calendar is built on the server, in the config's time zone; pages.json gains the editor's ?id=0, ?id=1, ?id=2 and ?dup=1 — a parity run across midnight or a month's end may differ; the self-check grows by 4.
Task 2: parity 8/8 schedule pages; legacy_compare schedule_ 17/17 same config; upstream rows #45, #46 added; VM reset after.
Task 2: Ruling: task-done's first run stopped on one failed test of 31 in ferrowall-api's unit tests (none touched by this work; the quiet run kept no name); three full reruns were green — a flaky unit test (likely the TOTP time window) left unnamed.
Task 2: complete (commits c2b147f..8cd46c5, tests: sh -c 'cargo test --offline --workspace 2>&1 | grep -E "^test result" | awk "{s+=\$4; f+=\$6} END {print \"rust passed\", s, \"failed\", f; exit f>0}" && cd ui && npx vitest run 2>&1 | grep -E "Tests " && npm run -s lint >/dev/null && cd .. && cargo clippy --offline --workspace --all-targets -q 2>&1 | grep -c warning | xargs test 0 -eq' →       Tests  212 passed (212))
Task 3: Ruling: the port helper ferrowall-firewall.php starts here (the plan had it in Task 5), for the automatic rules' interface mapping (filter_core_get_initialized_plugin_system()); its `outbound` gives descriptions raw so ferrowall translates "%s networks" per user — none.
Task 3: Ruling: the recorder's api cases gain "method": "GET" (source_nat/get answers null to a POST) to check what the Source NAT page reads of a bogus mode: automatic, as recorded — none.
Task 3: Ruling: the tests and legacy_compare.sh mask Category's persisted_at and the uuid Category::sync() gives a new category; legacy_compare.sh skips api cases — a wrong persisted_at or uuid form would go unseen there (the model's own tests cover both).
Task 3: Ruling: the category filter lists names only, without the stock picker's use-count badges (they show only in its open list) — cosmetic, as part 2's deferred minor 3.
Task 3: Ruling: the editor's help texts are shown always and "full help" is text without its toggle — cosmetic.
Task 3: Ruling: the scrub page's NetworkPicker and PortPicker are generalised (value and mask keys, option groups, choices before "Single host or Network") and shared — none.
Task 3: Ruling: the plan's third suspicion (toggle_enable's false stored as set) is not a bug: false isn't written; #47 and #48 are 26.7 only (firewall_nat_out.php is gone from master), so no PR — none.
Task 3: Ruling: pages.json gains the editor's ?id=0, ?id=2, ?id=3 and ?dup=0 — the self-check grows by 4.
Task 3: parity 8/8 Outbound pages; legacy_compare nat_out_ 36/36 same config; port/test/configure.sh passes with the new helper; VM reset after.
Task 3: Ruling: task-done's run tested the working tree after Task 4's first files were in it (its clippy count failed on them); the same checks were rerun in a clean worktree at 4626788 and this line written by hand — none.
Task 3: complete (commits 8cd46c5..4626788, tests: in a clean worktree at 4626788: cargo test --workspace → rust passed 595 failed 0; vitest → 215 passed; lint ok; clippy --all-targets → 0 warnings)
Task 4: Ruling: system_cron_configure() is configd's `cron restart` (pluginctl -s cron restart), as system_advanced_misc.rs has it; system_sysctl_configure() is configd's `service restart sysctl` (core.inc's sysctl service), as Tunables restarts it — none.
Task 4: Ruling: no recorded save sets disablefilter, noantilockout or disablereplyto (each save reloads the filter on the throwaway, and the plan rules them out); their writes follow the page's code, and only a refused post carrying them is recorded — a write of those three that differs from PHP would go unseen.
Task 4: Ruling: an unknown syncookies or debug value answers ferrowall's 500 and saves nothing, where PHP dies mid-page (#52) — an error page either way.
Task 4: Ruling: most help texts the stock page hides behind its info icons are left out; the default-size notes and the anti-lockout help are shown — less help on the page.
Task 4: parity 8/8 (the page and its 7 anchors); legacy_compare advanced_firewall_ 6/6 same config; upstream row #52 added; VM reset after.
Task 4: complete (commits 4626788..19a808d, tests: sh -c 'cargo test --offline --workspace 2>&1 | grep -E "^test result" | awk "{s+=\$4; f+=\$6} END {print \"rust passed\", s, \"failed\", f; exit f>0}" && cd ui && npx vitest run 2>&1 | grep -E "Tests " && npm run -s lint >/dev/null && cd .. && test "$(cargo clippy --offline --workspace --all-targets -q 2>&1 | grep -c warning)" = 0' →       Tests  218 passed (218))
Task 5: Ruling: the recorder's fetch cases now record the redirect's Location (the lookup's whole answer) — none.
Task 5: Ruling: ferrowall follows the helper's answer only when it is a path on this host (not "//…" or with a backslash) — a reference naming another host (none of 26.7's does) is not followed where PHP would redirect.
Task 5: Ruling: a matching rule whose "?if=" reference has neither a fragment nor an id makes PHP exit with no redirect and no closing script (a blank window); ferrowall closes the window — none of 26.7's references has that shape.
Task 5: Ruling: Settings: Advanced shows the adaptive syncookie values when the address names no setting (the lookup's #search=…), as the stock script stops in window_highlight_table_option() before it hides them — a stock quirk ported.
Task 5: parity 4/4 lookup pages (and the Advanced page with 2 anchors again, 3/3); port/test/configure.sh passes with lookup; VM reset after.
Task 5: complete (commits 19a808d..70369a9, tests: sh -c 'cargo test --offline --workspace 2>&1 | grep -E "^test result" | awk "{s+=\$4; f+=\$6} END {print \"rust passed\", s, \"failed\", f; exit f>0}" && cd ui && npx vitest run 2>&1 | grep -E "Tests " && npm run -s lint >/dev/null && cd .. && test "$(cargo clippy --offline --workspace --all-targets -q 2>&1 | grep -c warning)" = 0' →       Tests  221 passed (221))
Task 6: Ruling: the area run's throwaway held the rules lab plus this part's scrub, schedule and Outbound seeds (one kept no-op recorder case), the firewall helper, filter and ipfw reloads and logged traffic — none.
Task 6: Ruling: /ui/firewall/alias/index/lab_hosts differed in the area run and on one of two reruns (the stock editor dialog not yet open: no getitem call), matched on the other, as part 2 ruled — a real alias editor difference hidden.
Task 6: fixed (found by the area's API run, earlier-area code): api.php's error_output() is json_encode() alone, but api_error_value() escaped the whole error body again, so a user error with markup came out escaped twice — an_api_error_is_written_as_api_php_writes_it RED→GREEN (stock answer recorded: alias_del_in_use_markup), suite 601/601.
Task 6: parity: 67/67 Firewall pages (the alias editor on its rerun), self-check 209/209, sets/firewall.json 264/264 with config.xml unchanged (after the fix; 263/264 before), menus root 214 / limited 9 / deutsch 11, 0 differences; VM reset after.
Task 6: complete (commits 70369a9..95ec6d8, tests: sh -c 'cargo test --offline --workspace 2>&1 | grep -E "^test result" | awk "{s+=\$4; f+=\$6} END {print \"rust passed\", s, \"failed\", f; exit f>0}" && cd ui && npx vitest run 2>&1 | grep -E "Tests " && npm run -s lint >/dev/null && cd .. && test "$(cargo clippy --offline --workspace --all-targets -q 2>&1 | grep -c warning)" = 0' →       Tests  221 passed (221))
Final review: opus reviewer, 0 Critical, 4 Important, 5 Minor; all four Important fixed in one pass.
Final: fixed an untouched select holding no option posted "" (any-protocol outbound rules refused with "The field Protocol is required."; new scrub rules stored no <proto>) — an_any-protocol_rule_saves_untouched + a_new_scrub_rule_saves_its_protocol RED→GREEN (shared Select adopts its first option), UI 223/223.
Final: fixed a crafted bulk toggle writing an element name that isn't an XML name (config.xml unreadable) — a_crafted_bulk_toggle_never_makes_the_config_unreadable RED→GREEN (from_array leaves such names out), suite 604/604.
Final: Ruling: 26.7 itself drops every outbound rule and the mode on toggle_disable rule[]=01 (recorded twice from the rules lab: nat_out_disable_bad_name; #48 updated); ferrowall keeps them rather than port the data loss — a crafted post's outcome differs from 26.7 by design.
Final: fixed the Outbound editor's translation addresses built with a linear search (a /14 Proxy ARP range took over a minute) — a_large_proxy_arp_range_keeps_the_outbound_editor_quick RED→GREEN (ordered map), suite 604/604.
Final: fixed a crafted schedule month or day panicking the list and the editor — a_crafted_schedule_still_opens RED→GREEN (saturating counters, fallible spans), suite 604/604.
Final: minor (deferred): Outbound and scrub Apply clear the markers before the write and the reload, so a refused or failed save loses the apply bar.
Final: minor (deferred): the Outbound list's Apply shows no failed steps.
Final: minor (deferred): a config without <nat><outbound><mode> isn't given <mode>automatic</mode> on a write, as PHP does in memory.
Final: minor (deferred): the schedule name-conflict check and $interface_names use exact comparison and the first match where PHP uses == and the last.
Final: minor (deferred): a production .expect("added above") in set_disabled could be restructured away.
Final: Ruling: repeated calendar cell ids (a week number in two of the twelve months) share one state, where the stock page toggles only the first — the stock bug looks different.
Final: Ruling: a crafted hour without "-" shows "-", where PHP's substr() shows the text minus its first character — crafted configs only.
Final: Ruling: re-saving a bogus outbound mode posts it again, where stock posts no mode (<mode/>) — neither is a mode.
Final: Ruling: rule, id, category or mode posted as the wrong type, where PHP 8 throws a TypeError, are handled leniently — crafted posts only.
Final: Ruling: a rid over about 4 KB overflows configd's read and shows an error where stock closes the window — none in practice.
Final: Ruling: master's api.php escapes the error body again (htmlspecialchars ENT_NOQUOTES); api_error_value follows 26.7 and must be rechecked on a rebase to master — a rebase that misses it double-escapes errors there.
