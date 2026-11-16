# ferrowall Groundwork Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prepare for the rebuild:
- a VM that survives a laptop reboot, plus a throwaway copy for destructive tests;
- the current tree kept safe on `reference`;
- an empty `rebuild` history with licence, style rules and CI;
- a headless parity tool that reproduces today's 231/231 result without Claude.

**Architecture:**
- The VM and the FreeBSD cross-toolchain move from tmpfs (`/tmp/grok-goal-…`) to `~/vm`.
- The repo is renamed `ferrowall`. Today's tree becomes the `reference` branch, and the rebuild
  starts on an orphan branch `rebuild` in a worktree at `~/code/ferrowall`.
- The parity tool is Node + Playwright under `tools/parity/` on `rebuild`. It is checked against
  the reference build already deployed on the VM.

**Tech Stack:** Docker (alpine 3.23) + QEMU/KVM; git 2.56; Rust 2021 edition, cargo workspace;
GitHub Actions with `vmactions/freebsd-vm`; Node 26 + Playwright 1.65.1.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`

## Roadmap (one plan each, written when the previous one is done)

1. **Groundwork** (this plan).
2. **Model core:** `ferrowall-model`. Covers:
   - the XML document and section mounts;
   - field types and validation;
   - `serializeToConfig`/`toXML` saves and changed-only validation.
3. **Server foundation:** `ferrowall-api`. Covers:
   - HTTP and the routing table;
   - sessions (persisted 0600), CSRF, and auth (Argon2id and bcrypt in Rust);
   - API keys, ACL, and the configd client;
   - loading the runtime definitions (menu, forms, models, ACL) from
     `/usr/local/opnsense/mvc/app`.
4. **UI shell:** React app routed on OPNsense URLs, menus, forms and grids from the runtime
   definitions, and prettier and ESLint, with a UI job added to CI. Pages from installed
   plugins stay in the menu and open in the PHP GUI.
5–12. **Areas, in menu order:** System, Interfaces, Firewall, VPN, Services, Power, Reporting,
   Lobby. Each plan covers:
   - Rust twins of that area's PHP controllers;
   - the spec's rule on calling OPNsense's backend;
   - the area's parity sets passing.
13. **Update guard:** verified-version checksums, with changed pages read-only and a banner
    linking to the PHP GUI.
14. **Cut-over and release tracking:**
    - `main` := `rebuild`;
    - the release-update routine;
    - carrying the then-current OPNsense release (VM updated on the throwaway copy first).
15. **Packaging:**
    - the `www/ferrowall` port, the rc script and the configd actions;
    - poudriere on the GPU box (`.30`);
    - a signed package repo on GitHub Pages;
    - the repo made public.
16. **Upstream:** forum announcement, FreeBSD Bugzilla submission, the `opnsense/plugins`
    issue, and the `os-ferrowall` PR.

## Global Constraints

- `#![forbid(unsafe_code)]` in every crate root (`lib.rs` and `main.rs`). No `#[allow]`, no
  lint-disable comments: fix the code.
- BSD 2-Clause licence: `Copyright (c) 2026 Stephen Cox`.
- **Names:**
  - product, binary and repo `ferrowall`;
  - crates `ferrowall-model` and `ferrowall-api`;
  - port `www/ferrowall`, plugin `os-ferrowall`, install path `/usr/local/ferrowall`;
  - "OPNsense" only in descriptions ("for OPNsense").
- **Commits:**
  - author `Stephen Cox <stephencoxmail@gmail.com>`;
  - every message ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`;
  - messages say what OPNsense behaviour is matched and how it was checked.
- **Pushes** go to `stephencox` (personal) GitHub with
  `GH_TOKEN=$(gh auth token -u stephencox)`. The active gh account is a different one.
- **Reference VM rules:**
  - no reboot, firmware update, factory reset or config restore without asking;
  - undo any test save;
  - afterwards, check `/conf/config.xml` against the verified copy, ignoring `<revision>` and
    `persisted_at`.
  The single exception is the clean shutdown in Task 1, which is part of the approved move.
- **Throwaway VM:** destructive actions can run there freely. It is never started while the
  host has less than 6 GiB `MemAvailable`.
- **Endpoints and test login:**
  - reference VM: Rust UI `http://127.0.0.1:10443`, SSH `-p 10022 root@127.0.0.1`, PHP GUI
    through the tunnel `127.0.0.1:10440 → guest 127.0.0.1:8441`;
  - test login `root` / `opnsense` (lab VM only, passed to tools via `PARITY_USER` and
    `PARITY_PASS`).
