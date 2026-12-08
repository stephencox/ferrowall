# Firewall part 2: ledger extract

From the executor's ledger (.superpowers/sdd/2026-11-22-ferrowall-firewall-2/progress.md) before its workspace was deleted: every ruling, every task's completion line, the final review's grades, deferred minors and fixes.

# SDD ledger — plan: /home/stephen/code/opnsense-rs/docs/superpowers/plans/2026-11-22-ferrowall-firewall-2.md
Spec: docs/superpowers/specs/2026-11-16-upstream-submission-design.md (reachable)
Pre-flight:
- T1→T2,T3,T5: Filter/DNat models + util::{anti_lockout, alias_summary, alias_uuid_to_name} + trafficshaper::fetch_all_targets. Consistent.
- T2→T3,T5: filter_base::{networks, category_colors, move_rule_before, toggle_rule_log, copy_sequence, download_rules, upload_rules}. T5's FilterController moves within prio_group with its own loop (ittrRules), so it uses only the other helpers. Consistent.
- T4→T6: NetworkSelect props. Consistent.
- T1 seed rules_lab.xml → T2-T7 replays all record on `firewall_seed.sh lab` + shaper_seed + `rules`. Consistent.
Task 1: Ruling: the lab has only LAN (vtnet0) and lo0, no WAN — the seed's "WAN" rules go on LAN or lan,lab_group (floating) and NAT targets lanip, still matching only TEST-NET addresses and port 65001 — cost if wrong: no recorded rule on a second real interface; automatic Source NAT rows (need a WAN-like interface) are recorded by PHP over an in-memory config instead (Task 3).
Task 1: Ruling: the part 1 seed already writes a legacy port forward and two legacy outbound NAT rules, so the plan's extra legacy outbound rule isn't added — cost: none.
Task 1: Ruling: rules_lab.xml also holds <interfaces> (lab_group registered by Apply), <schedules> and the TrafficShaper, so group rules get group priority — cost if wrong: replays from rules_lab see one more interface option (lab_group) than part 1's.
Task 1: Ruling: TDD slip — the field types were written before their tests; RED is shown by unregistering them once the tests exist — cost: none beyond the slip.
Task 1: Ruling: FilterSequenceField and DNatSequenceField read AutoNumberField's private $minimum_value, which a subclass can't see, so PHP starts their counters at 0 (the first rule gets 100); ported as PHP has it — cost if wrong: none, it matches the recordings (lab_snat 100).
Task 1: Ruling: DNatSequenceField's static counter is per model load here; models.php resets it before its second load (as a new request starts it), since one process loading DNat twice carries it over — cost if wrong: a PHP flow that loads DNat twice in one request would number 100 higher than ferrowall.
Task 1: Ruling: Util's anti_lockout/alias_summary/alias_uuid_to_name and fetchAllTargets: fetchAllTargets is in firewall::filter (Filter's validation is its only user here); the Util ones move to Tasks 2/3, where their consumers and tests are — cost: none.
Task 1: Ruling: the models re-record also changed Tunables and PacketCapture (live sysctls and interfaces of the seeded VM); only DNat's line is kept — cost if wrong: none, the other two are VM drift the replays don't use.
Task 1: complete (commits 8a553f1..35eda9c, tests: cargo test --offline --workspace → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 2: Ruling: the base is `RuleSet` (controller, path, $categorysource) with methods search/get/list_categories/move_before/toggle_log/download/upload, plus `Networks` (getNetworks), `category_colors`, and free fns network_options/port_options/apply, where the plan named `filter_base::{FilterBase, networks, ...}` — cost: none; Tasks 3 and 5 use these names.
Task 2: Ruling: the controller base gains `import_csv_with(path, payload, keyfields, callback)` (importCsv's $data_callback, run after the @uuid check as PHP runs it); `alias_summaries` goes into the model's firewall::util (moved from Task 1) — cost: none.
Task 2: Ruling: my CSV test first expected the upload's new rows to be added; PHP refused them (an empty sequence column is "A value is required."), so the test now asserts PHP's recorded result — cost: none.
Task 2: complete (commits 35eda9c..5a20e40, tests: cargo test --offline --workspace → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 3: Ruling: part 2's VM state for recordings is scratch.sh reset then firewall_seed.sh rules-lab (rules_lab.xml's sections, with their uuids), not a fresh API seed, whose uuids differ — cost: none; the first snat/dnat recordings (made on a re-seeded VM) were discarded.
Task 3: Ruling: TDD slip — the SNAT/DNAT code was written while the VM was lent out, before its recordings and tests; RED shown by unregistering both routes — cost: none beyond the slip.
Task 3: Ruling: the anti-lockout and automatic Source NAT rows are recorded by firewall_rules.php (Util::getAntiLockout() over 8 web GUI/SSH variants; the private getAutomaticOutboundNatRules() through Reflection over 4 interface layouts), as the lab has one interface — cost if wrong: a layout PHP treats differently that none of the four covers.
Task 3: Ruling: setBaseHook's SCRIPT_NAME is "/api/api.php" (recorded) for every API call — cost: none.
Task 3: Ruling: the plan's the_source_nat_mode_is_saved_where_php_saves_it is the Task 1 model test; here the SNAT replay asserts the last mode set reached nat.outbound.mode — cost: none.
Task 3: complete (commits 5a20e40..fd0912d, tests: cargo test --offline --workspace → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 4: Ruling: TDD slip — NetworkSelect was written before its test; the NAT page's tests are written and run (RED) before the page. NetworkSelect takes the options (loaded once per page by useSelectOptions, as the stock page loads them at open) instead of an endpoint per field — cost: none; Task 6 uses the same props.
Task 4: Ruling: ui/src/grid/TreeGrid.tsx (ruleTree, treeRows, BucketRow) is built here, not in Task 6, as nat_rule.volt buckets its rows by type and category too; ModelGrid gains rows, groupRow, selectable and toggleOn — cost: none; Task 6 reuses them.
Task 4: Ruling: alias summaries (PHP's <strong>/<br/> HTML) are shown as text, bold and lines, not as HTML — cost: an alias description with markup shows as text.
Task 4: Ruling: the mode and category dropdowns are native selects (the parity tool reads native options, as part 1's alias filter does) — cost: none.
Task 4: parity: 5/5 NAT pages (source_nat, source_nat/, d_nat, one_to_one, npt) ok; sets/firewall.json 222/222 calls ok, config.xml unchanged (through the 10540/10544 tunnels, closed by PID; scratch.sh reset after).
Task 4: complete (commits fd0912d..9e12181, tests: sh -c 'cd ui && npx vitest run' →              learn more: https://vitest.dev/guide/improving-performance#test-isolation)
Task 5: Ruling: http.sh masks uuids in configd answers too, so the recorded rule statistics are keyed <uuid>; the Rules tests skip that configd case and answer 'filter rule stats' with it, the 8 MVC rules pf counted put back in (counters masked, so the assignment doesn't matter) — cost if wrong: a rule whose statistics PHP merges and ferrowall doesn't would show only if it's one of those 8.
Task 5: Ruling: a clause of searchRecordsetBase may now be a list (any item matches), as PHP's (array)$clauses allows; the states search passes one-item clauses — cost: none.
Task 5: complete (commits 9e12181..e30ff22, tests: cargo test --offline -p ferrowall-api --test http firewall_ → test result: ok. 38 passed; 0 failed; 0 ignored; 0 measured; 293 filtered out; finished in 106.68s)
Task 6: Ruling: TreeGrid was built in Task 4 (see there); here ruleTree gains typeOf (the filter rules' type is sort_order's first digit), EditDialog/ModelGrid gain the new item's presets (addDefaults, read through a ref so later renders don't reload), and byteFormat gains the stock count mode (base 1000, K/M/B…) — cost: none.
Task 6: Ruling: the icons column draws its action/direction/match/advanced marks as text symbols with the stock tooltips, not Font Awesome — cost: a different look, same tooltips.
Task 6: Ruling: the hash's interface is searched for first even when the picker lacks it (lo0), and the picker then shows All rules without searching again, as the stock selectpicker does — cost: none; parity matches.
Task 6: parity: /ui/firewall/filter, /filter/, /filter/#interface, #interface=lan, =lo0, =__floating, =lab_group (the last two added to pages.json) all ok; sets/firewall.json 256/256 (34 Rules calls added; search_rule's pf counters masked by key), config unchanged; scratch.sh reset after.
Task 6: complete (commits e30ff22..157ed76, tests: sh -c 'cd ui && npx vitest run' →              learn more: https://vitest.dev/guide/improving-performance#test-isolation)
Task 7: Ruling: the flush cases' resulting sections are recorded by guest steps with "record": true (Config::toArray of filter and nat), compared in the replay; flush itself isn't in sets/firewall.json (it would save), only its GETs — cost: none.
Task 7: parity: /ui/firewall/migration ok; sets/firewall.json 264/264, config unchanged. The VM is kept as it is (rules_lab installed, applied, this build deployed) for Task 8 rather than reset in between — cost: none.
Task 7: complete (commits 157ed76..281b043, tests: cargo test --offline -p ferrowall-api --test http firewall_migration → test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 331 filtered out; finished in 4.58s)
Task 8: Ruling: the VM was seeded with scratch.sh reset, firewall_seed.sh rules-lab (rules_lab.xml holds firewall_lab's sections and the shaper's), filter/shaper/ipfw reloads and logged pings, not the plan's lab + shaper_seed + rules API seed (whose uuids differ from the recordings) — cost: none.
Task 8: Ruling: /ui/firewall/alias/index/lab_hosts differed twice (PHP's editor dialog not yet open when captured: 0 boxes ticked) and matched on the next run; counted as the stock page's load timing — cost if wrong: a real alias editor difference hidden (it matched in part 1 and now).
Task 8: Ruling: with the shaper applied, real traffic counts through the lab pipe, so the Shaper statistics differ read to read; masked by key (pkts, bytes, accessed, accessed_epoch, flows) and a new `lists` mask (the flows lists, by entry shape; api-compare test added), as `shape` assumes a list of like entries — cost: a wrong counter value missed.
Task 8: Ruling: menu.mjs's limited/deutsch users exist only after http_setup.php, so it was run on the guest before the menu checks — cost: none.
Task 8: note: part 1's seeded legacy port forward (lan, destination any, ports lab_ports) redirects LAN TCP 80/443/8000-8080 to 192.0.2.10:80 once applied: it kills the 10543 hostfwd and drives a ~20k pps TEST-NET loop on the throwaway; left as part 1 seeded it (reset after every run).
Task 8: parity: 31/31 Firewall pages (parts 1 and 2; the alias editor on its rerun), self-check 76/76 detected, sets/firewall.json 264/264 with config.xml unchanged, menus root 214 / limited 9 / deutsch 11, 0 differences; scratch.sh reset after.
Task 8: complete (commits 281b043..c1f59af, tests: cargo test --offline --workspace → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Final review (opus): 1 Critical, 4 Important, 10 Minor. Re-graded: all kept as graded (1: a rule saved broader than typed; 2: a value saved other than typed; 3: seconds per click at realistic rule counts; 4: a plan-listed hash ignored; 5: a rule's match mode invisible) — all five enter the fix pass.
Final: minor (deferred): Expand/Collapse all never opens category folders (NAT also closes them).
Final: minor (deferred): rule grids sort by column (stock turns sorting off), which reorders rules within their buckets.
Final: minor (deferred): the category filter shows no use counts.
Final: minor (deferred): no "All" row count in the rule grids.
Final: minor (deferred): interface descriptions with & < > " ' show as entities in alias cells (getNetworks' htmlspecialchars shown as text).
Final: minor (deferred): with #interface=lo0, later reloads keep searching lo0 while the picker shows All rules (stock goes back to __any).
Final: minor (deferred): a partly invalid DNat CSV import's second pass numbers new rows 100 lower than PHP (its static counter carries over the reload).
Final: minor (deferred): DNat toggle_rule takes only exactly 0/1 as the value; PHP's loose in_array also takes 01, 1.0, " 1".
Final: minor (deferred): a rule action whose route parameter is missing gets "" (toggle_rule_log without a value writes log=""), where PHP throws ArgumentCountError.
Final: minor (deferred): the parity tool's lists mask doesn't check ferrowall's entries when PHP's list is empty.
Final: Ruling: DNat's CSV export with empty source/destination/created/updated columns — PHP's own asRecordSet behaviour, recorded and kept; upstream row #43 (fixed in master) — cost: none beyond the stock behaviour.
Final: Ruling: alias values, picker labels and interface tooltips are React text where stock injects them as HTML — the safe direction; a description holding markup shows as text — cost: cosmetic.
Final: Ruling: a failed migration flush (say a read-only user) only stops the spinner, where stock's ajaxCall may show an error dialog — unverified; the flush is refused and nothing changes, so the user sees no change and no message — cost: a confusing silence on an error path.
Final: Ruling: the new endpoints' ACL is part 1's router (the menu matched for root, limited and deutsch) — stands — cost: none.
Final: Ruling: DNat's valueless toggle flips disabled, right whichever value stock's grid sends — stands — cost: none.
Final: Ruling: icons drawn as text symbols (ruling 37) stand, apart from item 5's colours, which the fix pass adds — cost: cosmetic.
Final: fixed a typed address in a multiple network picker dropped on Save (a pass rule saved with source any) — a_typed_address_in_a_multiple_pick_is_kept_when_the_field_is_left RED→GREEN, suite Rust 580/580, UI 196/196, parity tool 37/37.
Final: fixed a known value typed into a single picker saved one character short — a_known_value_typed_in_full_is_the_value RED→GREEN, suite as above.
Final: fixed every related model reloaded per relation field (seconds per Rules or NAT action at a few hundred rules): InstalledModels caches each model's content per chain, document, language and configd for its one request — a_model_load_reads_each_related_model_once RED (184 loads) → GREEN (≤ 6), suite as above.
Final: fixed #search=<phrase> ignored on the Rules and NAT pages — the_pages_search_is_searched_for_from_the_first_search and a_NAT_pages_search… RED→GREEN, suite as above.
Final: fixed first/last match and advanced mode drawn alike in either state — a_rules_match_mode_and_advanced_options_show_without_hovering RED→GREEN (stock's warning/muted colours, and the action/direction colours), suite as above.
