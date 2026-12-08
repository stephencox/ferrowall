# ferrowall cut-over and release tracking: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Roadmap item 14.
- **Cut-over:** the rebuild becomes `main`, carrying its design documents.
- **Routine:** carrying an OPNsense release becomes a scripted routine anyone can run from the repo.
- **Notice:** a new OPNsense release is noticed without anyone having to look.

**Where things stand (2026-12-08):**
- **The upstream bug list** runs to row 140 (triaged 18:52). The update guard found no new
  OPNsense bug.
- **Ported:** every menu area, and the update guard (roadmap 13, rebuild `e84cea8`).
- **Carried:** ferrowall carries 26.7.10, the newest OPNsense release. The golden image runs
  its hotfix, 26.7.10p1.
- **Upstream:** `stable/26.7` has 78 commits towards the next release, which isn't out.
  Carrying it is this routine's first real use, in a plan of its own once it ships. If it is
  out by Task 2, Task 2 says so and the carry is written up as the next plan.
- **The routine** exists as prose: `tools/release/README.md`, steps 1–8. But its parity half
  runs on helpers that live in a session's scratchpad: `parity_state.sh`,
  `lobby_layouts.php`, `pages_run.sh` and `api_sets.sh`. Every area ledger has ruled
  "rebuilding them next release".
- **Branches:**
  - `main` on GitHub still holds the old prototype. All of it is also in `reference`.
  - The plans, ledgers, spec and upstream bug list live in the old checkout
    (`~/code/opnsense-rs/docs`). Plans up to 12-03 are tracked on old `main`; later ones are
    untracked. None of them are in `rebuild`.

**Architecture:**
- **The release helpers move into `tools/release/`** as plain sh (and one PHP file run on the
  box), each with the paths it needs as arguments:
  - `state.sh <state>`: reset, seed, deploy, and the Lobby layouts;
  - `layouts.php`;
  - `compare.sh <state>`: pages, menus and API sets for a state, with one summary line each;
  - `archive.sh <name>`: step 1's GUI archive and package list;
  - `check.sh`: newer OPNsense tags than the verified manifests.

  The throwaway's own scripts (`~/vm/opn-26.7/scratch.sh`, `deploy-ferrowall.sh`) stay
  outside the repo. The README names them as the lab's.
- **Documents move into the repo** under `docs/`, before the cut-over:
  `docs/superpowers/specs/` and `docs/superpowers/plans/` (plans and ledgers). Old `main`'s
  tracked docs are already on `reference`. The upstream bug list stays where the bug-doc
  session keeps it, `~/code/opnsense-rs/docs/upstream-php-bugs.md`, so there is one list.
- **The cut-over is one ref update.** `origin/main` becomes `rebuild`'s commit, by
  `--force-with-lease` on the old `main`'s commit, once `reference` is checked to contain
  it. After it:
  - work stays on `rebuild` in `~/code/ferrowall`, and each push also updates
    `main` (`git push origin rebuild rebuild:main`);
  - the old checkout `~/code/opnsense-rs` isn't touched: its `main` branch, untracked files
    and backups stay as they are.

**Tech Stack:** POSIX sh, node for `check.sh`'s JSON-free parsing (or sh alone), git. No new
crates or npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`, "Keeping up
with OPNsense releases" and "Proving parity". Roadmap item 14 of
`docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`.

## Global Constraints

- **The cut-over is Stephen's to approve, in chat, immediately before it.** Task 5's push
  waits for a yes given in that turn. A yes to this plan isn't one. Nothing else in this plan
  writes to `main`, deletes a branch, or touches `~/code/opnsense-rs`'s refs or working tree.
- **The throwaway only, reset after.** It runs `scratch.sh`'s Docker container
  `opn-scratch`: check `docker ps` and MemAvailable ≥ 6 GiB first. Nothing on it reaches out.
  `check.sh` reaches GitHub from this machine (`git ls-remote` of
  `https://github.com/opnsense/core`), which is public and sends nothing of ours.