- Guest: OPNsense 26.7 on FreeBSD 15.1-RELEASE-p1.

## Review Focus

1. **A laptop reboot or full tmpfs during the move.** The copy must be verified (checksum and
   `qemu-img check`) before the VM runs from it. The old copy is removed only after the new VM
   passes every check. Pinned in Task 1 Steps 3 and 7.
2. **The throwaway VM touching the reference.** Its overlay must never write to the golden
   image, and it must not take the reference's ports. Pinned in Task 2 Step 4: the golden
   checksum is unchanged after a run, and the reference still answers while the throwaway runs.
3. **The parity tool passing when a side didn't load** (login failed, blank page, dead port).
   That must count as a failure. Pinned in Task 6 Step 2 (unit test) and Step 8 (dead-port run
   exits non-zero).
4. **Live values making the parity tool flaky** (clock, counters, random DUIDs, generated keys).
   Masks are an explicit list, and two runs in a row give identical reports. Pinned in Task 6
   Step 8 and Task 7 Step 6.
5. **CI going green without testing anything** (zero tests run, or the FreeBSD job skipped).
   Pinned in Task 5: CI asserts a non-zero test count and runs the built FreeBSD binary, and a
   deliberately failing branch must go red.

---

### Task 1: Move the reference VM and the FreeBSD toolchain off tmpfs

`/tmp` is a 16 GB tmpfs (RAM). The VM disk (`opn-disk.qcow2`, 2.7 GB), the OVMF files, the
boot script, the FreeBSD sysroot and the `freebsd-cc` linker wrapper all live in
`/tmp/grok-goal-a6f2b3417f0d/implementer` (call it `$OLD`), so a host reboot loses all of them.

**Files:**
- Create: `~/vm/opn-26.7/` containing:
  - `opn-disk.qcow2` and `golden-2026-11-16.qcow2` (mode 0444);
  - `OVMF_CODE.fd` and `OVMF_VARS.fd`;
  - `boot-opnsense.sh`.
- Create: `~/vm/freebsd-sysroot/` (copy of `$OLD/sysroot`) and `~/vm/bin/freebsd-cc`.
- Modify (on `main`/`reference`): `README.md` ("On the test VM" paths) and
  `tools/compare/README.md` (linker path).
- Modify: memory `reference_opnsense_rs_repo.md` (VM and toolchain location).

- [ ] **Step 1: Record the before-state.**
  - Save `/conf/config.xml` from the guest (scp over port 10022) to the scratchpad as
    `config-premove.xml`.
  - Confirm it matches `scratchpad/config-now.xml`, ignoring `<revision>` and `persisted_at`.
  - Confirm `curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:10443/` prints `200`.
  - Record the guest's `uptime`.

- [ ] **Step 2: Shut the guest down cleanly.**
  - Run `ssh … root@127.0.0.1 -p 10022 'shutdown -p now'`.
  - Run `docker wait opn-qemu` with a 300 s timeout. Expected: the container exits.

