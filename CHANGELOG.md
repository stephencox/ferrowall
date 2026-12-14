What changed in each ferrowall release, newest first. The same notes are on each GitHub release.

## 0.4.2 (2026-12-14)

_Verified against OPNsense 26.7.11p1, and safer to update together with OPNsense._

ferrowall 0.4.2 is verified against OPNsense 26.7.11p1 and 26.7.11. On 26.7.11p1, 0.4.1 made
the password page and Source NAT read-only, as p1 changed their files; 0.4.2 knows p1's
files, so no page is read-only on either release. The pages, fields, menus and wording are
stock's, as before. Desktop parity with the stock GUI is unchanged: over 246 pages, the same
known differences.

- The password page draws its OTP code as p1 does: the same code, three pixels a module.
- Source NAT shows p1's new help text for Interface, Translate Source IP and Translate Source
  Port (read from the box, so in English until OPNsense translates it).
- Updating ferrowall and OPNsense in one firmware update could leave configd half-started:
  OPNsense's own configd stop found no pid ("configd not running?") and its start then
  failed ("Unable to lock on the pidfile"). ferrowall's package now waits for configd to
  finish starting after it restarts it. If an update already showed those lines, run
  `service configd restart` once.

Update OPNsense to 26.7.11 or 26.7.11p1 first, then ferrowall: on 26.7.10p1, 0.2.x to 0.4.x
are mostly read-only (see 0.2.0's notes).

## 0.4.1 (2026-12-14)

_Design pass step 4: slow server calls are faster, and dialogs and Save work on a phone._

ferrowall 0.4.1 is verified against OPNsense 26.7.11, as 0.2.x to 0.4.0 are. It is the
fourth step of the design pass: the server calls a real gateway showed were slow, and the
phone items left from step 3. The pages, fields, menus and wording are stock's, as before.
Desktop parity with the stock GUI is unchanged: over 246 pages, the same 12 known
differences.

**Faster**

- Status reads that keep configd busy (service status, interface and gateway status, DHCP
  leases, firewall states and rules, IPsec, Unbound statistics, system health and others)
  are kept for at most 5 seconds and refreshed in the background. Any change or action
  through ferrowall drops them, so the next read shows it; a change made outside ferrowall
  shows within 5 seconds.
- Calls that ran several configd actions one after another now run them together, among
  them firmware information, system information and the Dnsmasq leases.
- On the test VM, calls slower than 300 ms went from 15 to 7, and the traffic graph's top
  talkers take 1.7 s, were 3.5 s.
- On a real gateway (measured after release, every page loaded once): calls slower than
  300 ms went from 51 to 38 and slower than 1 s from 13 to 9. Firmware information takes
  5.6 s, was 9.4 s, and a service's status on the second and later pages of an area 20-35
  ms, was 0.5 s.
- Going back to Firmware Packages, the firewall's live log or the firewall statistics shows
  the last answer at once while the fresh one loads (0.4.0's known gap). The live log's new
  lines still come straight from the firewall.

**On a phone**

- Dialogs fill the screen, and a form's Save stays in reach at the bottom while you scroll.
- The live log's cards show the action as a coloured chip, and the firmware updates' cards
  name the current and new versions.
- Lists with no rows no longer show a select-all box, fields with no label no longer show
  an empty one, and the DNS and traceroute diagnostics no longer draw a box in a box.

Known gap: going back to Firmware Packages or Privileges takes 0.2-0.4 s, the time to draw
their long lists.

Update OPNsense to 26.7.11 first, then ferrowall: on 26.7.10p1, 0.2.x to 0.4.x are mostly
read-only (see 0.2.0's notes).

## 0.4.0 (2026-12-13)

_Design pass step 3: every page works on a phone._

ferrowall 0.4.0 is verified against OPNsense 26.7.11, as 0.2.x and 0.3.x are. It is the
third step of the design pass: phones. The pages, fields, menus and wording are stock's, as
before. Desktop parity with the stock GUI is unchanged: over 246 pages, the same 12 known
differences.

**On a phone**

- Every page fits a 390 px phone with no sideways scroll; 36 pages scrolled before,
  including the firmware lists, the firewall's live log, the shaper statistics and System
  Health.
- Lists read as cards, on the model pages and the legacy ones alike. A tap opens the row,
  its actions (Edit, Delete, Move, Enable) sit in the card's menu, and numbers carry their
  column's name. Selection and bulk actions work from the cards.
- Legacy forms put the label above the field, and long help text wraps.
- The firmware tabs scroll, and a grid's sortable columns are chips above its cards.

**On a desktop**

- A grid's header stays in view while you scroll its rows (unless the grid is wider than
  the page and scrolls sideways itself).
- Firmware Packages draws at once and fills its rows after: 26 ms to the first frame, was
  202 ms.

Known gap: going back to Firmware Packages, the firewall's live log or the firewall
statistics takes 160-400 ms, as their answers are not kept between visits.

Update OPNsense to 26.7.11 first, then ferrowall: on 26.7.10p1, 0.2.x to 0.4.x are mostly
read-only (see 0.2.0's notes).

## 0.3.1 (2026-12-13)

_Design pass step 2: pages load faster, and pages that sent requests in a loop are fixed._

ferrowall 0.3.1 is verified against OPNsense 26.7.11, as 0.2.x and 0.3.0 are. It is the
second step of the design pass: speed. The pages, fields, menus and wording are stock's, as
before. Desktop parity with the stock GUI is unchanged: over 246 pages, the same 12 known
differences.

**Faster**

- A list you go back to shows its last rows at once, marked "Updating", until the fresh
  answer replaces them. Any save or action drops every kept answer, so the next read always
  shows its effect; a form always loads its values fresh.
- While a list shows kept rows, its switches, Delete and bulk actions wait for the fresh rows
  (under a second); Edit and Clone stay available, as their dialogs load fresh.
- A page starts loading before the menu and the rest of the shell finish, and the menu
  fetches a page's code when you hover over it.
- Measured on a lab box: going back to a list, 564 ms to 82 ms (the slowest 5%); opening a
  page from cold, about 450 ms to about 140 ms.

**Fixed**

- IPsec Tunnels, the VIP status page and five other pages sent requests in a loop (about 360
  a second on IPsec Tunnels) for as long as they were open.
- Search, sort and paging did nothing on Firewall Aliases and Trust Certificates.
- On the VIP status page, the CARP maintenance button is drawn only from fresh data, so it
  can't act on an old state.

Not yet on a phone: the firmware lists, the firewall's live log, the shaper statistics and
System Health still scroll sideways; they come in a later step.

Update OPNsense to 26.7.11 first, then ferrowall: on 26.7.10p1, 0.2.x and 0.3.x are mostly
read-only (see 0.2.0's notes).

## 0.3.0 (2026-12-12)

_Design pass step 1: a new look with dark mode throughout, and better lists, forms and dialogs on a desktop and a phone._

ferrowall 0.3.0 is verified against OPNsense 26.7.11, as 0.2.x is. It is the first step of a
design pass: the same pages, fields, menus and wording as stock, drawn to look and work
better on a desktop and on a phone. Desktop parity with the stock GUI is unchanged: over 246
pages, the same 12 known differences as before.

**Look**

- A new theme: an orange accent, a dark sidebar, a system font, and dark mode throughout.
- One loading, empty and failure state on every page, with Retry where a load failed.
- Graphs draw at their box's full width and pick the time under the mouse.

**Lists**

- Toolbars in one order (search, actions, Delete selected, Add, maximize), placeholder rows
  while a list loads, and Retry when it fails.
- On a phone, each row is a card (its title, status and values, with an Actions menu), each
  list keeps its own Add button, and Select All selects the page.

**Forms and dialogs**

- On a phone, dialogs open full screen and Save stays in reach in a bar at the bottom.
- A save with errors lists them at the top of the form; each entry opens the field's tab
  and focuses it.
- Multi-selects are a dropdown with checkboxes, search, Select All and Clear All, showing
  the chosen labels as stock does; fields you type values into show one chip per value.

**Accessibility**

- Status icons, the sidebar's hover, focus and selected item, and dark mode meet contrast
  for text and icons.

Not yet on a phone: the firmware lists, the firewall's live log, the shaper statistics and
System Health still scroll sideways; they come in a later step.

Update OPNsense to 26.7.11 first, then ferrowall: on 26.7.10p1, 0.2.x and 0.3.0 are mostly
read-only (see 0.2.0's notes).

## 0.2.1 (2026-12-12)

_Fixes for wrong gateway lists and other bugs a test on a live 26.7.11 gateway found, plus dark-mode and grid tidy-ups._

ferrowall 0.2.1 is verified against OPNsense 26.7.11, as 0.2.0 is. It fixes what a test on a
live 26.7.11 gateway found: every page and 404 API reads compared side by side with the stock
GUI, then a look at the pages themselves.

**Fixes**

- Interfaces: an interface's IPv4 and IPv6 gateway lists each offered the gateways of both
  protocols (an IPv4 WAN gateway in the IPv6 list), because the gateway field's
  `protocol` setting was never applied.
- System: Access: Servers: an edit with a missing or unknown id opens the empty form that adds
  a server, as stock does; it showed the server list.
- System: Configuration: Defaults: a mount that several plugin models share (Zenarmor's) is
  named after the same model as in stock.

**UI**

- In dark mode, scrollbars, list boxes and other native controls are drawn dark.
- The axis text of the Health, Traffic and dashboard graphs reads in dark mode.
- Grids keep text cells to one line, cut off with an ellipsis and whole on hover, so a long
  alias content or description no longer makes a row a screen tall.
- Interfaces: Overview and the jobs grid have one Commands column, not two.
- A plugin's menu section with an icon the menu doesn't know (Zenarmor) gets a plugin icon
  and lines up with the others.
- The dashboard's Interfaces widget no longer breaks addresses mid-number.

Update OPNsense to 26.7.11 first, then ferrowall: on 26.7.10p1, 0.2.x is mostly read-only
(see 0.2.0's notes).

## 0.2.0 (2026-12-11)

_Carries OPNsense 26.7.11 into ferrowall: update OPNsense first, as most pages are read-only on 26.7.10p1._

ferrowall 0.2.0 is verified against OPNsense 26.7.11.

**Update OPNsense to 26.7.11 first, then ferrowall.** On a box still on 26.7.10p1, 0.2.0's
update guard finds the files 26.7.11 changed, among them the base controller and field types
every MVC page uses, so almost every page is read-only in ferrowall there (the stock GUI is
unaffected). Stay on 0.1.1 until the box runs 26.7.11.

What 26.7.11 changed, carried into ferrowall (the full per-file list is
`docs/releases/26.7.11.md`):

- Security: the GUI's successful sign-in line matches 26.7.11's lockout handler
  (GHSA-962w-pxc8-rhr4), so a good login resets the failure count; Firewall: Log Files: Live
  View cleans its URL hash filter as stock now does (GHSA-jc2q-xwmc-r3wh).
- Bulk deletes check every item first: users, certificate authorities (refused while a
  certificate, CA or OpenVPN instance uses one), certificates, firewall groups, bridges, and
  WireGuard peers (dropped from their instances).
- Firewall: GeoIP settings saved through their own setter; the port-forward export leaves out
  `created`.
- Interfaces: a posted wireless clone name is ignored; CARP address status in the overview.
- Unbound: the blocklist tester takes several domains and shows one row per domain.
- Intrusion Detection: the alert search phrase, the rule sort, and setting a rule to 0
  disabling it.
- Captive Portal: a template in use can't be deleted.
- OpenVPN export: a read-only user can export with unchanged presets.
- Kea: Add Reservation per lease identifier (MAC, Client ID or DUID), the lease's subnet
  preselected.
- WireGuard: the peer generator starts each peer with a fresh pre-shared key.
- Dashboard: the Swap widget in whole MB; Firmware shows the product fingerprint; the model
  changes of 26.7.11 (hostname lists, Kea option 252, Monit, OpenVPN keepalive, reply-to and
  gateway rules needing a direction, the setup wizard's DNS override).

Verified: every API and legacy page case re-recorded on a 26.7.11 throwaway, parity in all 13
lab states, and the update guard checked on the box.

## 0.1.1 (2026-12-11)

_A security update: replaces dependencies that had RustSec advisories; upgrade from 0.1.0 with pkg upgrade._

ferrowall 0.1.1, verified against OPNsense 26.7.10p1 (FreeBSD 15.1). A security update: upgrade from 0.1.0 with `pkg upgrade ferrowall`.

## Security

0.1.0 was built with dependencies that have RustSec advisories. 0.1.1 updates them:

- `serde_json` 1.0.157:
  - RUSTSEC-2026-0650: parsing untrusted JSON could overflow the stack.
  - RUSTSEC-2026-0649 and RUSTSEC-2026-0659.
- `url` 2.5.9: RUSTSEC-2026-0592.
- `quick-xml` 0.41: RUSTSEC-2026-0194 and RUSTSEC-2026-0195.
- `pin-project-lite` and `serde_core`: the yanked versions are replaced.

## The package

- **Removing and reinstalling:** removing a running ferrowall and installing it again later now leaves it stopped, as a first install does. 0.1.0 would start it again.
- **Upgrading:** `pkg upgrade` from 0.1.0 restarts a running ferrowall on the new version.

## Distfiles

The port's two distfiles are attached, built reproducibly from this tag by `tools/package/distfiles.sh`. The port that built the package is `port/` at the commit after the tag ("Port: crates and distinfo for 0.1.1"), because a tag can't hold its own distfiles' checksums.

- `ferrowall-0.1.1.tar.gz`: the source. SHA256 `090073481eedc4c4fd15c27ffb3b71a482878f4a62a31aa92187ce3efc7f290b`
- `ferrowall-ui-0.1.1.tar.gz`: the built UI. SHA256 `3f2f0da814cd2aa20ebbfa3fb4612655a7a85fac89ffd70fc70e3b46f1ab371b`

## Checks

- On a reset 26.7.10p1 box, the package passes all 11 install checks, including a `pkg upgrade` from the published 0.1.0.
- Parity with the stock 26.7.10 GUI, golden state:
  - Menus: 3 of 3 users match.
  - API sets: 23 of 23 match.
  - Pages: 237 of 245 match.
    - The other 8 are the known differences in `tools/release/known-differences.txt`.
    - `/status_wireless.php?if=` differed once in the full run, then matched alone twice. The stock dashboard's widgets fired their calls before the capture ended.
- pkg installs 0.1.1 from the signed repository, and refuses a catalog with a byte changed and a copy signed with another key.
- CI now also runs `cargo deny`, `cargo audit`, `npm audit`, Biome, shellcheck, betterleaks over the tree and the whole history, actionlint and zizmor.

## 0.1.0 (2026-12-10)

_The first release: a web GUI that runs beside OPNsense's own on port 8443, installed from a signed package repository._

ferrowall 0.1.0, verified against OPNsense 26.7.10p1 (FreeBSD 15.1).

ferrowall is a web GUI for OPNsense: a Rust server and a React UI that offer the stock GUI's pages, settings and actions, running beside it on port 8443 and applying changes through OPNsense's own backend.

## Install

From the signed package repository at https://stephencox.github.io/ferrowall-pkg/. The README's "Install" section has the steps.

## Distfiles

The port's two distfiles are attached, built reproducibly from this tag by `tools/package/distfiles.sh`. The port that built the package is `port/` at b444228 ("Release 0.1.0"): a tag can't hold its own distfile's checksum, so `distinfo` comes after it.

- `ferrowall-0.1.0.tar.gz`: the source. SHA256 `544a4369da5b8ab7bb95e08659c9c0e722f6265d656e02f926106fcf2176f7f1`
- `ferrowall-ui-0.1.0.tar.gz`: the built UI. SHA256 `3a294e9b7b0b183c85ce13b7510465f35205156f8dd6c648f90676ea59c072b4`

## Parity with the stock GUI

From the last golden run, compared against the stock 26.7.10 GUI on the same box with the release routine (`tools/release/`):

- Menus: 3 of 3 users match (root 213 entries, a limited user 9, a German-language user 11).
- API sets: 23 of 23 match.
- Pages: 236 of 246 match.
  - Eight differences are known and listed in `tools/release/known-differences.txt`:
    - Six pages no menu links to, where stock draws its not-found view in the shell: `/ui/index`, `/ui/trust/` and the four `interfaces_wireless*.php` pages 26.7 no longer has.
    - `/index.php?wizard_done`.
    - `/ui/diagnostics/log/core/`.
  - `/ui/user_portal` was fixed after the run started, and matched on its own rerun.
  - The firmware update check isn't compared, because it runs a real check.

## The package

- On a reset 26.7.10p1 box, the package passes all 8 checks:
  - it installs;
  - configd starts it;
  - the update guard trusts the box;
  - a port in use fails the start;
  - it starts at boot when enabled;
  - an upgrade restarts it;
  - removing it leaves no service or action;
  - `config.xml` is unchanged.
- pkg installs from the signed repository, and refuses a catalog with a byte changed and a copy signed with another key.
- The package installs nothing under the stock GUI's files.
