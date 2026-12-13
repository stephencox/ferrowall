# SDD ledger — plan: /home/stephen/code/ferrowall/docs/superpowers/plans/2026-12-13-pkg-site-changelog.md
Spec: docs/superpowers/specs/2026-12-13-pkg-site-changelog-design.md (read). Plan approved by Stephen 2026-12-13 ("yes"); run after step 4 (done ae7ce71).
Pre-flight:
| T1→T2 | CHANGELOG.md form (## <version> (<date>), _summary_) | consistent in both tasks |
| T2 test "real changelog renders: seven releases" | breaks at the next release's section | ruling below |
Ruling: T2's real-changelog test asserts as many entries as CHANGELOG.md has "## " headings (7 today) and the first open, rather than a literal 7 — the next Release commit adds a section and must not break the test — cost if wrong: none.
Task 1: BASE ae7ce71, implementer af3b8515e229570ec (sonnet)
Task 1: DONE_WITH_CONCERNS ac6a005 (test_notes 6/6). Concerns: 0.1.x notes hold "## Install"-style subheadings → notes.sh ends a section only at "## <digit>"; notes.sh output starts with the summary line (as the brief specifies), so new releases' GitHub bodies will begin with it; README uses build/notes.md.
Ruling: a release section starts only at "## " followed by a digit; a "## Name" line inside notes is a subheading (rendered like a bold-line subheading, <h3>) — 0.1.0/0.1.1's verbatim notes use them — cost if wrong: none; T2 carries it.
Ruling: GitHub release bodies from now on begin with the italic summary (notes.sh prints the section from the summary) — the spec's "can't differ" wants the same text; the old releases keep their bodies — cost if wrong: one italic line atop each new release.
Task 1: reviewer ac9c295eafe3e1cc8 (sonnet)
Task 1: minor (deferred): awk -v interprets backslashes in the version (use ENVIRON); skip prints "ok:" (reads like a pass); no metacharacter-version test.
Task 1: complete (commits ae7ce71..ac6a005, review clean)
Task 2: BASE ac6a005
Ruling: the renderer supports nested lists — a line indented by 2 more spaces than its item that begins with "- " starts a nested item (0.1.x notes nest to 3 levels); any other indented line continues its item (a "- " mid-line stays text) — the verbatim notes need it; GitHub renders them nested — cost if wrong: none.
Ruling: bare URLs in notes stay plain escaped text (no autolinks) — the only link out stays the repo's — cost if wrong: a reader copies a URL instead of clicking it.
Ruling: the OPNsense version is read from the newest body with /verified against OPNsense ([0-9][0-9A-Za-z._]*[0-9A-Za-z])/ (stops before "," in "26.7.11,") — cost if wrong: header shows no OPNsense version.
Ruling: "First install" keeps publish.sh's current intro sentence ("The signed FreeBSD package repository for ferrowall…, as root:") with its repo link, then the six commands and the closing sentence — unchanged text, per the brief — cost if wrong: none.
Task 2: implementer ab7756a41cd88aadc (sonnet)
Task 2: DONE d16366b (node --test 30/30, biome, shellcheck clean)
Task 3 (controller, early at d16366b): shots 1440/390 light/dark, folded + one open: no sideways scroll in all 8, no external requests, copy button copies 'pkg upgrade ferrowall', no button without JS and the command still reads. Newest release's summary line renders plain, not italic (note for review).
Task 2: minor (deferred): publish.sh:5 header comment line ~130 chars; missing changelog → raw ENOENT stack (still stops publish before push); private-use placeholder char; newest release's summary shows plain, not italic.
Task 2: complete (commits ac6a005..d16366b, review clean)
Final: whole-plan review adbd1126af44d12c5 (opus) on review-ae7ce71..d16366b.diff
Final: review adbd1126af44d12c5: With fixes — Important: (1) malformed "## <digit>" heading silently dropped by parseChangelog while notes.sh finds it; empty changelog renders and publishes; (2) real-changelog test hard-codes OPNsense 26.7.11; (3) README release step: no tag push / --verify-tag / title / stephencox token.
Final: re-graded the newest summary not italic to Important (spec: summary in italics) — enters the fix wave; README minors #4 (notes.sh before publish.sh) and #6 (name the Markdown subset) ride with fix 3 (same lines).
Final: minor (deferred): clipboard writeText has no catch / aria-live; header meta lacks a separator before "verified"; publish/notes read the working tree's CHANGELOG, not the tag's.
Final: Declined-to-judge rulings: Update sentence fixed by spec; summary-only details empty per plan; header "ferrowall packages" per plan — all stand.
Final: fix wave DONE fe6fb9b d5be81a (node --test 36/36, test_notes ok, biome, shellcheck)
Final: fix wave re-review ad256f21ef0dab7c8 (sonnet)
Final: fix wave re-review ad256f21ef0dab7c8: all 4 ADDRESSED, no new Critical/Important; real CHANGELOG still renders (exit 0).
Task 3: shots re-taken at d5be81a: 8 views, no sideways scroll, no external requests, copy works, no button without JS; newest summary italic. Publish awaits Stephen's OK.
Plan complete (publish pending approval).