- [ ] **Step 3: Copy and verify.**
  - Run `mkdir -p ~/vm/opn-26.7 ~/vm/bin`.
  - Run `cp --sparse=always` of `$OLD/opn-disk.qcow2`, `$OLD/OVMF_CODE.fd`, `$OLD/OVMF_VARS.fd`
    and `$OLD/boot-opnsense.sh` into `~/vm/opn-26.7/`.
  - Copy `opn-disk.qcow2` a second time to `~/vm/opn-26.7/golden-2026-11-16.qcow2`, then
    `chmod 0444` the golden.
  - Run `cp -a $OLD/sysroot ~/vm/freebsd-sysroot`.
  - Check with `sha256sum`: each copied disk must equal `$OLD/opn-disk.qcow2`.
  - Run `docker run --rm -v ~/vm/opn-26.7:/w alpine:3.23 sh -c 'apk add -q qemu-img && qemu-img check /w/opn-disk.qcow2 && qemu-img check /w/golden-2026-11-16.qcow2'`.
    Expected: `No errors were found` twice.

- [ ] **Step 4: Edit the boot script.**
  - In `~/vm/opn-26.7/boot-opnsense.sh`, delete the `if [ ! -f /work/opn.qcow2 ] … fi` block.
    It is the old live-mode overlay built from `/img`; the installed system doesn't need it,
    and removing it removes the `~/Downloads` mount.
  - Leave every other line unchanged:
    - `-m 8192 -smp 4`;
    - `hostfwd=tcp:127.0.0.1:10443-:443,hostfwd=tcp:127.0.0.1:10022-:22`;
    - `-vnc 127.0.0.1:1`.

- [ ] **Step 5: Recreate the container on the new path.**
  - Run `docker rm opn-qemu`.
  - Then `docker run -d --name opn-qemu --network host --device /dev/kvm --restart unless-stopped -v /home/stephen/vm/opn-26.7:/work alpine:3.23 sh /work/boot-opnsense.sh`.
  - `--restart unless-stopped` is new (it was `no`), so the lab comes back after a host reboot.

- [ ] **Step 6: Verify the guest.**
  - Wait (timeout 300 s) until SSH on 10022 accepts the login. Expected: a fresh `uptime` and
    `opnsense-version` = `OPNsense 26.7 (amd64)`.
  - `curl` of 10443 returns `200`.
  - Re-open the PHP tunnel: `ssh -f -N -L 127.0.0.1:10440:127.0.0.1:8441 -p 10022 root@127.0.0.1`.
    Then `curl` of `http://127.0.0.1:10440/` returns `200`.
  - `config.xml` matches `config-now.xml` as in Step 1.

- [ ] **Step 7: Move the toolchain, verify it, then free tmpfs.**
  - Write `~/vm/bin/freebsd-cc`:
    `exec clang --target=x86_64-unknown-freebsd --sysroot=/home/stephen/vm/freebsd-sysroot -fuse-ld=/usr/bin/ld.bfd "$@" -lsys`.
    Then `chmod 755` it.
  - In `~/code/opnsense-rs`, run
    `CARGO_TARGET_X86_64_UNKNOWN_FREEBSD_LINKER=~/vm/bin/freebsd-cc cargo build --offline --release --target x86_64-unknown-freebsd -p opn-api`.
    Expected: `Finished`.
  - Only then remove `$OLD`, which frees about 2.9 GB of RAM. `sysroot/` and the disk files are
    root-owned, so remove it through a container:
    `docker run --rm -v /tmp/grok-goal-a6f2b3417f0d:/x alpine:3.23 rm -rf /x/implementer`.

- [ ] **Step 8: Update the docs and memory, then commit on `main`.**
  - Replace the `/tmp/grok-goal-a6f2b3417f0d/implementer` paths in `README.md` and
    `tools/compare/README.md` with `~/vm/opn-26.7` and `~/vm/bin/freebsd-cc`.
  - Add the VM and toolchain location to the memory file.
  - Commit: `Lab: VM and FreeBSD toolchain moved to ~/vm`. Push.

### Task 2: Throwaway VM for destructive actions

**Files:**
- Create: `~/vm/opn-26.7/scratch.sh`. A copy goes into `tools/guest/scratch.sh` on `main`.

