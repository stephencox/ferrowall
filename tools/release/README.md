# Carrying an OPNsense release

ferrowall targets one OPNsense release at a time. Moving it to the next one is done on the
throwaway VM (`~/vm/opn-26.7/scratch.sh`, never the reference VM), in this order.

0. **Is there a release to carry?** `sh tools/release/check.sh` compares OPNsense's newest
   final release (the tags of github.com/opnsense/core; betas, release candidates and
   hotfixes don't count) with the versions ferrowall is verified for (`guard/*.json`, a
   hotfix `26.7.10p1` counting as `26.7.10`), and prints `up to date: …` or `new release: …`.
   It reads GitHub's public tags and sends nothing else; `test_check.sh` checks it offline.

1. **Archive the old box's GUI.** Boot the throwaway on its golden and archive what the GUI
   is made of, with the package list: `sh tools/release/archive.sh OLD` writes
   `gui-OLD.tar.gz` and `pkg-OLD.txt` in the current directory.

2. **Update it** with the stock firmware update (`configctl firmware update`, as the GUI's
   Update button does). The throwaway can't reach out by default, so for the update only
   start it with `SCRATCH_NET=open sh ~/vm/opn-26.7/scratch.sh start` (Stephen approves the
   download) and point `/etc/resolv.conf` at the user-mode network's resolver
   (`nameserver 10.0.2.3`). As run for 26.7.11 (2026-12-11):
   - `configctl firmware check` twice: the first upgrades pkg itself (2.8.4_1 to 2.8.4_2)
     and then reports the box up to date; the second shows the update;
   - `configctl firmware update` fetches the packages and the base set (FreeBSD p8) and
     reboots once;
   - on the new version, `/etc/resolv.conf` is written back by
     `php -r 'require_once("system.inc"); system_resolver_configure();'`.

   Archive it the same way (`gui-NEW.tar.gz`, `pkg-NEW.txt`), shut it down, and make its
   disk the new golden with `~/vm/opn-26.7/make-golden-<version>.sh` (the overlay converted
   to `golden-<date>.qcow2`, its `SHA256SUMS-<date>`, and `scratch.sh` pointed at it). The
   box is restricted again from its next start.

3. **List the changes.** `sh tools/release/gui_diff.sh gui-OLD.tar.gz gui-NEW.tar.gz` names
   every changed file and the ferrowall files that port it. Its output becomes
   `docs/releases/<version>.md`, the checklist every later step fills in.

4. **Refresh the copies** of the box's model definitions, forms and menus under
   `crates/*/testdata/` from the new archive.

