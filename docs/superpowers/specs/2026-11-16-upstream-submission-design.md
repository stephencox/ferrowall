# Upstream submission: design

Date: 2026-11-16. Maintainer: Stephen Cox <stephencoxmail@gmail.com>.

The product is **ferrowall**, a web GUI for OPNsense (decided). "OPNsense" is Deciso's
trademark, so it stays out of the name and appears only in descriptions ("for OPNsense").
The name covers:
- the crates (`ferrowall-api`, `ferrowall-model`) and the binary (`ferrowall`);
- the rc service, the configd actions and the install path (`/usr/local/ferrowall`);
- the FreeBSD port (`www/ferrowall`) and the plugin (`os-ferrowall`);
- the GitHub repo, which is renamed from `opnsense-rs` to `ferrowall`.

## Intent

This repo is a Rust API and React UI that answers every page of the OPNsense 26.7 web GUI. The
Chrome comparison found all 231 navigable pages match the stock PHP GUI. The goal is to get it
in front of OPNsense users through the official channels, and eventually into core.

Stephen expects the maintainers not to like it: a different language, a new UI and a large
amount of code. So the work is as much about how it is received as about what it does. Today
it would read as one 840-file AI-assisted dump. It needs to read as a careful, small-step,
human-maintained project that respects how OPNsense is built.

## The path upstream (decided)

Plugin first, core later:

1. Finish and rebuild the code in this repo (`stephencox/opnsense-rs`, private for now).
2. Make it public, with its own package repository for OPNsense so users can try it.
3. Get the server and UI into FreeBSD ports. The `opnsense/plugins` rules say a service binary
   "should at least be available in FreeBSD ports" and "precompiled binaries in the plugins are
   not allowed".
4. Open an issue in `opnsense/plugins` describing the plugin, and give it time for discussion.
   This is also their rule for new plugins.
5. Send a small plugin PR: a Makefile with `PLUGIN_DEPENDS` on the port, an rc/configd service
   and one MVC settings page in their style (enable, listen address and port, start/stop).
   Their rules say "it is not possible to review and integrate plugins with a large initial
   codebase", so the plugin stays small and the bulk lives in the port.
6. Core is a later conversation, once the plugin has users and a track record.

Stephen is the maintainer (port and plugin). Tier 3 plugins are community-supported, so he
answers every issue and keeps up with every OPNsense update, or the plugin is removed.

## Goals

- **No gaps.** Every page and action the PHP GUI offers for core works, including the REST API
  with API-key (`key:secret`) logins, since the API-keys page is part of the GUI (my call).
  Firmware update, reboot, halt, factory reset and config restore are included.
- **Where the line is (decided).** Rust runs only programs OPNsense itself ships, and it never
  runs PHP we wrote. The programs it may run are configd actions (`configctl`), `pluginctl`,
  the `rc.*` scripts and `run_migrations.php`.
  - **Pure computation in the PHP GUI's code path is ported to Rust.** Examples: password
    verify and hash (Argon2id and bcrypt), the interface mapping, the default outbound NAT
    networks, and the rule-set display.
  - **Configuring the system goes through OPNsense's own entry points.** Examples:
    `interface_configure()`, `filter_configure()` and `system_routing_configure()`, called
    through the configd action or rc script that already does it.
  - **When something has no entry point and is too big to port**, we ask upstream for a configd
    action, or ship one small named helper script in the port. That helper uses only OPNsense's
    own functions. Each such case is listed in `PORT.md`.
  - The embedded PHP snippets in today's tree (`ifpage.rs`, `firewall/diag.rs`, `natout.rs`,
    `captive.rs`) are all replaced under these rules.
- **No sample data.** The server never answers with a fixture. `fixture_file`, `fixture_status`,
  `probe_set`, `probe_post`, the `gap_*` handlers and the UI's "Sample data" tag all go.
  Recorded data lives only in tests.
- **Human-readable code with no AI slop.** A maintainer opening any file should find code that
  looks written by a careful person who knows OPNsense (see Readability).
- **Reviewable history.** `main` is rebuilt as a sequence of commits a reviewer can read one at a
  time, each a coherent piece with its tests and parity evidence.
- **Parity stays proven.** At the end, the Chrome comparison is 231/231 again (or the full set
  for whichever release is targeted), and the API side-by-side sets match as they do today.
- **Stays current.** It tracks OPNsense releases, with a repeatable way to carry each update.

## Non-goals

- Changing anything in OPNsense core or the PHP GUI. The plugin runs beside it and uninstalling
  leaves the PHP GUI exactly as it was.
- Replacing OPNsense's backend. configd, `pluginctl`, `run_migrations.php`, the rc scripts and the
  service templates stay theirs and are called the same way the PHP GUI calls them.