**Interfaces:**
- Produces:
  - `scratch.sh start` boots a VM from a fresh overlay over the golden image. Endpoints:
    - Rust UI `127.0.0.1:10543`;
    - SSH `127.0.0.1:10122`;
    - VNC `127.0.0.1:5902` (`-vnc 127.0.0.1:2`);
    - PHP GUI through the tunnel `10540 → guest 8441`.
  - `scratch.sh stop` shuts it down.
  - `scratch.sh reset` stops it and deletes `scratch.qcow2` and `scratch-vars.fd`.
  - The container is named `opn-scratch`.

- [ ] **Step 1: Write `start`.**
  1. Read `MemAvailable` from `/proc/meminfo`. Below 6 GiB, exit 1 with
     `not enough memory: stop the reference VM first`.
  2. If `scratch.qcow2` is missing, create it with
     `qemu-img create -f qcow2 -b golden-2026-11-16.qcow2 -F qcow2 scratch.qcow2`, run inside
     the alpine container.
  3. Copy `OVMF_VARS.fd` to `scratch-vars.fd`.
  4. Run the container `opn-scratch`, without a restart policy, with `qemu-system-x86_64`:
     - `-m 4096 -smp 2`;
     - the same OVMF code, the `scratch-vars.fd` vars, and the drive `scratch.qcow2`;
     - `hostfwd=tcp:127.0.0.1:10543-:443,hostfwd=tcp:127.0.0.1:10122-:22`;
     - `-vnc 127.0.0.1:2`.

- [ ] **Step 2: Write `stop` and `reset`.**
  - `stop` runs `ssh -p 10122 … 'shutdown -p now'`, then `docker wait opn-scratch` (timeout
    300 s), then `docker rm opn-scratch`.
  - `reset` runs `stop` if the VM is running, then deletes the overlay and vars.

- [ ] **Step 3: Run it.**
  - `sh scratch.sh start`, then wait for SSH on 10122.
  - Expected: `opnsense-version` = `OPNsense 26.7 (amd64)`, and the guest's `uptime` is under 5
    minutes.

- [ ] **Step 4: Prove isolation (Review Focus 2).**
  - While the throwaway runs, `curl` of 10443 still returns `200`.
  - The reference's `uptime` is unchanged by the throwaway's boot.
  - On the throwaway, run `touch /root/scratch-marker`.
  - Then `sh scratch.sh stop`.
  - The golden's `sha256sum` equals the Task 1 value.
  - `sh scratch.sh reset`, then `start`: `/root/scratch-marker` no longer exists.
  - `stop` and `reset` again.

- [ ] **Step 5: Commit `tools/guest/scratch.sh` on `main`.**
  Message: `Lab: throwaway VM over the golden image`. Push.

### Task 3: Keep the reference, rename the repo, and start the orphan history

**Files:** none in the tree. This task only changes git refs and the remote.

- [ ] **Step 1: Branch and tag the reference.**
  - In `~/code/opnsense-rs`: `git branch reference main` and `git tag reference-2026-11-16 main`.
  - Push both: `git push origin reference reference-2026-11-16`.

- [ ] **Step 2: Rename the GitHub repo.**
  - `GH_TOKEN=$(gh auth token -u stephencox) gh repo rename ferrowall -R stephencox/opnsense-rs --yes`.
  - `git remote set-url origin https://github.com/stephencox/ferrowall.git`.
  - Expected: `gh repo view stephencox/ferrowall --json visibility -q .visibility` prints
    `PRIVATE`.

- [ ] **Step 3: Create the orphan worktree.**
  - `git worktree add --orphan -b rebuild ~/code/ferrowall`.
  - Expected: `git -C ~/code/ferrowall log` fails with "does not have any commits yet", and the
    directory holds only `.git`.

### Task 4: Scaffold the rebuild (licence, style, workspace)

All paths are relative to `~/code/ferrowall` from here on.

**Files:**
- Create:
  - `Cargo.toml` (the workspace);
  - `clippy.toml`, `.gitignore`, `LICENSE`, `README.md`, `STYLE.md`;
  - `crates/ferrowall-model/Cargo.toml` and `crates/ferrowall-model/src/lib.rs`;
  - `crates/ferrowall-api/Cargo.toml` and `crates/ferrowall-api/src/main.rs`.