5. **Re-record everything** on the new golden: `record.sh configd` first (the model
   recorders answer configd from its files), then every other `tools/goldens/record.sh`
   mode and the other model recorders (`tools/goldens/README.md`), then every HTTP case with
   `tools/goldens/rerecord.sh <state>` for each state in `recipes.txt`, and the legacy
   pages' cases with `legacy.sh`. A recording that changed is a failing test: port the
   change, or, when the release diff has nothing that explains it, re-record that prefix
   alone after a reset before believing it. As 26.7.11 taught:
   - the lab config (`lab.in.xml`, `lab.php.xml`) takes the sections the update migrated on
     the golden (diff the box's `/conf/config.xml` against it), before the model recorders;
   - pass `rerecord.sh` recipes.txt's own prefixes, never a shorter one that covers several
     (`interfaces_` ran every interfaces prefix as one sequence, the overview seeing the
     devices the earlier cases made); `ipsec_status_` goes alone, after the state's setup;
   - `record.sh openvpn_trust` needs `openvpn_seed.sh lab` and `port/test/configure.sh`
     first, and `portal_seed.sh strip` re-records the template script's answers;
   - on the restricted box some answers carry no data (DNS lookups, traceroute, packet
     capture, top talkers, Unbound's query statistics, the RADIUS tester): when their
     controllers are unchanged, keep the older recordings and say so in the checklist.

6. **Compare.** First record the new release's manifest and embed it (step 8): the deployed
   build's guard otherwise finds the release's changed files and makes every page on one
   read-only, which the compare reports as differences (26.7.11 found this, the first carry
   with the guard). Then, for each state below, `sh tools/release/state.sh <state>` builds it on a reset
   throwaway (seeds, the port's helpers, ferrowall deployed) and `sh tools/release/compare.sh
   <state>` runs its parity: the pages, the menus (golden) and its API sets, each set from a
   fresh copy of `config.xml` (`--verify-config`), ending `compare <state>: ok` or `FAILED
   (<runs>)` with each run's log under `tools/parity/out/release-<state>/`. Reset after.
   state.sh resets and starts the box itself: run it on a stopped or a booted box, never one
   still booting (its reset asks for a shutdown over SSH, which a booting box can't answer,
   and gives up after 300 s). Rehearsed on 26.7.10p1 (2026-12-09): `state.sh golden` takes
   about 2 minutes and `compare.sh golden` about 50 (245 pages and the linked files, three
   menus, 23 API sets);
   `state.sh vpn` about 3 minutes and `compare.sh vpn` about 4 (22 pages, the `vpn` set).
   `RELEASE_DRY_RUN=1 sh tools/release/state.sh <state>` prints a state's steps without
   running them; `test_release.sh` (run by `tools/ci-local.sh`) checks both scripts without a
   VM. The throwaway's own scripts stay the lab's (`~/vm/opn-26.7/scratch.sh`,
   `deploy-ferrowall.sh`; `SCRATCH` and `DEPLOY` name others). What the states hold, as run
   for 26.7.10:
   - the lab state: `tools/goldens/interfaces_seed.sh lab`; `tools/goldens/http_setup.php`
     run on the box (the users `limited`, `readonly` and `deutsch`, and the API keys);
     `tools/lab/lab.sh start` and `tools/lab/vm-fixture.php` (the LDAP, RADIUS and TOTP
     servers); and the golden's `<trigger_initial_wizard/>` removed, as finishing the wizard
     does (with it, the stock `index.php` starts the wizard);
   - before any browser signs in (parity.mjs, menu.mjs, a look by hand), `root` and `readonly`
     are saved a dashboard layout without Announcements, through the User model on the box
     (its `dashboard` JsonField, as `save_widgets` stores it): stock's sign-in lands on the
     dashboard, and Announcements has configd fetch opnsense.org's news (`firmware feed`).
     For 26.7.10, `root` got every widget ferrowall draws but Announcements (System
     Information, Memory, Disk, Swap, Mbuf, Picture, Notes, CPU, Interfaces, Gateways,
     Services, Interface Statistics, Firewall, Traffic Graph, and Lobby part 3's CARP,
     Firewall States, Thermal Sensors, Monit, Certificates, IPsec Leases and Tunnels,
     WireGuard, OpenVPN clients and servers, Dnsmasq and Kea leases, Live Log and Health
     Graph) and `readonly` the default layout less Announcements. The same layout serves the
     vpn state, where the IPsec, WireGuard and OpenVPN widgets have live tunnels; every other
     state leaves WireGuard out (`layouts.php <state>`): with WireGuard off stock still asks
     `service/show` (`"0"` is true in JavaScript, bug row 139) and the port says it is off,
     so no dashboard would match. Parity loads
     the dashboard and never clicks the widgets' buttons (Services' start and stop, IPsec's
     connect and disconnect, OpenVPN's kill).
     configd's log must then have no `Fetching product information feed` after a sign-in;
   - `~/vm/opn-26.7/deploy-ferrowall.sh`: ferrowall on the box's port 443, the stock GUI
     tunnelled to 10540 and ferrowall to 10544. Every parity command below takes
     `--php http://127.0.0.1:10540 --rust http://127.0.0.1:10544` (their defaults are the
     reference VM's tunnels);
   - the pages: `bin/parity.mjs` over all of `pages.json`. The pages of areas ferrowall does not
     serve yet (no route in `ui/src/pages.ts`) differ
     by design; every page it serves must match;
   - the menus: `bin/menu.mjs` as root, `limited` and `deutsch`;
   - the API sets: each with `--ssh-port 10122` (the default is the reference VM),
     `--api-key-file` (root's key) and `--verify-config` from a copy of `/conf/config.xml`
     taken just before it; `trust-ca-seed` with `--side php` before the trust sets, as it
     adds the CAs they read, and so changes the config on purpose: api.mjs exits 1 on it, and
     compare.sh passes it when all its calls were sent and the config did change (a seed PHP
     refused leaves it as it was). Every state gets
     `port/test/configure.sh` (the helpers: without them the Trust, OpenVPN and IPsec
     answers fall back), and the sets run in these states, each from a reset:
     - golden (as above): every set but `firewall`, `firewall-saves`, `nat-validation`,
       `vpn` and `services`;
     - rules (`firewall_seed.sh rules-lab`, then `configctl filter reload`): `firewall`,
       `firewall-saves`, `nat-validation`. The lab's sections were recorded on an older
       release, so the first save migrates them (26.7.10: `created`/`updated` into `audit`,
       new fields) and `firewall-saves` reports the config changed; check it instead by
       running it with `--side rust` and with `--side php` from the same copy and diffing
       the two results;
     - vpn (`ipsec_seed.sh seed` and `lab`, `openvpn_seed.sh lab`, `wireguard_seed.sh lab`,
       the helpers, then each seed's `start` and `ipsec_seed.sh status`): `vpn`, and the VPN
       pages again;
     - unbound (`unbound_seed.sh lab` and `start`, the helpers): `services`, and the
       Services pages again.
     - dhcp (`interfaces_seed.sh lab`, `dhcp_seed.sh lab`, `start` and `leases`, the
       helpers): `dhcp`, and the Kea, DHCP relay and Router Advertisements pages again;
     - dnsmasq (`interfaces_seed.sh lab`, `dhcp_seed.sh lab-dnsmasq`, `start-dnsmasq` and
       `leases-dnsmasq`, the helpers): `dnsmasq`, and the Dnsmasq pages again.
     - ntp (`interfaces_seed.sh lab`, `ntp_seed.sh lab` and `start`, the helpers): `ntp`, and
       the NTP pages again (General, GPS, PPS, Status, the log);
     - monit (`interfaces_seed.sh lab`, `monit_seed.sh lab` and `start`, the helpers):
       `monit`, and the Monit pages again;
     - ids (`interfaces_seed.sh lab`, `ids_seed.sh lab` and `start`, the helpers): `ids`, and
       the Intrusion Detection pages again;
     - portal (`interfaces_seed.sh lab`, `portal_seed.sh lab` and `start`, the helpers):
       `portal`, and the Captive Portal pages again (the vouchers through the port's vouchers
       helper).
     state.sh runs `tools/goldens/http_setup.php` on the box before every state's seeds
     (root's API key, which the seeds use, and the `limited` user), as `http.sh` does.
     - power (the helpers, the build deployed, then `power_seed.sh lab` last: a filter
       reload rewrites its `/tmp/rules.error`): `power`, and the Power pages and
       `/ui/unbound/general` (the override banner) again. No set, case or run ever POSTs
       `/api/core/system/reboot` or `/halt`.
     - health (the helpers, the build deployed, then `health_seed.sh lab`: one RRD file with
       fixed timestamps, which no cron run touches): `reporting`, and the Traffic and Health
       pages again.
     - netflow (the helpers, the build deployed, then `netflow_seed.sh lab` and `data`:
       capture on vtnet2 as opt2, the lab's flows at fixed times and in the last two
       hours; nothing started): `netflow`, and the NetFlow and Insight pages again.
     The pages never include `/ui/core/firmware#checkupdate` (golden runs parity.mjs with
     `--except` it, so the linked files are still compared): it runs a real firmware check,
     and the box reaches OPNsense's mirror through the VM's network (on 2026-12-09 it did,
     and upgraded `pkg` on the throwaway). The throwaway reaches out without it too (ntpd's
     pool, Unbound's roots) as long as `scratch.sh`'s LAN is an unrestricted `-netdev user`.

     A page that differs passes only when `known-differences.txt` lists it for that state,
     each entry read against stock and explained there; compare.sh names the known ones
     (`pages: ok (known: …)`) and fails on any other (`pages: FAILED (new: …)`). A release
     that changes a known page's answer gets its entry re-read, or removed once ported.

7. **Close the checklist.** Every row of `docs/releases/<version>.md` names the commit that
   carried it or why it changes nothing ferrowall answers.

8. **Record the manifest.** On the new golden, freshly reset (nothing seeded or deployed):
   `sh tools/guard/record.sh <version>`, with `<version>` the box's own `product_version`
   (`26.7.10p1`). It writes `crates/ferrowall-api/guard/<version>.json`, the checksums of
   every file the update guard tracks; add it to `EMBEDDED` in
   `crates/ferrowall-api/src/guard/manifest.rs`. The release is then verified for that version
   too: on a box whose files match it, no page is read-only.

   What the guard does on a box it wasn't verified for: every tracked file is hashed and
   compared with the closest manifest; a file whose checksum differs, that is missing, or
   that no manifest lists is changed. A page standing on a changed file (an API controller and
   the models it names; a UI page's controller, forms, views and the API those call; a legacy
   page's script) refuses config writes with the guard's message, and the shell shows its
   banner. Checked on the throwaway 2026-12-08: a comment appended to Cron's API controller
   made `/ui/cron` (and only it) read-only, a cron job add was refused with `config.xml`
   unchanged, Tunables still saved, and restoring the file and touching
   `/usr/local/opnsense/version/core` cleared it within the 10 s check, without a restart.
   Checked again on 26.7.11 (2026-12-11) with Trust's `CaController.php`: only `/ui/trust/ca`
   went read-only, a CA add was refused with the guard's message, a Cron job add saved, and
   restoring it cleared it. A file changed without an update is seen once the version file
   is touched (or the snapshot ages out), and the first request after that answers the
   previous snapshot while the new one is built: ask twice.

`test_gui_diff.sh` checks `gui_diff.sh` on archives of its own; `tools/ci-local.sh` runs it.
