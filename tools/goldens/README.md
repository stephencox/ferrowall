# Golden files

The tests in `crates/ferrowall-model` compare against output recorded from OPNsense's own PHP
classes. `record.sh` produces it on the throwaway VM (`~/vm/opn-26.7/scratch.sh start`, SSH on
port 10122), never on the reference VM: it replaces that VM's `/conf/config.xml` while it
records.

    sh tools/goldens/record.sh xml|fields|php|rules|openvpn|unbound|dhcp|monit|ids|ipsec|wireguard|cidr_range|openvpn_trust|filter_inc|configd|models|validate|json|defaults|firmware|auth|acl|menu|forms|gettext

| Case | Input | What PHP records |
|------|-------|------------------|
| `xml` | `testdata/xml/*.in.xml` | the file as `Config::__toString()` writes it, and U+FFFE/U+FFFF set through SimpleXML (`nonchars.php.xml`) |
| `fields` | `testdata/goldens/fields.cases.json` | per case, a one-off model's `getNodes()`, changed fields, `performValidation()` and `toXML()` (`fields.php`) |
| `php` | `testdata/goldens/strnatcasecmp.cases.json` | `strnatcasecmp()` of each pair |
| `configd` | the actions in `record_configd()` | `configctl -- <action>`, into `testdata/configd/` |
| `models` | every class in `testdata/models/` | per core model, `getNodes()`, `getNodeContent()`, `toXML()`, full validation and the section `serializeToConfig()` writes, unchanged and after adding an item (`models.php`) |
| `validate` | `testdata/goldens/validate.cases.json` | per case, a one-off model's changed fields, `performValidation()` changed-only and full, and `validate()` (`validate.php`) |
| `openvpn` | `testdata/xml/openvpn_lab.xml` in `lab.in.xml`, `testdata/goldens/openvpn_rules.cases.json` | the OpenVPN model's `getInstanceById()` over the lab and legacy sections, and per case its `performValidation()` and the instance's vpnid (`openvpn_rules.php`, one process per case) |
| `ipsec` | `testdata/xml/ipsec_lab.xml` in `lab.in.xml`, `testdata/goldens/ipsec_rules.cases.json` | Swanctl's `getNodes()` and `getNodeContent()` over the lab with the `ipsec list legacy_vti` answer, and per case its (or IPsec's) `performValidation()` and the fields the case reads back (`ipsec_rules.php`, one process per case) |
| `wireguard` | `testdata/xml/wireguard_lab.xml` in `lab.in.xml` | Client's, Server's and General's `getNodes()` and `getNodeContent()` over the lab (`wireguard_rules.php`) |
| `unbound` | `testdata/xml/unbound_lab.xml` in `lab.in.xml`, `testdata/goldens/unbound_rules.cases.json` | Unbound's `getNodes()`, `getNodeContent()` and configd's `service list` over the lab, and per case the aliases a host's set adds and deletes (AliasReflector) and `performValidation()`'s messages (`unbound_rules.php`, one process per case) |
| `dhcp` | `testdata/xml/dhcp_lab.xml` in `lab.in.xml`, `testdata/goldens/dhcp_rules.cases.json` | each DHCP model's `getNodes()` and `getNodeContent()` and configd's `service list` over the lab, and per case `performValidation()`'s messages (`dhcp_rules.php`, one process per case) |
| `defaults` | `testdata/xml/lab.in.xml` | ConfigMaintenance's installed models and sections, and each section's DefaultsController reset on its own (`defaults.php`) |
| `openvpn_trust` | the OpenVPN lab on the guest (`openvpn_seed.sh lab`, then `port/test/configure.sh`) | what the port's Trust helper parses from each certificate and the OpenVPN helper's certificates, keys masked (`openvpn_trust.php`), into crates/ferrowall-api's `testdata/trust/openvpn.json` |
| `firmware` | crates/ferrowall-api's `testdata/firmware/cases.json` | Core's FirmwareController over a stand-in Backend answering from the cases (`firmware.php`), into `testdata/firmware/golden.json` |
| `gettext` | the installed menus, forms, models and field types | `gettext()` in German for every msgid the ported code translates (`gettext.php`), and the German catalog cut down to those msgids (`testdata/locale/`) |

`fields` and `validate` record each case twice: in English, and in German as
`ControllerRoot::setLang()` sets it up (`*.de_DE.php.json`), for the texts PHP translates.

The model recorders (`fields`, `validate`, `models`) install `testdata/xml/lab.in.xml`, the lab
config with its keys redacted, as the VM's config for their session, and put the VM's own
config back afterwards. Every file a recorder writes is checked (`record.sh no_keys`) for
private keys, OpenVPN static keys, WireGuard-form keys (44 base64 characters ending in `=`)
that `wireguard_lab.public` doesn't list (the WireGuard lab's public keys and the all-zero
test key), and the IPsec and WireGuard labs' own secrets (each line of
`~/vm/opn-26.7/ipsec_lab.secrets`, `wireguard_lab.secrets`, `unbound_lab.secrets` and `dhcp_lab.secrets`, or of the files `LAB_SECRETS`
names); one that holds any is deleted and recording stops. `http.sh` masks every unlisted
WireGuard-form key in a `wireguard_` case as `masked-key`.
`test_guards.sh`, which `tools/ci-local.sh`'s parity job runs, checks that guard on files of
its own.