- Test: `crates/ferrowall-api/tests/cli.rs`.

**Interfaces:**
- Produces:
  - the workspace members `crates/ferrowall-model` (lib) and `crates/ferrowall-api` (bin
    `ferrowall`);
  - `ferrowall --version` prints `ferrowall <CARGO_PKG_VERSION>` and exits 0.

- [ ] **Step 1: Write the failing test** in `crates/ferrowall-api/tests/cli.rs`:

```rust
#[test]
fn version_flag_prints_name_and_version() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ferrowall"))
        .arg("--version")
        .output()
        .expect("run ferrowall");
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        format!("ferrowall {}", env!("CARGO_PKG_VERSION"))
    );
}
```

- [ ] **Step 2: Run it.** Run `cargo test -p ferrowall-api`. Expected: FAIL, because the crate
  or binary doesn't exist yet.

- [ ] **Step 3: Write the workspace and crates.**
  - `Cargo.toml` sets:
    - `resolver = "2"`;
    - `[workspace.package]` with `edition = "2021"`, `license = "BSD-2-Clause"`,
      `version = "0.1.0"`;
    - `[workspace.lints.rust] unsafe_code = "forbid"`;
    - `[workspace.lints.clippy]` with `too_many_lines = "deny"` and
      `cognitive_complexity = "deny"`.
  - Each crate has `lints.workspace = true` and starts with `#![forbid(unsafe_code)]` and a
    one-line crate doc.
  - `clippy.toml` sets `too-many-lines-threshold = 100` and `cognitive-complexity-threshold = 25`.
    It also carries the reference's `disallowed-methods` entries for `serde_json::Map::remove`
    and `remove_entry`, word for word, with their PHP `unset()` reason.
  - `main.rs` handles `--version` only, with no argument-parsing dependency yet.
  - `.gitignore`: `/target`, `/ui/node_modules`, `/ui/dist`, `/tools/parity/node_modules`,
    `/tools/parity/out`.

- [ ] **Step 4: Run the checks.**
  - `cargo test --workspace`: PASS, 1 test.
  - `cargo clippy --workspace --all-targets -- -D warnings`: clean.
  - `cargo fmt --all --check`: no diff.

- [ ] **Step 5: Write `LICENSE`, `README.md` and `STYLE.md`.**
  - `LICENSE`: the standard BSD 2-Clause text with `Copyright (c) 2026 Stephen Cox`.
  - `README.md`:
    - one paragraph on what ferrowall is: a web GUI for OPNsense, a Rust server and a React UI,
      running beside the stock GUI and using OPNsense's own backend;
    - status: rebuild in progress, with the prior tree on the `reference` branch;
    - a section "How this was built", with this exact copy:

    > ferrowall was written with substantial help from an AI coding assistant (Claude, by
    > Anthropic), under the direction and review of its maintainer. Every page is checked
    > against the stock OPNsense GUI on a test system with the parity tool in `tools/parity`,
    > and the maintainer reads and answers for every line. Commits made with that help carry a
    > `Co-Authored-By` trailer.

  - `STYLE.md`: the spec's Readability section as rules, covering:
    - the layout mirroring `mvc/app/controllers/OPNsense/<Module>/Api/<Name>Controller.php` →
      `crates/ferrowall-api/src/<module>/<name>.rs`, and `www/<page>.php` → one module per page;
    - the routing table;
    - OPNsense terms in names, with nothing named after how the work was done (no `gap`,
      `probe`, `whole`, `fixture`, `f1`, `g1`), and tests named for behaviour;
    - comments that say why and cite the PHP file and function, with no history narration;
    - rustfmt and prettier defaults;
    - the clippy limits, met by restructuring code, never by `#[allow]`;
    - the no-context review before each area lands.

- [ ] **Step 6: Commit** everything in this task.
  Message: `Workspace, licence and style rules`.

### Task 5: CI that proves something ran

**Files:**
- Create: `.github/workflows/ci.yml`.

