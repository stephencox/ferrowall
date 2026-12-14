# ferrowall

ferrowall is a web GUI for OPNsense. It is a Rust server and a React UI that offer the same
pages, settings and actions as the stock OPNsense GUI. It runs beside the stock GUI rather than
replacing it, and it uses OPNsense's own backend to apply changes: configd, `pluginctl`, the rc
scripts and the model migrations. It reads OPNsense's menu, form and model definitions from the
system it runs on.

## Status

0.4.2, verified against OPNsense 26.7.11p1 and 26.7.11 (0.1.1 is 26.7.10p1's).

This branch targets OPNsense 26.7.11p1: its recordings, form and model copies and parity runs are
from 26.7.11 and its patch release (`docs/releases/26.7.11.md` and `26.7.11p1.md` list what they
changed and where ferrowall carried it; `tools/release/README.md` is the procedure for the next
one).

The code is being rebuilt, one OPNsense area at a time, into a history that can be reviewed
commit by commit. The earlier, complete tree is on the `reference` branch (tag
`reference-2026-11-16`). There, 230 of the 231 navigable pages of the OPNsense 26.7 GUI match the
stock GUI in this branch's parity tool (`tools/parity`), and 311 of 314 API calls answer the
same. The differences are bugs in the reference: the firmware Updates tab starts an audit after
its own check, and three API answers differ in type. This branch fixes them, and matches every
page and call, before it replaces `main`.

So far the model layer (`crates/ferrowall-model`) loads, validates and saves all 59 core
models and the Captive Portal's, each matching what its own PHP class does.

The server (`crates/ferrowall-api`) answers routing, signing in (sessions, CSRF, API keys), the
ACL and the menu as the stock GUI does, with the model controller and save path the areas build
on, in the user's language from OPNsense's own catalogs.

The UI (`ui/`) shows the full menu as the stock sidebar does, in the user's language (the same
entries, names, links and order as the stock GUI for root, a limited user and a German user), with
the settings forms and grids the areas will use. A page not ported yet, and any plugin's page,
opens in the PHP GUI beside it.

System: all 44 pages of the System menu match the stock GUI on 26.7, with the same API answers
and the same writes to `config.xml`: Access (Users, Groups, Privileges, Servers, Tester),
Configuration (Backups, Defaults, History, Wizard), Firmware (Status, Settings, Changelog,
Updates, Plugins, Packages, Reporter, its log), Gateways (Configuration, Group, its log), High
Availability (Settings, Status), Routes (Configuration, Status, its log), Settings
(Administration, Cron, General, Logging, Miscellaneous, Tunables), Snapshots, Trust
(Authorities, Certificates, Revocation, Settings), the Log Files (Audit, Backend, Boot,
General, Web GUI), and Diagnostics (Activity, Services, Statistics). Sign-in takes every 26.7 server type (local, LDAP, RADIUS with PAP or
MS-CHAPv2, TOTP and their combinations) but Voucher, which comes with the Captive Portal.

Interfaces: every page of the Interfaces menu matches the stock GUI on 26.7, with the same API
answers and the same writes to `config.xml`: Assignments, Overview, Settings, the Devices
(Bridge, GIF, GRE, LAGG, Loopback, VLAN, VXLAN), Neighbors (Automatic Discovery, Static
Assignments, the Discovery log), Virtual IPs (Settings, Status), Diagnostics (ARP Table, DNS
Lookup, NDP Table, Netstat, Packet Capture, Ping, Port Probe, Trace Route), each interface's
own settings (`interfaces.php`: every IPv4 and IPv6 type, the wireless settings, Apply),
Point-to-Point (with its service provider lists) and Wireless (the clones and their status).
A save in either GUI can be applied in the other.

Firewall, part 1: the objects, the diagnostics and the shaper match the stock GUI on 26.7, with
the same API answers and the same writes to `config.xml`: Aliases (the editor for every type,
GeoIP, import and export, table sizes, Apply), Categories, Groups, Diagnostics (Aliases, States,
Sessions, Statistics), the Log Files (Live View with its filter templates, Overview, General,
Plain View) and the Shaper (Pipes, Queues, Rules, Status).