- **No secrets in the repo.** The scripts take the lab's root password from `PARITY_PASS`
  (default `opnsense`, the throwaway's), as `tools/goldens/*.sh` do. API keys stay in
  `mktemp` files, never committed.
- **CI:** GitHub Actions is stopped by the account's billing. `sh tools/ci-local.sh` is each
  task's check.
- **The area plans' constraints apply:** no lint bypass, no `unsafe`, commits as Stephen with
  the trailer, and stage explicit paths.
- **Every OPNsense bug found goes into the upstream bug list**,
  `~/code/opnsense-rs/docs/upstream-php-bugs.md`. That includes bugs in the stock PHP, its
  widget JS, its scripts, or the firmware update the rehearsal runs. Re-read the file before
  writing, since the bug-doc session edits and triages it. Write each as a new row, with an
  "At a glance" line marking it not yet triaged, and tell that session. That file stays the
  one list: Task 4 doesn't copy it into the repo.

## Review Focus

1. **Scripts run from anywhere and fail loudly.** Every script resolves the repo root from
   its own path and uses `set -eu`. A step that fails (the VM not answering, a set
   differing) prints which one and exits non-zero, never a cheerful summary. Pinned in
   Task 1 by `test_release.sh` "a failing step stops the script".
2. **`check.sh` against odd tags.** Betas (`27.1.b`), release candidates (`26.7.r1`) and
   hotfix suffixes (`26.7.10p1` against the tag `26.7.10`) shouldn't count as a new release
   to carry. Only a final release newer than every verified manifest's base version does.
   Pinned in Task 2 by "betas and hotfixes aren't new releases".
3. **The plans and ledgers carried in full.**
   - No plan, ledger or backup is lost or duplicated.
   - `docs/.backup/` stays out.
   - Nothing under `docs/` holds a secret: no keys, and no password other than the lab's
     public default.

   Pinned in Task 4 by the file-count check and the secrets grep.
4. **The cut-over loses nothing.**
   - Before the push, `origin/main`'s commit is an ancestor of `origin/reference`.
   - The push names that commit as the lease, so it fails if `main` moved in between.
   - After it, `origin/main` and `origin/rebuild` are the same commit.

   Pinned in Task 5's checks.
5. **The routine reproduces what the areas ran.** `state.sh golden` then `compare.sh golden`
   on a reset throwaway gives part 3's numbers: the dashboard page matches, menus 213/9/11
   with 0 differences, `lobby` 7/7 and `reads` 20/20 with `config.xml` unchanged. Pinned in
   Task 3.

---

### Task 1: The release helpers in the repo

**Files:**
- Create `tools/release/state.sh`, `tools/release/layouts.php`, `tools/release/compare.sh`,
  `tools/release/archive.sh` and `tools/release/test_release.sh`. Their sources are the
  scratchpad's `parity_state.sh`, `lobby_layouts.php`, `pages_run.sh` and `api_sets.sh`, and
  the README's step 1.
- Modify `tools/release/README.md` (steps 1 and 6 run the scripts) and `tools/ci-local.sh`
  (runs `test_release.sh` beside `test_gui_diff.sh`).

**Interfaces:**
- Produces:
  - `sh tools/release/state.sh golden|rules|vpn|power|health|netflow`.
  - `sh tools/release/compare.sh <state> [--out <dir>]`. It prints one line per set, then
    `compare <state>: ok` or `compare <state>: FAILED (<sets>)`, and exits 1 on failure.
  - `sh tools/release/archive.sh <name>`, which writes `gui-<name>.tar.gz` and
    `pkg-<name>.txt` in the current directory.
  - Each takes `PARITY_PASS` and `SSH_PORT` (default 10122) from the environment.

- [ ] **Step 1: Write the failing test** (`test_release.sh`). Each script runs against a stub
  `ssh` and `node` placed first on `PATH`, logging what they were asked:
  - "state.sh golden asks the box in order": reset, start, http_setup, layouts, the golden
    seeds, configure, deploy, in that order.
  - "compare.sh golden runs every golden set": the pages, the three users' menus, and each
    API set the README lists for golden, each with `--verify-config`.
  - "a failing step stops the script": the stub `node` fails the second set, so `compare.sh`
    prints `compare golden: FAILED (…)` naming it and exits 1.
  - "an unknown state is refused": `state.sh nosuch` exits 2 with a usage line.
- [ ] **Step 2: Run it.** `sh tools/release/test_release.sh`. Expected: FAIL (no scripts).
- [ ] **Step 3: Write the scripts** from the scratchpad's, with:
  - the repo root from the script's path;
  - `set -eu`;
  - no scratchpad paths;
  - API keys in `mktemp` files that are removed on exit.
- [ ] **Step 4: Run it.** Expected: PASS. Then `sh tools/ci-local.sh`: every job ok.
- [ ] **Step 5: Commit.** Message: "Release: the routine's helpers in the repo".

### Task 2: Noticing a new release

**Files:**
- Create `tools/release/check.sh` and `tools/release/test_check.sh`. Modify the README (a
  new step 0, "Is there a release to carry?") and `tools/ci-local.sh`.

**Interfaces:**
- Produces: `sh tools/release/check.sh`. It reads the verified versions from
  `crates/ferrowall-api/guard/*.json`. It lists the tags of `https://github.com/opnsense/core`
  (`git ls-remote --tags`, or the file named by `CHECK_TAGS` in tests), and prints either
  `up to date: OPNsense <newest> is verified` or `new release: OPNsense <tag> (verified:
  <versions>)`. It exits 0 either way, and 2 when the tags can't be read.

- [ ] **Step 1: Write the failing test** (`test_check.sh`, on `CHECK_TAGS` fixtures):
  - "the newest final release is compared": tags up to `26.7.10` with `26.7.10p1` verified
    give "up to date".
  - "a newer release is reported": adding `26.7.11` gives "new release: OPNsense 26.7.11
    (verified: 26.7.10p1)".
  - "betas and hotfixes aren't new releases": `27.1.b`, `26.7.r1` and `27.1.r2` don't count;
    `27.1` does.
  - "unreadable tags fail": a missing `CHECK_TAGS` file exits 2.
- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement.**
  - Versions compare numerically by their dotted parts.
  - A verified `26.7.10p1` counts as `26.7.10`.
  - A tag counts only when it is digits and dots alone.
- [ ] **Step 4: Run it**, then `sh tools/release/check.sh` against GitHub once.
  Expected: PASS. Ledger the real answer; if it names a new release, the carry is the next
  plan.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Release: noticing a new OPNsense release".

### Task 3: The routine rehearsed

**Files:**
- Modify `tools/release/README.md`: the timings, and anything the rehearsal shows missing.

- [ ] **Step 1: On a reset throwaway**, run `sh tools/release/state.sh golden`, then `sh
  tools/release/compare.sh golden`, timing each. Expected:
  - `compare golden: ok`;
  - the dashboard page matches;
  - menus 213/9/11 with 0 differences;
  - `lobby` 7/7 and `reads` 20/20 with `config.xml` unchanged.

  Then run `state.sh vpn` and `compare.sh vpn`. Expected: `ok`, and the dashboard matches.
- [ ] **Step 2: Run `scratch.sh reset`.** Write the timings into the README, and the steps
  the rehearsal found missing, if any.
- [ ] **Step 3: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 4: Commit.** Message: "Release: the routine rehearsed on 26.7.10p1", with the
  results.

### Task 4: The design documents in the repo

**Files:**
- Copy into the worktree, under `docs/`: `docs/superpowers/specs/*` and
  `docs/superpowers/plans/*` (plans and ledgers). The source is `~/code/opnsense-rs/docs`,
  and `docs/.backup/` is left out. The upstream bug list isn't copied: it stays the bug-doc
  session's single file. The existing `docs/releases/` is kept. Modify `README.md` to point
  at `docs/` and name where the bug list lives.

- [ ] **Step 1: Copy.** Compare the counts:
  - `find ~/code/opnsense-rs/docs/superpowers -type f | wc -l` equals the copy's;
  - `cmp` each file against its source.
- [ ] **Step 2: Check them for secrets.**
  `git grep -nE 'BEGIN (RSA|OPENSSH|EC) PRIVATE|api_?key[^s]|secret' -- docs` and a read of
  each hit. Expected: no key or secret, and only the lab's public default password.
- [ ] **Step 3: Run `sh tools/ci-local.sh`.** Expected: every job ok. Prettier may check
  markdown: format the copies only if the check fails, and ledger it.
- [ ] **Step 4: Commit.** Message: "Docs: the spec, plans and ledgers".
  Push `rebuild`.

### Task 5: The cut-over

**Files:**
- Modify `README.md` ("Branches": `main` is the rebuild, `reference` the old prototype) and
  the memory note on the repo.

- [ ] **Step 1: Check.**
  - `git fetch origin`. Record `origin/main`'s commit as OLD.
  - `git merge-base --is-ancestor OLD origin/reference`. Expected: true.
  - `git status` in the worktree is clean, and `rebuild` equals `origin/rebuild`.
- [ ] **Step 2: Ask Stephen in chat:**
  > "Cut-over: `main` (OLD, kept in `reference`) becomes `rebuild` at `<commit>`. Push?"

  Wait for a yes in that turn. Without one, stop here and leave `main` as it is.
- [ ] **Step 3: Push.** Run `GH_TOKEN=$(gh auth token -u stephencox) git push
  --force-with-lease=main:OLD origin rebuild:main`. Expected: `origin/main` equals
  `origin/rebuild`, and GitHub's default branch is still `main`.
- [ ] **Step 4: Commit the README note on `rebuild` and push it to both branches** (`git
  push origin rebuild rebuild:main`). Update the memory note: work stays on `rebuild`, and
  pushes go to both.