- [ ] **Step 1: Write the `rust` job** (`ubuntu-latest`):
  - `actions/checkout@v4`;
  - `dtolnay/rust-toolchain@stable` with components `clippy, rustfmt`;
  - `cargo fmt --all --check`;
  - `cargo clippy --workspace --all-targets -- -D warnings`;
  - `cargo test --workspace 2>&1 | tee test.log`;
  - then `grep -E 'test result: ok\. [1-9][0-9]* passed' test.log`, which fails the job if no
    test ran.

- [ ] **Step 2: Write the `freebsd` job.**
  - Use `vmactions/freebsd-vm@v1` with `release: "15.1"`, matching the guest. If the action
    doesn't offer 15.1 yet, use its newest 15.x and say so in a comment.
  - Inside it: `pkg install -y rust`, `cargo build --release -p ferrowall-api`, and
    `./target/release/ferrowall --version`, which must print `ferrowall 0.1.0`.
  - Upload `target/release/ferrowall` with `actions/upload-artifact@v4`.

- [ ] **Step 3: Push and watch.**
  - `git push -u origin rebuild`, using the stephencox token.
  - `gh run watch` on the run (`GH_TOKEN` for stephencox). Expected: both jobs succeed, and the
    `freebsd` log shows `ferrowall 0.1.0`.

- [ ] **Step 4: Prove a failure goes red (Review Focus 5).**
  - Make a branch `ci-negative` off `rebuild` that changes the test's expected string to
    `ferrowall 0.0.0`, and push it.
  - Expected: the `rust` job fails on that test.
  - Delete the branch locally and on the remote. Record the failing run's URL in the next
    commit message.

- [ ] **Step 5: Commit** `ci.yml` (if it changed after Step 3).
  Message: `CI: fmt, clippy, tests and a FreeBSD build`.

### Task 6: Headless screen parity tool

The tool rebuilds the Chrome comparison
(`reference:tools/compare/chrome/{sig4.js,compare4.py,compare_neg.py,pages.json}`) as a Node
tool that needs no Claude.