Firewall, part 2: the rules match the stock GUI too: Rules (every interface tab, the tree by
rule type and category, Inspect's statistics, moves within a priority group, CSV import and
export, Apply), NAT (Source NAT with its mode, Destination NAT with the anti-lockout rules,
One-to-One, NPTv6) and the Migration assistant.

Firewall, part 3: the legacy pages match too, with the stock pages' saves and messages:
Normalization (the general settings and the scrub rules with their moves), Schedules (the
calendar and its ranges), Outbound NAT (the mode, the manual rules with their bulk actions and
categories, the automatic rules), Settings: Advanced, and the rule lookup from a log line.
The Firewall menu is done: 67 pages, the API set (264 calls) and the menus for three users
match the stock GUI.

VPN, part 1: OpenVPN matches the stock GUI on 26.7, with the same API answers and the same
writes to `config.xml`: Instances (the role and type rule, static keys, key generation),
Client Specific Overrides, Client Export (the presets, the accounts, and each export type made
by OPNsense's own providers through the port's OpenVPN helper), Connection Status (sessions,
routes, kills and the service calls) and the log.

VPN, part 2: IPsec matches too: Connections (with their local and remote authentication,
children and pools, a copy taking its children along, IPsec's switch), Pre-Shared Keys, Key
Pairs (checked and made by OPNsense's own OpenSSL through the port's IPsec helper), Mobile &
Advanced Settings (with swanctl.conf's download), Virtual Tunnel Interfaces, the legacy
Tunnels view, Status Overview, Lease Status, SAD and SPD (with the manual entries), and the
log. The VPN pages so far (19), the API set (160 calls) and the menus for three users match
the stock GUI.

VPN, part 3: WireGuard matches too: Instances (with key pair generation), Peers (the
instance filter, PSK generation, each peer's instances kept in the instances' own lists),
the Peer generator (the next free address, the client config and its QR code, Store and
generate next), Status and the log. Across the whole VPN area, all 25 pages, the API set (195
calls, `config.xml` unchanged afterwards) and the menus for three users match the stock GUI.

Services, part 1: Unbound DNS matches the stock GUI on 26.7.10, with the same API answers and
the same writes to `config.xml`: General, Overrides (host overrides with their aliases as child
rows, set through the host as Unbound's own model reflects them, and their CSV), Advanced, Access
Lists, Blocklists (with the tester), Query Forwarding, DNS over TLS, Statistics, the log, and
Reporting: Unbound DNS (the query charts, top domains, the query log and its quick block and
allow); and the legacy Services: OpenDNS page (its Test/Update through the port's OpenDNS
helper). All 12 pages, the API set (60 calls, `config.xml` unchanged) and the menus for three
users match.

Services, part 2: DHCP matches the stock GUI on 26.7.10: Kea DHCP (the Control Agent, DDNS,
DHCPv4 and DHCPv6 with their subnets, reservations and their CSV, options, HA peers and PD
pools, both lease pages, the log), Dnsmasq DNS & DHCP (General, Domains, Hosts and their CSV,
the DHCP ranges, options, boot entries and tags with the Tags & Interfaces filter, the leases,
the log), the DHCP relay (relays with their status, destinations, the log) and Router
Advertisements. All 24 pages, the API sets (94 calls over the DHCP and Dnsmasq labs,
`config.xml` unchanged) and the menus for three users match.

Services, part 3: Network Time (General, GPS and PPS as the legacy pages, Status, the log),
Monit (Settings with its alerts, services and tests, Status, the log), Intrusion Detection
(Administration with its rulesets, rules, user rules and alerts, Policy with its rule
adjustments, the log) and the Captive Portal (zones, templates uploaded and downloaded as zips,
sessions, vouchers through the port's vouchers helper, the log) match the stock GUI on
26.7.10. All 16 pages, the API sets (116 calls over the NTP, Monit, IDS and Captive Portal labs,
`config.xml` unchanged) and the menus for three users match; with parts 1 and 2, every Services
page matches in its own lab.

Power: Reboot and Power Off match the stock GUI on 26.7.10, and with them the system status
every stock page's header shows: the status dot coloured by what is pending, its dialog (each
entry with its age and a dismiss for what isn't persistent, only what the user may open) and
the banners scoped to a page (an Unbound override's on Unbound's pages). The pages, the API set
(10 calls, `config.xml` unchanged; reboot and halt are never sent to a box) and the menus for
three users match.

Reporting, part 1: Traffic (each interface's in and out rates, the top hosts as bubbles, and Top
talkers) and Health (the RRD reports by category and subject, granularity, stacked or
logarithmic, zoom and CSV export, with the settings, the collected reports and the reset) match
the stock GUI on 26.7.10. Both pages, the API set (15 calls over the Health lab's fixed RRD
file, `config.xml` unchanged) and the menus for three users match; with Services part 3's
Unbound DNS, NetFlow and Insight (part 2) are the Reporting pages left.

Reporting, part 2: NetFlow (the capture settings with their validation, reconfigure, the cache
and the reset) and Insight (the interface totals over ten periods, the top ports and sources
as pies with reverse lookup, the packet and byte totals, the flow details with their filters,
and the export) match the stock GUI on 26.7.10. Both pages, the API set (22 calls over the
NetFlow lab, which captures on a spare NIC with its flows aggregated at fixed times;
`config.xml` unchanged) and the menus for three users match; every Reporting page now matches.

Lobby, part 1: License (the product's name, website and copyright from the box's version
file), Password (the old password, the new one twice under the password policy, the
language, and a new OTP seed for the groups allowed one) and the Dashboard's frame: the
widgets the user's privileges allow, their saved places packed as gridstack packs them, edit
mode (add, remove, duplicate, options, move and width buttons, save, restore the default) and
the first seven widgets (System Information, Memory, Disk, Swap, Mbuf, Picture, Notes). The
rest show stock's "Failed to load widget" until parts 2 and 3. The three pages, the API set
(7 calls, `config.xml` unchanged), the reads and the menus for three users match; nothing asks
for the product feed, which reaches out.

Lobby, part 2: the default dashboard's other widgets. Interfaces, Gateways (the chosen ones,
all by default), Services (start, stop and restart, the list locked while one runs),
Interface Statistics (a table, or a doughnut when narrow), Firewall (the live log and the
busiest rules from the log stream, or a doughnut of the rules), Traffic Graph and CPU (lines
from their streams), and Announcements, which is only ever tested on stubbed answers. Streams
are retried and closed as stock's, ticks wait for the last answer, and a widget that failed to
draw recovers on its next answer. The dashboard with every widget but Announcements, the reads,
the API set and the menus for three users match; the charts (stock's canvases) aren't compared.

Lobby, part 3: the rest of the widgets the dashboard offers. CARP Status, Firewall States,
Thermal Sensors, Monit Status, Certificates (hidden ones left out), IPsec Leases and Tunnels
(connect and disconnect), WireGuard, OpenVPN client and server connections (kill), Dnsmasq
and Kea leases, Live Log (a log followed from the menu's log pages) and Health Graph. No
dashboard widget shows "Failed to load widget" any more, and Lobby is done: every area of the
menu has been ported.

The update guard: each release carries the checksums of the OPNsense files it was verified
with (`crates/ferrowall-api/guard/<version>.json`, recorded by `tools/guard/record.sh`; today
26.7.11 and 26.7.11p1). On the box, ferrowall hashes the controllers, forms, models, views and legacy
pages it relies on and compares them with the closest verified version. A page standing on a
changed file is read-only in ferrowall: its config writes are refused (for every user) with a
message, and it shows a banner linking to the same page in the OPNsense GUI. Reads, searches
and service actions keep working, and so does every page whose files match. An OPNsense update
is noticed without a restart (the version file is looked at every 10 s).

## Branches

`main` is ferrowall: the rebuild, which replaced the first prototype on 2026-12-08. The
prototype's history is kept on `reference`. Work happens on `rebuild`, and every push
updates `main` with it.

## Install

ferrowall is a FreeBSD package in a signed repository on GitHub Pages
(`https://stephencox.github.io/ferrowall-pkg/`). On the OPNsense box (26.7.10p1 for 0.1.1,
26.7.11 or 26.7.11p1 for 0.2.0 to 0.4.2), as root, add the repository and its public key, then install:

```
mkdir -p /usr/local/etc/pkg/keys
fetch -o /usr/local/etc/pkg/keys/ferrowall.pub https://stephencox.github.io/ferrowall-pkg/ferrowall.pub
fetch -o /usr/local/etc/pkg/repos/ferrowall.conf https://stephencox.github.io/ferrowall-pkg/ferrowall.conf
pkg install ferrowall
sysrc -f /etc/rc.conf.d/ferrowall ferrowall_enable=YES
configctl ferrowall start
```

Update OPNsense first, then ferrowall: a release is verified against one OPNsense release.
On an older box (0.2.x, 0.3.x or 0.4.x on 26.7.10p1) its update guard finds the files 26.7.11
changed, among them the base controller and field types every MVC page stands on, so almost
every page is read-only in ferrowall until OPNsense is updated (the stock GUI is unaffected).

Then open `https://<box>:8443` and sign in as you do in the stock GUI. ferrowall starts at boot
from then on. `configctl ferrowall status|stop|restart` manage it, and `ferrowall_listen` in
`/etc/rc.conf.d/ferrowall` moves it to another address or port (default `0.0.0.0:8443`).

The stock GUI is untouched: it keeps its port, and the package installs nothing under its
files. Both GUIs edit the same configuration.

After an OPNsense update that ferrowall wasn't verified against, the pages whose stock files
changed turn read-only. Each one shows a banner linking to the same page in the stock GUI, where
the change can be made. Every other page keeps working. A ferrowall release verified against
the new OPNsense version lifts the banner. `pkg upgrade ferrowall` installs it and restarts
ferrowall.

`pkg delete ferrowall` stops it and removes it. Then delete the two files above.

## Building

```
cargo build --release
cargo test --workspace

cd ui
npm ci
npm run build        # into ui/dist
npm run typecheck && npm test

cd ..
npm ci && npx biome check   # lint and format, every JavaScript and TypeScript file
sh tools/ci-local.sh        # every CI job, as .github/workflows/ci.yml runs them
```

The server serves the built UI with `--ui ui/dist`, beside the PHP GUI:

```
ferrowall --listen 0.0.0.0:8443 --ui /path/to/ui/dist
```

## How this was built

> ferrowall was written with substantial help from an AI coding assistant (Claude, by
> Anthropic), under the direction and review of its maintainer. Every page is checked
> against the stock OPNsense GUI on a test system with the parity tool in `tools/parity`,
> and the maintainer reads and answers for every line. Commits made with that help carry a
> `Co-Authored-By` trailer.

The design and its record are in `docs/`: the spec
(`docs/superpowers/specs/2026-11-16-upstream-submission-design.md`), each area's plan and its
ledger of the decisions taken while carrying it out (`docs/superpowers/plans/`), and each
OPNsense release's checklist (`docs/releases/`). The bugs found in OPNsense along the way are
kept in one list outside the repository, from which the upstream pull requests are made.

## Licence

BSD 2-Clause; see `LICENSE`. OPNsense is a registered trademark of Deciso B.V. ferrowall is
not affiliated with or endorsed by the OPNsense project or Deciso.

Maintainer: Stephen Cox <stephencoxmail@gmail.com>
