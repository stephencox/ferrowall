# ferrowall packaging: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Roadmap item 15. Anyone on OPNsense 26.7 can add one repository, `pkg install
ferrowall`, start it, and sign in to it on port 8443 beside the stock GUI.
- **The port:** the `www/ferrowall` port, its rc script and its configd actions.
- **The build:** poudriere, on the GPU box (`.30`).
- **The repository:** a signed package repository on GitHub Pages.
- **The repo:** `stephencox/ferrowall` made public.

**Where things stand (2026-12-09):**
- **Done:** every menu area is ported, the update guard is in (verified for 26.7.10p1), and the
  release routine is rehearsed (`main` = `rebuild` = `5048b1f`).
- **26.7.11 came out today.** Carrying it is the routine's own plan. A package built for
  26.7.10p1 still works on 26.7.11: the guard turns read-only only the pages whose files
  changed. The forum announcement (roadmap 16) waits for the carry, but this plan doesn't.
- **Already in the repo:**
  - `port/files/` holds the nine PHP helpers and `actions_ferrowall.conf`;
  - `port/test/configure.sh` installs them on the throwaway by hand;
  - `PORT.md` explains each helper.
- **Not yet in the repo:** a port `Makefile`, a plist, an rc script, a version tag or a
  release.
- **The binary's defaults already fit a package:**
  - it listens on `0.0.0.0:8443`, with TLS from the web GUI's certificate in `config.xml`;
  - it reads `/usr/local/opnsense/mvc/app` and `/conf/config.xml`;
  - it keeps its sessions in `/var/db/ferrowall/sessions`;
  - it serves the UI only with `--ui <dir>`.
  - Its TLS is rustls with ring, so it needs no OpenSSL at run time.
- **The GPU box `.30` (192.168.12.30) didn't answer SSH on 2026-12-09** ("No route to host").
  Task 3 starts by checking it.

**Architecture:**
- **The port lives in the repo as `port/`.** It is laid out as `www/ferrowall` and copied
  into a ports overlay for poudriere.
  - `USES=cargo` with `CARGO_CRATES`: the ports framework fetches each crate as a distfile.
    `Makefile.crates` is generated in the build VM and committed.
  - The sources come from two distfiles of our own, attached to the GitHub release `vX.Y.Z`.
    Both are made reproducibly by `tools/package/distfiles.sh`, so `distinfo` holds before
    and after the repo is public. Until then, poudriere reads them from its local distfiles
    cache.
    - `ferrowall-X.Y.Z.tar.gz`: `git archive` of the tag.
    - `ferrowall-ui-X.Y.Z.tar.gz`: the built `ui/dist`.
  - **The UI is prebuilt** (the spec leaves this to the builder, within ports policy). A
    source build would need node, npm and esbuild's FreeBSD binary in a no-network build.
    That question goes to the ports reviewers in roadmap 16.
- **What the package installs:**
  - `/usr/local/ferrowall/bin/ferrowall`;
  - `/usr/local/ferrowall/ui/…`;
  - `/usr/local/ferrowall/libexec/*.php`, the helpers;
  - `/usr/local/etc/rc.d/ferrowall`;
  - `/usr/local/opnsense/service/conf/actions.d/actions_ferrowall.conf`.
  - Nothing under the trees the update guard tracks.
- **The rc script** `ferrowall`, using `daemon(8)`:
  - `ferrowall_enable` (default `NO`);
  - `ferrowall_listen` (default `0.0.0.0:8443`);
  - `ferrowall_flags`.
  - It runs as root, as the stock GUI's backend calls do.
  - A start that doesn't bind its port within 10 s fails and says why.
  - configd's `ferrowall start|stop|restart|status` call it.
- **The build VM:** FreeBSD 15.1-RELEASE in qemu on `.30`, run from Docker with `/dev/kvm`,
  as `scratch.sh` runs the throwaway. It is managed by `tools/package/buildvm.sh`. Inside it:
  - poudriere, with jail `151amd64` and ports tree `default` on the quarterly branch;
  - an overlay holding `www/ferrowall`;
  - build dependencies fetched as packages (`PACKAGE_FETCH_BRANCH=quarterly`), so Rust
    isn't compiled.
- **The repository:**
  - `pkg repo` signs it in the build VM, with a key only Stephen holds. The key is made
    there by a script Stephen runs.
  - Its files are published as the sole commit of branch `gh-pages` in a separate public
    repo, `stephencox/ferrowall-pkg`. Each publish replaces that commit, so the
    repository's history doesn't grow with every package.
  - Users add `/usr/local/etc/pkg/repos/ferrowall.conf` and the public key.

**Tech Stack:** FreeBSD ports framework (`USES=cargo`), poudriere, `pkg repo`, `daemon(8)`,
POSIX sh, qemu in Docker on `.30`, `gh`. No new crates or npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`, "Packaging" and
"Upstream gates". Roadmap item 15 of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`.

## Global Constraints

- **Stephen approves each outward step, in chat, immediately before it.** A yes to this plan
  isn't one. These are:
  - **every download,** asked with its name, source and approximate size:
    - the FreeBSD 15.1 VM image, about 700 MB;
    - the poudriere jail's base set, about 200 MB;
    - the ports tree, about 1 GB;
    - the build-dependency packages, about 400 MB;
    - the crates' distfiles, about 60 MB;
  - **creating the signing key:** Stephen runs `make-key.sh` himself;
  - **creating `stephencox/ferrowall-pkg`** and turning on its Pages;
  - **pushing the tag `v0.1.0`** and creating its GitHub release;
  - **making `stephencox/ferrowall` public.**
- **The signing key never leaves the build VM.** Its private half isn't in the repo, a
  configd argument, a log or a chat message. Only `ferrowall.pub` is committed.
- **Heavy work on `.30`, never on videos.** `.30` has 8 GiB of RAM: the VM gets 4 GiB and two
  cores, and poudriere builds one package at a time (`PARALLEL_JOBS=1`). Anything needing
  sudo on this laptop or on `.30` is a script for Stephen.
- **The throwaway only, reset after.** Check `docker ps` and MemAvailable ≥ 6 GiB first, and
  leave it alone while another session has it. Nothing on it is set to reach out:
  packages reach it by `scp`, and the repository by `file://`.
- **The version is 0.1.0**, Cargo's workspace version, tagged `v0.1.0`. The port's
  `DISTVERSION` and the tag agree, and a test checks it.
- **Names:**
  - the port is `www/ferrowall`, installed under `/usr/local/ferrowall`; the plugin
    `os-ferrowall` is roadmap 16's;
  - "OPNsense" appears only in descriptions ("for OPNsense");
  - the licence is BSD-2-Clause.
- **The area plans' constraints apply:**
  - no lint bypass and no `unsafe`;
  - don't run `npm ci`: the UI builds from the existing `ui/node_modules`;
  - commits as Stephen with the trailer, staging explicit paths;
  - push both branches as the memory note says;
  - local CI with `sh tools/ci-local.sh` (GitHub Actions is stopped by billing).
- **Every OPNsense bug found goes into the upstream bug list**,
  `~/code/opnsense-rs/docs/upstream-php-bugs.md`. Re-read it before editing it.

## Review Focus

1. **Removing or upgrading the package leaves a sane box.**
   - `pkg delete` stops the service and removes the configd actions, and configd forgets
     them.
   - `pkg upgrade` restarts a running ferrowall on the new binary.
   - Neither touches `config.xml`.
   - Pinned in Task 4: "removal leaves no service and no action", and "config.xml unchanged".
2. **Port 8443 already taken** (another service, or the stock GUI moved there).
   - The start fails within 10 s, says the port is in use, and `status` says it isn't
     running.
   - It never restart-loops in silence.
   - Pinned in Task 4: "a taken port fails the start".
3. **Distfiles that can't be rebuilt byte for byte** would break `distinfo` for everyone who
   fetches them. Two runs of `distfiles.sh` on the same tag give the same SHA-256s. Pinned
   in Task 2: "the distfiles are reproducible".
4. **A repository pkg doesn't verify.**
   - With our `ferrowall.conf`, pkg refuses a tampered `packagesite`.
   - It refuses a repo signed with another key.
   - It accepts ours.
   - Pinned in Task 5: "pkg refuses a tampered or foreign-signed repository".
5. **Secrets in the history** when the repo goes public. Over the full history:
   - private keys are each listed and judged (lab-only test keys, as the tests use);
   - no token, API key or password other than the lab's public defaults.
   - Pinned in Task 6: "the history holds no secret".

---

### Task 1: The port, its rc script and its configd actions

**Files:**
- Create: `port/Makefile`, `port/pkg-descr`, `port/pkg-plist`, `port/files/ferrowall.in`,
  `tools/package/test_port.sh`
- Modify:
  - `port/files/actions_ferrowall.conf` (start, stop, restart, status);
  - `tools/ci-local.sh` (`parity` job runs `test_port.sh`);
  - `crates/ferrowall-api/tests/http/guard.rs` (or the guard's unit tests);
  - `PORT.md` (a "What the package installs" section).

**Interfaces:**
- Produces:
  - `port/Makefile`:
    - `PORTNAME=ferrowall`, `DISTVERSION=0.1.0`, `CATEGORIES=www`;
    - `MASTER_SITES=https://github.com/stephencox/ferrowall/releases/download/v${DISTVERSION}/`;
    - `DISTFILES=${PORTNAME}-${DISTVERSION}${EXTRACT_SUFX} ${PORTNAME}-ui-${DISTVERSION}${EXTRACT_SUFX}`;
    - `USES=cargo`, `.include "Makefile.crates"` (Task 3 generates that file);
    - `CARGO_INSTALL=no`, with `do-install` placing the files listed below;
    - `post-install` appends the UI files to `${TMPPLIST}` with `find`;
    - `LICENSE=BSD2CLAUSE`, `LICENSE_FILE=${WRKSRC}/LICENSE`;
    - `USE_RC_SUBR=ferrowall`;
    - `ONLY_FOR_ARCHS=amd64`;
    - `COMMENT=Web GUI for OPNsense, in Rust and React`.
  - `pkg-plist`: the static files (binary, helpers, actions file) and an `@postexec` and
    `@preunexec` pair that restart configd. It stops a running ferrowall before removal and
    restarts it after an upgrade.
  - rc script variables:
    - `ferrowall_enable` (`NO`);
    - `ferrowall_listen` (`0.0.0.0:8443`);
    - `ferrowall_flags` (empty);
    - pidfile `/var/run/ferrowall.pid`, log `/var/log/ferrowall.log`.
  - configd: `ferrowall start|stop|restart|status`, which run `/usr/local/etc/rc.d/ferrowall
    onestart|onestop|onerestart|onestatus` (one*: configd acts whatever the enable flag says,
    as stock's actions do).

- [ ] **Step 1: Write `tools/package/test_port.sh`** (plain sh, offline, `ok:`/`not ok:` lines,
  exit 1 on any failure), with these checks:
  - "the port's version is Cargo's": `DISTVERSION` equals `[workspace.package] version`.
  - "every helper is installed and listed": each `port/files/ferrowall-*.php` appears in
    `pkg-plist` as `ferrowall/libexec/<name>`, and every libexec entry has a file.
  - "the rc script parses and names its settings":
    - `sh -n` passes on `files/ferrowall.in` with `%%PREFIX%%` replaced by `/usr/local`;
    - `rcvar=ferrowall_enable` is set;
    - `: ${ferrowall_listen:=0.0.0.0:8443}` is set;
    - `--ui /usr/local/ferrowall/ui` is passed.
  - "configd's actions run the rc script": the `[start]`, `[stop]`, `[restart]` and
    `[status]` sections each run `/usr/local/etc/rc.d/ferrowall one<verb>`, and the nine
    helper sections are unchanged.
- [ ] **Step 2: Write the Rust test `the_package_installs_nothing_the_guard_tracks`.** It
  reads `port/pkg-plist` and asserts that no entry falls under a `manifest::TRACKED` tree with
  a tracked extension. Write it before the plist exists: it must fail (file missing).
- [ ] **Step 3: Run both.** Expected: every `test_port.sh` check `not ok`, and the Rust test
  FAIL.
- [ ] **Step 4: Write the port.**
  - The Makefile, the plist and `pkg-descr` (two paragraphs: what it is, and that it runs
    beside the stock GUI on 8443 and changes nothing until started; "for OPNsense").
  - The rc script:
    - `start_precmd` makes `/var/db/ferrowall` with mode 0700;
    - `start_postcmd` waits up to 10 s for `sockstat -4l -p <port>` to show ferrowall;
      otherwise it prints `ferrowall: <addr:port> not bound, see /var/log/ferrowall.log`,
      stops the daemon and exits 1;
    - `daemon -f -P ${pidfile} -o /var/log/ferrowall.log`, without `-r`, so it never
      restart-loops.
  - The four configd sections.
- [ ] **Step 5: Run both again.** Expected: `test_port.sh` all ok, and the Rust test PASS.
  Add `test_port.sh` to ci-local's `parity` job, beside `test_release.sh`.
- [ ] **Step 6: Run `sh tools/ci-local.sh`.** Expected: every job ok. Commit: "Package: the
  www/ferrowall port, its rc script and configd actions".

### Task 2: Reproducible distfiles

**Files:**
- Create: `tools/package/distfiles.sh`, `tools/package/test_distfiles.sh`
- Modify: `tools/ci-local.sh` (`parity` job runs `test_distfiles.sh`)

**Interfaces:**
- Produces: `sh tools/package/distfiles.sh <tag> <outdir>` writes two files and prints one
  `SHA256 (<file>) = <hex>` line for each, in `distinfo`'s format. It exits 2 for a tag that
  doesn't exist, or whose `ui/package-lock.json` differs from the working tree's
  (`node_modules` would not match it).
  - `ferrowall-<v>.tar.gz`:
    `git archive --format=tar --prefix=ferrowall-<v>/ <tag> | gzip -n -9`.
  - `ferrowall-ui-<v>.tar.gz`, built in a temporary `git worktree` of the tag whose
    `ui/node_modules` is a symlink to the main checkout's. Then `npm run build`, then:
    - `tar --sort=name --mtime=@<tag's commit time> --owner=0 --group=0 --numeric-owner`
      with prefix `ferrowall-ui-<v>/`;
    - `| gzip -n -9`.
  - `<v>` is the tag without its `v`.

- [ ] **Step 1: Write `test_distfiles.sh`** (offline; it makes a throwaway local tag
  `test-distfiles-v0.0.0` on HEAD and deletes it on exit). Checks:
  - "the distfiles are reproducible": two runs into two directories give identical SHA-256s
    for both files;
  - "the source distfile is the tag": its file list equals `git ls-tree -r --name-only` of
    the tag, under the prefix;
  - "the UI distfile holds the built UI": it has `index.html` and at least one
    `assets/*.js`;
  - "an unknown tag is refused" with exit 2.
- [ ] **Step 2: Run it.** Expected: `not ok` (no script).
- [ ] **Step 3: Write `distfiles.sh`.** If the UI build isn't reproducible (Vite output
  differing between runs), find the cause and fix the build config. Don't loosen the test.
- [ ] **Step 4: Run it.** Expected: all ok. Add it to ci-local's `parity` job.
- [ ] **Step 5: Run `sh tools/ci-local.sh`, and commit** "Package: reproducible distfiles".

### Task 3: The build VM and poudriere on `.30`

**Files:**
- Create:
  - `tools/package/buildvm.sh`: on `.30`, `start|stop|ssh`, as `scratch.sh` does.
    Docker runs alpine with qemu, the VM disk is under `~/ferrowall-build/` on `.30`, SSH
    is forwarded to `127.0.0.1:10222` there, and the VM gets 4 GiB and two cores.
  - `tools/package/poudriere-setup.sh`, run in the VM: `pkg install poudriere git-lite`;
    jail `151amd64` from 15.1-RELEASE; ports tree `default` from the quarterly branch;
    `poudriere.conf` with `PACKAGE_FETCH_BRANCH=quarterly`, `PARALLEL_JOBS=1` and
    `ALLOW_MAKE_JOBS=yes`; the overlay `ferrowall` (a null mount of `/build/overlay`).
  - `tools/package/build.sh <tag>`, from this laptop:
    - makes the distfiles (Task 2) and copies them into the VM's distfiles cache;
    - syncs `port/` to `overlay/www/ferrowall`;
    - runs `poudriere bulk -j 151amd64 -p default -O ferrowall www/ferrowall`;
    - copies the package back to `build/pkg/` here (gitignored).
  - `tools/package/README.md`: the steps, and which ones need Stephen.
  - `port/Makefile.crates` and `port/distinfo`, generated in the VM by `make cargo-crates`
    and `make makesum`.
- Modify: `.gitignore` (`/build/`)

- [ ] **Step 1: Check `.30`.** Over SSH, check:
  - that it answers;
  - that `/dev/kvm` is usable by the SSH user;
  - that Docker runs without sudo;
  - at least 30 GB free;
  - the free memory.

  If something needs sudo, write `tools/package/host-setup.sh` for Stephen and wait for him.
  If `.30` is down, ask Stephen. This is the plan's only blocking question.
- [ ] **Step 2: Ask for the VM image download** (FreeBSD-15.1-RELEASE-amd64-ufs.qcow2.xz from
  download.freebsd.org, about 700 MB). Then `buildvm.sh start`. Expected: SSH answers, and
  `freebsd-version` says `15.1-RELEASE…`.
- [ ] **Step 3: Ask for the jail and ports downloads** (sizes in Global Constraints), then run
  `poudriere-setup.sh`. Expected: `poudriere jail -l` lists `151amd64`, and `poudriere ports
  -l` lists `default` and `ferrowall`.
- [ ] **Step 4: Generate `Makefile.crates` and `distinfo`** in the overlay port. Asking for the
  crates download, run `make cargo-crates > Makefile.crates`, then `make makesum`. Copy both
  back into `port/`. Expected: `distinfo` holds the two ferrowall distfiles, with the
  SHA-256s `distfiles.sh` printed, and one entry per `Cargo.lock` package with a
  `source` (211 today: 213 packages less `ferrowall-model` and `ferrowall-api`).
- [ ] **Step 5: Tag `v0.1.0` locally (not pushed) and run `build.sh v0.1.0`.** Ask for the
  build-dependency download first. Expected: the bulk build ends "Built ports: www/ferrowall",
  and `build/pkg/ferrowall-0.1.0.pkg` exists. In its `pkg info -l` output:
  - the plist's static files;
  - the UI's files;
  - no file under a guard-tracked tree.
- [ ] **Step 6: Check the binary's linkage.** `ldd` in the VM on the built binary lists only
  base libraries (`libc`, `libthr`, `libm`, `libgcc_s`, `libexecinfo` or similar). It must
  list nothing from `/usr/local/lib`, so it doesn't depend on OPNsense's packages.
- [ ] **Step 7: Run `sh tools/ci-local.sh`.** Expected: every job ok. Then `test_port.sh` gains
  a check: "distinfo names the version's distfiles". Commit: "Package: poudriere builds
  www/ferrowall on the build VM".

### Task 4: The package installed on the throwaway

**Files:**
- Create: `tools/package/test_install.sh`, run from this laptop against the throwaway (reset
  and started).
- Modify: `tools/package/README.md`

**Interfaces:**
- Consumes: `build/pkg/ferrowall-0.1.0.pkg` (Task 3), the configd actions (Task 1).

- [ ] **Step 1: Write `test_install.sh`.** It saves a copy of `/conf/config.xml` first and
  compares at the end, ignoring `<revision>` and `persisted_at`. Each check prints `ok:` or
  `not ok:`:
  - "the package installs": `pkg add` the file. Then `/usr/local/ferrowall/bin/ferrowall
    --version` says `0.1.0`, and `configctl ferrowall status` says it isn't running.
  - "configd starts it": after `configctl ferrowall start`, these answer within 10 s
    (through an SSH tunnel to guest 8443):
    - `curl -k https://127.0.0.1:<tunnel>/` gives 200 or a redirect to the sign-in page;
    - `/ui/core/dashboard` gives the shell with a `csrf-token` meta tag.
  - "the guard trusts the box": `/ferrowall/shell`, signed in as root, has `guard.verified`
    true and no read-only message.
  - "a taken port fails the start": with ferrowall stopped and `nc -l 8443` holding the
    port, `configctl ferrowall start` reports `not bound`. Then `status` says it isn't
    running, and no ferrowall process is left.
  - "it starts at boot when enabled": run `sysrc -f /etc/rc.conf.d/ferrowall
    ferrowall_enable=YES`, then `shutdown -r now` over SSH. This is allowed on the throwaway
    and never done through the API. Once SSH answers again, 8443 answers.
  - "an upgrade restarts it": with ferrowall running, `pkg add -f` the same package (pkg runs
    the upgrade scripts). ferrowall's PID then differs and 8443 still answers.
  - "removal leaves no service and no action": `pkg delete -y ferrowall` stops it. After it:
    - nothing is listening on 8443;
    - `/usr/local/ferrowall/bin`, the helpers, the rc script and the actions file are gone;
    - `configctl ferrowall status` gives configd's unknown-action answer.
  - "config.xml unchanged": the copy matches.
- [ ] **Step 2: Run it** on a reset throwaway with the Task 3 package. Expected: all ok. If
  OPNsense's boot doesn't start `/usr/local/etc/rc.d` services from `/etc/rc.conf.d`, find
  out how it starts them (`rc.opnsense`), decide the smallest change, record the ruling, and
  pin it here.
- [ ] **Step 3: Run a short parity check against the packaged build.** Use `parity.mjs` with
  `--rust` on the 8443 tunnel and `--only` for: `/ui/core/dashboard`, `/ui/cron`,
  `/system_general.php`, `/ui/trust/cert`, `/ui/diagnostics/log/core/system`. Expected: 5/5,
  since the package must serve the same pages as the deployed build.
- [ ] **Step 4: Run `scratch.sh reset`, then `sh tools/ci-local.sh`, and commit** "Package:
  installed, started, rebooted and removed on 26.7.10p1".

### Task 5: The signed repository on GitHub Pages

**Files:**
- Create:
  - `tools/package/make-key.sh`: Stephen runs it. In the build VM it writes
    `/usr/local/etc/ssl/ferrowall/repo.key` (RSA 4096, 0600, root) and copies the public half
    out to this laptop as `tools/package/ferrowall.pub`.
  - `tools/package/repo.sh`, which in the VM:
    - copies the package into `/build/repo/${ABI}/latest/All/`;
    - runs `pkg repo /build/repo/${ABI}/latest /usr/local/etc/ssl/ferrowall/repo.key`;
    - copies the signed tree back to `build/repo/` here.
  - `tools/package/publish.sh`: commits `build/repo/` as the sole commit of `gh-pages` in a
    scratch clone of `stephencox/ferrowall-pkg`, adding `ferrowall.pub`, `ferrowall.conf`
    and an `index.html` saying how to install. Then force-pushes it.
  - `tools/package/ferrowall.conf`, the user's repo file:
    - `url: "https://stephencox.github.io/ferrowall-pkg/${ABI}/latest"`;
    - `signature_type: "pubkey"`;
    - `pubkey: "/usr/local/etc/pkg/keys/ferrowall.pub"`;
    - `enabled: yes`.
  - `tools/package/test_repo.sh`, run against the throwaway.
- Modify: `tools/package/README.md`, `README.md` (an "Install" section)

- [ ] **Step 1: Write `test_repo.sh`.** It installs from a `file://` copy of the signed
  repository on the throwaway, using `ferrowall.conf` with only its `url` changed:
  - "pkg installs from the signed repository": `pkg update -r ferrowall`, then `pkg install
    -y -r ferrowall ferrowall`, succeed.
  - "pkg refuses a tampered or foreign-signed repository":
    - a `packagesite.pkg` with one byte changed fails `pkg update`;
    - so does a copy signed with a throwaway test key (made in the VM, deleted after).
- [ ] **Step 2: Stephen runs `make-key.sh`.** Ask him in chat and wait. Then run `repo.sh`, and
  `test_repo.sh` on a reset throwaway. Expected: all ok. Reset after.
- [ ] **Step 3: Ask Stephen** to create `stephencox/ferrowall-pkg` (public) and turn on Pages
  from `gh-pages`, or to OK this plan's `gh repo create` and Pages API calls. Then run
  `publish.sh`. Expected:
  - `curl -sI https://stephencox.github.io/ferrowall-pkg/FreeBSD:15:amd64/latest/meta.conf`
    answers 200, from this laptop;
  - the published `packagesite.pkg`'s SHA-256 equals the local one.
- [ ] **Step 4: Write the README's "Install" section.** It covers:
  - the two files to add;
  - `pkg install ferrowall`;
  - `sysrc -f /etc/rc.conf.d/ferrowall ferrowall_enable=YES`;
  - `configctl ferrowall start`;
  - `https://<box>:8443`;
  - that the stock GUI is untouched, and what the read-only banner means.
- [ ] **Step 5: Run `sh tools/ci-local.sh`, and commit** "Package: a signed repository on
  GitHub Pages". `test_port.sh` gains a check: "ferrowall.pub is a public key, and no private
  key is tracked anywhere in the tree".

### Task 6: The repo made public

**Files:**
- Create: `tools/package/test_history.sh` (offline; it reads the whole history)
- Modify: `README.md` (status line: "0.1.0, verified against OPNsense 26.7.10p1")

- [ ] **Step 1: Write `test_history.sh`:** "the history holds no secret". It runs
  `git log -p --all` and fails on:
  - a `PRIVATE KEY` block not listed in `tools/package/known-test-keys.txt` (each listed one
    with the file it lives in and why it's a lab-only key);
  - a GitHub, Slack or AWS token pattern;
  - a `password`/`secret` value other than the lab defaults it names: `opnsense`,
    `limited-pw-1`, `lab-ppp-secret`, `lab-opendns-pass` and `masked-key`.
- [ ] **Step 2: Run it.** Read every hit. A real secret stops the task: tell Stephen. He
  decides whether to rewrite history; this plan never does. Lab keys go into
  `known-test-keys.txt` with their reason. Expected at the end: ok.
- [ ] **Step 3: Write the README's status line,** and run `sh tools/ci-local.sh`. Commit:
  "Release 0.1.0".
- [ ] **Step 4: Ask Stephen in chat** for the three outward steps, together:
  - push the tag `v0.1.0`;
  - create the GitHub release `v0.1.0` with the two distfiles and the parity summary from
    the last golden run;
  - `gh repo edit stephencox/ferrowall --visibility public
    --accept-visibility-change-consequences`.

  On his yes, do them in that order. Expected:
  - the release's two asset URLs answer 200 anonymously (`curl -sIL`);
  - their SHA-256s equal `port/distinfo`'s.
- [ ] **Step 5: Push both branches,** and update the memory note. The roadmap goes on to 16
  (upstream), after the 26.7.11 carry.