**Files:**
- Create in `tools/parity/`:
  - `package.json` (`"type": "module"`, dependency `playwright` exactly `1.65.1`, script
    `"test": "node --test test/"`);
  - `pages.json` (the reference's 232 URLs, unchanged);
  - `src/signature.js`, `src/session.js`, `src/capture.js`, `src/compare.js`, `src/masks.js`;
  - `bin/parity.mjs`;
  - `README.md`.
- Test: `tools/parity/test/compare.test.js`.

**Interfaces:**
- Produces:
  - `signature(key: string): Promise<Signature>`, the page-side function. It is the reference
    `sig4.js` body, returning the object instead of posting it. `Signature` has the fields
    `{key, side, url, title, heads, tabs, th, labels, buttons, text, selects, values, checked, api}`.
  - `login(page, side: "php"|"rust", base: string, user: string, pass: string): Promise<void>`.
    On PHP it fills `#usernamefld` and `#passwordfld` and clicks `button[name="login"]`. On
    Rust it fills `input[name="username"]` and `input[name="password"]` and submits. It throws
    if the login form is still shown afterwards.
  - `capture(page, side, base, url): Promise<Signature|null>`:
    - PHP opens `base + url`;
    - Rust opens `base + "/#" + url.replace(/#/g, "!")`, and when the page's path equals the
      previous one it goes to `#/__blank` first;
    - both wait for `networkidle`, then the per-page wait from `masks.js`;
    - it returns `null` on a navigation error or timeout.
  - `compare(php: Signature|null, rust: Signature|null): {ok: boolean, reasons: string[]}`.
    These are the `compare4.py` rules:
    - normalisation of whitespace, trailing colons and case;
    - the selected options of select menus counted as text;
    - placeholders `"", "nothing selected", "add…", "none", "all"`;
    - shell API calls ignored: PHP `/api/core/menu/search/` and `/api/core/system/status`; Rust
      `/api/core/auth/login`, `/api/interfaces/legacy_interface/menu`,
      `/api/firewall/nat_out/menu`, `/api/core/system/general` and `/api/core/system/status`;
    - UUID segments canonicalised;
    - a `null` side is `{ok: false, reasons: ["NOT CAPTURED"]}`.
  - `masks.js` exports:
    - `WAIT_MS`: extra waits keyed by URL, taken from the reference `cmpWaitFor`, which was
      keyed by index `{0:15000, 3:8000, 5:8000, 67:8000, 166:10000}`. Each index is mapped to
      its URL in `pages.json`.
    - `LIVE`: the masked live values, as regexes for clocks and uptimes, packet and byte
      counters, DUIDs, and generated WireGuard keys. Each one cites the page it is for.
  - The CLI is `node bin/parity.mjs --php <url> --rust <url> [--only <url> ...] --out <dir>`,
    with credentials from `PARITY_USER` and `PARITY_PASS`. It writes:
    - `<out>/sigs.jsonl`;
    - `<out>/report.txt`, whose first line is
      `pages: N ok: N diff: N not captured: N`.
    It exits 0 only when diff and not-captured are both 0.
  - `node bin/parity.mjs --self-check <out>/sigs.jsonl` is the negative control:
    - for every matched page it applies three mutations (drop one label, change one option,
      add one button) to the Rust signature;
    - it exits 0 only if `compare` flags every mutation.

- [ ] **Step 1: Write the failing unit tests** in `test/compare.test.js`:
  - `identical signatures match`: `compare(s, structuredClone(s)).ok === true`.
  - `a missing label is a difference`: drop `labels[0]` from the Rust copy. Then `ok === false`,
    and `reasons` contains that label's text.
  - `a side that did not load fails` (Review Focus 3): `compare(s, null)` equals
    `{ok: false, reasons: ["NOT CAPTURED"]}`.
  - `masked live values do not count`: two signatures differ only in an uptime string that a
    `LIVE` regex covers. Then `ok === true`.
  - `the selected option counts as text`: PHP has the text `"WAN"` only inside a select's
    `selected`, and Rust has it in `text`. Then `ok === true`.

- [ ] **Step 2: Run them.** Run `npm test` in `tools/parity` after `npm install`. Expected:
  FAIL, because `compare.js` doesn't exist yet.

- [ ] **Step 3: Write `src/compare.js` and `src/masks.js`** to the Interfaces above.

- [ ] **Step 4: Run `npm test`.** Expected: PASS, 5 tests.

- [ ] **Step 5: Write `src/signature.js`, `src/session.js`, `src/capture.js` and
  `bin/parity.mjs`.**
  - Each side gets its own browser context, logged in once.
  - Pages are captured in the order of `pages.json`.
  - Run headless Chromium from Playwright, or `/usr/bin/google-chrome-stable` through
    `executablePath` when `PARITY_CHROME` is set.

- [ ] **Step 6: Point the reference build at the VM.** The Rust build on the reference VM is
  the one that gave 231/231, so nothing is deployed in this step. Open the PHP tunnel if it
  isn't already open.

- [ ] **Step 7: Run the full comparison.**
  `PARITY_USER=root PARITY_PASS=opnsense node bin/parity.mjs --php http://127.0.0.1:10440 --rust http://127.0.0.1:10443 --out out/run1`.
  Expected: the first line of `out/run1/report.txt` is `pages: 231 ok: 231 diff: 0 not captured: 0`,
  the same as `reference:tools/compare/chrome/report-final4.txt`, and the exit code is 0.
  Any page that differs is a tool bug to fix here, not a masking opportunity. A new `LIVE`
  entry is allowed only for a value that changes between two loads of the same PHP page.

- [ ] **Step 8: Check stability and failure (Review Focus 3 and 4).**
  - Run again into `out/run2`. Expected: `report.txt` is byte-identical to run1's.
  - `node bin/parity.mjs --self-check out/run1/sigs.jsonl` exits 0.
  - `--rust http://127.0.0.1:1` exits non-zero, with `not captured: 231`.
  - Afterwards, `config.xml` on the VM matches the verified copy. The tool only reads, so this
    confirms it.

- [ ] **Step 9: Write `tools/parity/README.md` and commit.**
  - The README covers the endpoints, the env variables, the meaning of each report line, the
    rule for masks, and how to add a page.
  - Commit `tools/parity`.
    Message: `Parity tool: headless screen comparison against the stock GUI (231/231 on the reference build)`.

### Task 7: API parity tool

This rebuilds `reference:tools/compare/api/{sidebyside.mjs,oneside.mjs,diff.py,sets/}`.

**Files:**
- Create in `tools/parity/`: `src/api.js`, `src/api-compare.js`, `bin/api.mjs` and
  `sets/*.json`.
- Test: `tools/parity/test/api-compare.test.js`.

**Interfaces:**
- Consumes: `login` from Task 6, for the PHP session and CSRF token, read from the page as in
  `sidebyside.mjs`.
- Produces:
  - `apiCompare(php: string, rust: string): string[]` returns differences; empty means equal.
    The rules are `diff.py`'s:
    - PHP's `&lt; &gt; &amp;` are unescaped first;
    - objects compare by key set, and then key order;
    - numbers equal their string form.
  - `bin/api.mjs --set <file> [--side php|rust|both] --out <dir> [--verify-config <verified.xml>]`.
    - Rust is called with the bearer token from `POST /api/core/auth/login`.
    - With `--verify-config`, after the run it fetches `/conf/config.xml` over SSH (port 10022)
      and diffs it against the file, ignoring `<revision>` and `persisted_at`. It exits non-zero
      on any difference.

- [ ] **Step 1: Write the failing tests** in `test/api-compare.test.js`:
  - `escaped PHP equals raw Rust`: `apiCompare('{"a":"&lt;b&gt;"}', '{"a":"<b>"}')` deep-equals
    `[]`.
  - `key order is a difference`: `apiCompare('{"a":1,"b":2}', '{"b":2,"a":1}')` has length 1.
  - `number equals its string`: `apiCompare('{"a":"1"}', '{"a":1}')` deep-equals `[]`.
  - `a missing key is a difference`: `apiCompare('{"a":1,"b":2}', '{"a":1}')` has length 1.

- [ ] **Step 2: Run `npm test`.** Expected: the 4 new tests FAIL.

- [ ] **Step 3: Write `src/api-compare.js`, `src/api.js` and `bin/api.mjs`.** Copy the call
  sets from `reference:tools/compare/api/sets/`, renamed:

  | Reference set | New name |
  |---|---|
  | `sbs` | `reads` |
  | `sbs2` | `model-gets` |
  | `unk` | `unknown-routes` |
  | `srch` | `searches` |
  | `fwset` | `firewall-saves` |
  | `nat` | `nat-validation` |
  | `menu2` | `menu` |
  | `load` | `page-loads` |
  | `pwbk` | `users-backups` |
  | `noop` | `noop-saves` |

  Masks for live values (DUIDs, packet and byte counters, `elapsed`, generated key pairs) go in
  `masks.js` as `API_LIVE`, keyed by API path.

- [ ] **Step 4: Run `npm test`.** Expected: PASS, 9 tests.

- [ ] **Step 5: Run every set against the reference VM.**
  - Use `--side both --verify-config <scratchpad>/config-now.xml`.
  - Expected, with masks applied: every call matches in every set, and the config check passes.
  - Before masks, the differences seen this session were only the DUIDs (`model-gets`),
    counters (`menu`) and `page-loads` live values. Any other difference is a tool bug.

- [ ] **Step 6: Check stability (Review Focus 4).** Run `searches` and `page-loads` twice more.
  Expected: identical results.

- [ ] **Step 7: Document and commit.**
  - Document the commands in `tools/parity/README.md`, including that `firewall-saves`,
    `nat-validation` and `noop-saves` write config and must run with `--verify-config`.
  - Commit with the message `Parity tool: API side-by-side sets`. Push `rebuild` and watch CI
    pass.