- New features beyond what the PHP GUI offers. The UI may look better, but it offers the same
  settings, pages and actions.
- Plugin pages (decided). Pages from installed plugins (os-caddy, os-acme and others) stay in
  the menu and open in the PHP GUI. Porting plugins is possible later, as separate work.

## Anti-goals (failure even if it works)

- Hiding that AI helped. The README says plainly how it was built and how it was checked, and
  commits keep the `Co-Authored-By` trailer. Readable code is the aim, not disguise.
- A runtime path that can return made-up data, even as a fallback.
- A plugin PR that is large.
- Losing parity during the rebuild.
- `unsafe` code or lint exemptions (`#![forbid(unsafe_code)]` in every crate; fix code instead
  of adding `#[allow]` or disable comments).

## Constraints

- BSD 2-Clause licence on everything (their requirement for contributions). Add `LICENSE`.
- The OPNsense 26.7 test VM (QEMU in the `opn-qemu` container) is the parity reference. Safety
  rules for it: no reboot, firmware update, factory reset or config restore without asking,
  any test save is undone, and `config.xml` is checked against the verified copy afterwards.
- **First step (decided):** move the VM's disk and launch files out of the temporary
  `/tmp/grok-goal-…/implementer` bind mount to a durable location. The move must keep the VM
  bootable.
- **Destructive actions (decided).** Firmware update, reboot, halt, factory reset and restore are
  tested on a throwaway copy of the VM disk (a qcow2 overlay over the reference disk). They can
  be run there freely without asking each time. The reference VM keeps the rules above.
- Heavy builds go to the GPU box, not `videos`.
- The web stack stays Rust backend plus React. The plugin's one settings page is PHP MVC because
  that is what plugins are.

## Approaches considered

1. **Clean up in place.** Format, split `lib.rs`, rename, strip fixtures, then package. This is
   fastest, but the history stays one huge commit followed by large refactors, which is the
   impression we are trying to avoid.
2. **Re-land piece by piece into a fresh history (chosen).** Build a new `main` in reviewable
   commits, using today's tree as reference only. Every piece is re-read, restyled, completed
   and re-verified as it lands. This is the slowest option, roughly two to three times the
   cleanup effort, but the history becomes the review artefact.
3. **Shrink the scope.** Publish the API and a few pages first. This was rejected because it
   breaks "no gaps".

Stephen chose 2 because perception is the main risk and the history is what reviewers judge
first.

## How the rebuild works

- Today's tree is kept on a `reference` branch, tagged `reference-2026-11-16`. The new history
  starts as an orphan branch that becomes `main` once it reaches parity. The GitHub repo is
  private and new, so replacing `main` there is fine.
- **Foundation commits first:**
  - workspace and licence;
  - XML config document;
  - the model layer (field types, validation, the `serializeToConfig` and `toXML` behaviour,
    changed-only validation);
  - configd client;
  - sessions, CSRF and auth (Rust password verify and hash, and API keys);
  - API routing;
  - UI shell (router, menu, forms, grids).
- **Then one commit per OPNsense area**, in menu order (System, Interfaces, Firewall, VPN,
  Services, Power, Reporting, Lobby). An area that is too big for one readable commit is split
  by controller. Each area commit:
  - mirrors the PHP controller layout (below);
  - has no fixtures or gap handlers;
  - has its tests;
  - is checked against the PHP GUI on the VM (API side-by-side for that area's calls, and the
    Chrome comparison for its pages) before the next area starts.
- Commits are authored by Stephen with the `Co-Authored-By: Claude` trailer. Their messages
  say what OPNsense behaviour the commit matches and how it was checked.
- Stephen reads the core pieces himself before they land: the model, the save path, sessions
  and auth, and the configd client. Anything he cannot follow is rewritten.

## Readability

- **Layout mirrors OPNsense.** Every API controller
  `mvc/app/controllers/OPNsense/<Module>/Api/<Name>Controller.php` has a Rust twin at
  `crates/opn-api/src/<module>/<name>.rs`. Every legacy page `www/<page>.php` maps to one module
  named after the page. A reviewer can find the Rust for any PHP file by path.
- **Routing is a table that reads like their URL scheme** (module, controller, action to
  handler). It replaces the string-match chains in `lib.rs`.
- **Names use OPNsense's own terms.** Nothing is named after how the work was done (no `gap`,
  `probe`, `whole`, `fixture`, `f1`, `g1`). Tests are named for the behaviour they check.
- **Comments** say why, and cite the PHP file and function a piece matches. There is no
  narration of the work's history and no comment that restates the code.
- **Formatting and lints are enforced in CI:**
  - `rustfmt` and `prettier` at their defaults;
  - clippy with `too_many_lines` and `cognitive_complexity` turned on, met by restructuring the
    code;
  - ESLint for the UI.