`openvpn_seed.sh` makes the OpenVPN lab on the throwaway through the stock API (a CA and
certificates, a local user, a static key, a server, a client of it, a disabled tap server, an
override and an export preset) and records its sections into `testdata/xml/openvpn_lab.xml`
with every secret masked as `masked-key`. The unmasked sections go to
`~/vm/opn-26.7/openvpn_lab.private.xml`, outside the repository, for `openvpn_seed.sh lab` to
put back after a reset, so the lab's uuids and refids stay the same.

`ipsec_seed.sh` makes the IPsec lab the same way: a loopback device assigned as LABIPSEC with
two TEST-NET-1 addresses and a pass rule, two mirrored PSK connections (only their IKE SAs can
come up on one box: a child SA's two ends would be the same SAD entry), a disabled certificate
connection on a lab CA, a pool, a manual SPD, a disabled VTI, two key pairs, a PSK, and legacy
phase 1 and 2 entries written into `config.xml` (26.7 has no page that makes them). Its
secrets are random, kept in `~/vm/opn-26.7/ipsec_lab.secrets` (0600), and masked in
`testdata/xml/ipsec_lab.xml` as `masked-key` (private keys) and `masked-psk` (pre-shared
keys); `ipsec_seed.sh start` reconfigures IPsec and brings lab_ipsec_a's IKE SA up.

`wireguard_seed.sh` makes the WireGuard lab: three instances (two enabled, over 127.0.0.1 with
TEST-NET-3 tunnel addresses and routes off, and a disabled one with a gateway) and four peers,
two of them each other's ends, sharing a PSK, so `wg0` and `wg1` shake hands. Its keys are made
once by the guest's `wg genkey`; the private keys and the PSK are kept in
`~/vm/opn-26.7/wireguard_lab.secrets` (0600) and masked in `testdata/xml/wireguard_lab.xml` as
`masked-key`, and the public keys are listed in `wireguard_lab.public`. The lab is OPNsense's
`<wireguard>` and the WireGuard interface group; `wireguard_seed.sh start` reconfigures
WireGuard and waits for both handshakes.

`unbound_seed.sh` makes the Unbound lab: Unbound with statistics on, four host overrides (one
with two aliases set through the host, one MX, one disabled, one wildcard), two forwards and a
DoT server on TEST-NET addresses, two ACLs, and two blocklist policies made of the lab's own
entries only (no predefined or remote list, which `blocklists.py` would download), plus a
disabled OpenDNS account. Its one secret, the OpenDNS password, is listed in
`~/vm/opn-26.7/unbound_lab.secrets` (0600) and masked in `testdata/xml/unbound_lab.xml` as
`masked-password`. `unbound_seed.sh start` reconfigures Unbound, applies the blocklists,
restarts Unbound so it loads them, and asks it only names it answers itself.

`dhcp_seed.sh` makes the DHCP lab on the spare devices, never vtnet0: vtnet1 assigned as opt1
(192.0.2.1/24, 2001:db8:1::1/64) and vtnet2 as opt2 (198.51.100.1/24), each on an isolated
user-mode network. On them Kea DHCPv4 and DHCPv6 (subnets, reservations, options, a PD pool,
an HA peer, the Control Agent), a DHCP relay and Router Advertisements; every address a
service talks to is on one of the two networks. `start` brings them up, and `leases` adds the
lab's leases to the running Kea through its control sockets (`dhcp_leases.py`). A subnet's
TSIG secret is random, kept in `~/vm/opn-26.7/dhcp_lab.secrets` (0600) and recorded as
`bWFza2VkLXRzaWc=` (base64 of `masked-tsig`, so the field still validates), here and by
`http.sh`.

`fields.php` builds a one-off model class for each case, so OPNsense's own `BaseModel`
creates, configures and loads every field. A case may also replace whole root sections
(`document`) for the fields that list interfaces, certificates or VIPs, and add further
one-off models (`models`) for relations between models; the config is
changed in memory only. Each case runs in its own PHP process, because field classes cache
their option lists in static properties. Generated
uuids and `uniqid()` values are replaced by `<uuid>` and `<uniqid>`.

`validate.php` works the same way, applying each of a case's `setNodes()` inputs in turn; its
cases use fixed uuids, so nothing is replaced. `validate_cases.py` writes those cases, with
the constraint definitions the core models use.

Four recorders write the API crate's own fixtures, each from the throwaway:
`log_configd.sh` (configd's answers to the log page's boot-log events, recorded in the boot
of the `log_` HTTP cases), `trust_parsed.sh` (what the Trust helper parses from every
certificate and request the `trust_` recordings hold; the port helpers installed first) and
`snapshots.php` (Core's SnapshotsController over stand-in `zfs snapshot` answers, as
`php snapshots.php cases.json`) and `diagnostics.sh` (Core's ServiceController and the
Diagnostics Activity, System and routes controllers, from `testdata/diagnostics/cases.json`,
into `golden.json`, with configd's read-only answers into `configd.json`; nothing that
changes the box is sent to configd).

The HTTP recordings need, besides their box state (`recipes.txt`): the authentication lab
(`sh tools/lab/lab.sh start`) for the LDAP and RADIUS cases, and for the RADIUS ones a
throwaway started with `SCRATCH_NET=open` (the restricted box reaches the host's LDAP only:
RADIUS is UDP, which its forward can't carry), with Stephen's OK; `history_seed.sh` before
`history_`; `record.sh configd` and `models` in the same boot as `tunables_` (a sysctl the
box randomises per boot); and a fresh web GUI (`configctl webgui restart`) before the API key
cases (upstream-php-bugs #73).

Recorded on OPNsense 26.7.11 (PHP 8.5.13_1). ferrowall never runs these scripts; they exist so
anyone can re-record the golden files and see where they came from.