- **`STYLE.md`** writes these rules down so future contributions follow them.
- **Slop review:** before each area lands, a reviewer with no context reads it looking for
  duplicated helpers, dead code, over-explaining comments, defensive code for impossible
  cases, and anything a maintainer would flag. Findings are fixed before commit.

## Following the installed OPNsense, not a copy

The UI and API read OPNsense's definitions from the system they run on: menu XML, form XML,
model XML, ACL and privileges. Today the menu and forms are baked in at build time from a copy
of core 26.7 (`core-26.7/`, `ui/src/generated/meta.json`). The rebuild serves them from the
installed `/usr/local/opnsense/mvc/app` at runtime, so a core update reaches the UI without a
rebuild. The repo keeps OPNsense files only as test data. This is my call. It removes a
vendored copy of their source, which would look bad, and it makes keeping up with releases
much cheaper.

## Keeping up with OPNsense releases

- The rebuild targets 26.7 (the VM's version). Before the FreeBSD port submission, the VM is
  updated (with Stephen's go-ahead) to the then-current release, and the delta is carried.
- A release-update routine:
  1. diff core between the two versions;
  2. map each changed PHP, XML or Volt file to its Rust or UI twin by path;
  3. port the changes;
  4. re-run the API side-by-side sets and the parity tool.
  The steps are written in `docs/` and scripted where possible. OPNsense ships minor updates
  every couple of weeks, so this routine must be quick.
- **Version mismatch (decided).** Each release records the OPNsense versions it was verified
  against. On an unverified installed version, the server still starts. Any page whose
  controller, model or form changed since the verified version goes read-only, with a banner
  linking to that page in the PHP GUI, until a matching release ships. The server knows which
  files changed by keeping checksums of the files it was verified with. Unchanged pages keep
  working.

## Proving parity

- **Unit and integration tests in CI** use recorded PHP responses and config files as golden
  data (as `crates/opn-api/testdata/` does today).
- **The live comparison runs against the VM before every release**, and its report is published
  with the release. It becomes a headless Playwright tool, `tools/parity/`, that anyone can run
  without Claude (my call). It is rebuilt cleanly from today's `tools/compare/` scripts, which
  stay on the `reference` branch only, and lands early in the new history.
- **CI** (GitHub Actions): `cargo test`, clippy, rustfmt, the UI build and lint, and a FreeBSD
  build (in a FreeBSD VM action) so the port is known to build.

## Packaging

- **A FreeBSD port** with `USES=cargo` and vendored crates, maintained by Stephen and submitted
  through FreeBSD Bugzilla. If FreeBSD declines a port that only works on OPNsense, the
  fallback is OPNsense's own `opnsense/ports` (my call). The plugin issue asks the maintainers
  which they prefer, so that issue may open while the FreeBSD submission is still pending.
- **The UI build inside the port.** Ports cannot fetch from the network during a build. How the
  npm dependencies are handled (a vendored distfile of `node_modules`, or a prebuilt `dist` in
  the release tarball) is for the builder to settle with ports policy. Prefer building from
  source if the ports reviewers accept it.
- **A rc script and configd actions** to start, stop and restart the service.
- **The plugin** (`os-<name>`, in the `www/` category): `PLUGIN_DEPENDS` on the port, the settings
  page, menu and ACL entries.
- **Coexistence.** By default it listens on its own port beside the PHP GUI, and the PHP GUI is
  never reconfigured. Taking over 443 is a later, opt-in step.
- **Privileges** match the PHP GUI's model. Following OPNsense's experimental GUI privilege
  separation is for the builder to assess.
- **Before upstream**, a package repository for OPNsense lets users install it. It is announced
  on the OPNsense forum. How it works (my call):
  - packages are built with poudriere in a FreeBSD VM on the GPU box (`.30`);
  - they are signed with a key only Stephen holds, kept off GitHub;
  - the repository is published on GitHub Pages;
  - nothing is exposed from the home network.

## Upstream gates

- Before the FreeBSD port submission:
  - parity is complete on the then-current release;
  - CI is green;
  - the repo is public.
- Before opening the `opnsense/plugins` issue:
  - the FreeBSD port is submitted;
  - forum users have run it from the package repo through at least one OPNsense minor update.
- Before the plugin PR:
  - the issue has had time for discussion;
  - the plugin shape matches what the maintainers said.

## Left to the builder

- The exact commit sequence and size within the rules above.
- How to split large PHP areas (for example the interface pages) into readable commits.
- The routing-table and handler shapes in Rust.
- The CI workflow details and the FreeBSD VM action.
- The UI asset handling in the port, within ports policy.
- The plugin directory category and file layout, following existing plugins such as `www/caddy`.
