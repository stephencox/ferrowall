# What the port installs beside ferrowall

ferrowall runs only programs OPNsense itself ships: configd actions, `pluginctl`, the `rc.*`
scripts and `run_migrations.php`. Where a save in the stock GUI calls a PHP function that has
none of these as an entry point, and the function is too much to port, the port installs one
small helper that calls OPNsense's own function and nothing else. Every such case is listed
here, with what would let it go.

## `ferrowall-configure.php`

Installed as `/usr/local/ferrowall/libexec/ferrowall-configure.php`, with the configd action
`ferrowall configure <step>` (`port/files/actions_ferrowall.conf`). ferrowall reaches it only
through configd. It takes one step name and refuses any other.

| Step | Calls (`system.inc`) | Needed by |
|------|----------------------|-----------|
| `timezone` | `system_timezone_configure()` | System: Settings: General |
| `hostname` | `system_hostname_configure()` | System: Settings: General |
| `login` | `system_login_configure()` | System: Settings: Administration |
| `kernel` | `system_kernel_configure()` | System: Settings: Miscellaneous |
| `powerd` | `system_powerd_configure()` | System: Settings: Miscellaneous |

The only stock entry point that runs these is `rc.reload_all`, which also reconfigures every
interface, routing and the filter: far more than changing the time zone should.

`port/test/configure.sh` checks the helper on the throwaway VM: valid PHP, an unknown step
refused, and a real step run through configd.

### What would retire it

configd actions in core for the five functions. A request to the OPNsense maintainers could
read:

> The legacy settings pages (`system_general.php`, `system_advanced_admin.php`,
> `system_advanced_misc.php`) apply their changes by calling `system_timezone_configure()`,
> `system_hostname_configure()`, `system_login_configure()`, `system_kernel_configure()` and
> `system_powerd_configure()` in-process. Would you accept configd actions for these
> (`system timezone`, `system hostname`, `system login`, `system kernel`, `system powerd`,
> or under existing names you prefer), so that other front ends and scripts can apply the
> same settings without `rc.reload_all`?

Whether and when to file it is Stephen's call.

## `ferrowall-crash.php`

Installed as `/usr/local/ferrowall/libexec/ferrowall-crash.php`, with the configd action
`ferrowall crash <step>`. System: Firmware: Reporter (`crash_reporter.php`) runs programs
for its header and sends a report with its own code; 26.7 has no configd action for either,
and the page's two functions live in the page itself, so no library function can be called.
The helper carries the page's code unchanged (with its copyright notices) for the parts
that run programs; ferrowall reads, writes and deletes the crash files itself.

| Step | Runs (from `crash_reporter.php`) |
|------|----------------------------------|
| `info` | `pkg-static info -g "os-*"`, `openssl version`, `python3 -V`, and `PHP_VERSION`, printed as JSON for the header |
| `upload` | the last megabyte of PHP's error log and the boot messages copied in, `gzip /var/crash/*`, `upload_crash_report()` to crash.opnsense.org, every file deleted |

`port/test/configure.sh` checks `info` on the throwaway VM, and that an unknown step is
refused. It never runs `upload`, which sends to the OPNsense project's server.

### What would retire it

The page's `has_crash_report()` and `upload_crash_report()` moved to an include, with a
configd action for the header's program output and one for the upload (`system crash
info`, `system crash upload`, or names the maintainers prefer). Whether and when to ask is
Stephen's call.

## `ferrowall-backup.php`

Installed as `/usr/local/ferrowall/libexec/ferrowall-backup.php`, with the configd action
`ferrowall backup <step> <input>`, run the way the Trust helper is (its input a 0600 JSON
file in a 0700 directory, removed after the call: a provider's settings may hold a
password). System: Configuration: Backups (`www/diag_backup.php`) needs OPNsense code that
26.7 offers no configd action for:

| Step | Calls |
|------|-------|
| `providers` | `BackupFactory::listProviders()`: each provider's name and configuration fields (plugins provide them; a core box has none) |
| `setup` | the page's "Setup/Test": `setConfiguration()`, `backup()` when the provider is enabled, then `system_cron_configure()` |
| `rrd_export` | `rrd_export()`: the `<rrddata>` a download appends (rrdtool's dumps, deflated) |
| `rrd_import` | `rrd_import()`: the RRD files back from a restored config's `<rrddata>` |
| `mismatch` | `is_interface_mismatch(false)`: whether a restored config names devices this system lacks |

The encryption (`OPNsense\Backup\Base::encrypt()` and `decrypt()`, which run `openssl enc`)
is ported to Rust: it is computation. `convert_config()` after a restore is OPNsense's own
programs (`pluginctl -M`, `pluginctl -i`, `firmware/register.php sync`), and the restore
areas come from `pluginctl -X`; ferrowall runs those directly. `port/test/configure.sh`
checks that an unknown step is refused and runs `providers`, `rrd_export` and `mismatch`
through configd; `rrd_import` is checked by a full restore of a download with RRD data.

### What would retire it

configd actions for the RRD export and import (`system rrd export`, `system rrd import
<file>`), one listing and one testing the backup providers (input from a file or stdin), and
one answering the interface check.

## `ferrowall-trust.php`

Installed as `/usr/local/ferrowall/libexec/ferrowall-trust.php`, with the configd action
`ferrowall trust <step> <input>`. System: Trust makes keys, signs certificates and exports
PKCS#12 through PHP's openssl extension in `OPNsense\Trust\Store`; 26.7 has no configd
action for any of it. Each step calls the `Store` function of the same purpose and prints
its answer as JSON. Its input (subjects, keys, signing requests, passphrases) is a JSON
file ferrowall writes 0600 in a 0700 directory (`/var/lib/ferrowall/trust`) and removes
after the call, whatever its outcome, so no key or passphrase is ever an argument configd
sees or logs.

| Step | Calls |
|------|-------|
| `create` | `Store::createCert()`: a new key and a certificate (self-signed, signed by a CA, or a signing request), and the issuing CA's serial after signing |
| `sign` | `Store::signCert()`: a signing request signed by a CA, and its serial |
| `reissue` | `Store::reIssueCert()`: a certificate made again from its key, and the CA's serial |
| `verify` | `Store::verify()` |
| `parse` | `Store::parseX509()` with `openssl_x509_parse()`'s raw subject and issuer, `Store::parseCSR()`, and whether each private key reads (`openssl_pkey_get_private()`) |
| `dump` | `Store::dumpX509()`, `dumpCSR()` or `dumpCRL()` |
| `pkcs12` | `Store::getPKCS12()`, the export base64 |

`Store` reads a signing CA from the config on disk and counts its serial up in its own copy
of the config; the helper answers that serial and ferrowall saves it. `port/test/configure.sh`
runs every step through configd on the throwaway VM with a lab CA it adds for the check and
removes after (`port/test/trust-check.php`), and checks that an unknown step is refused.

### What would retire it

`Store`'s functions behind configd actions (`system trust create`, `system trust sign`, …,
or names the maintainers prefer) that read their input from a file or stdin, so a key never
needs a PHP process of the GUI. Whether and when to ask is Stephen's call.

## `ferrowall-interfaces.php`

Installed as `/usr/local/ferrowall/libexec/ferrowall-interfaces.php`, with the configd action
`ferrowall interfaces <step> [<arg> …]`. The Interfaces menu's legacy pages do part of their
work in-process with `interfaces.inc` functions that 26.7 has no configd action for. The
helper runs those, one step at a time, and nothing else; Apply is `interfaces.php`'s own
block, with its copyright notices.

| Step | Calls | Needed by |
|------|-------|-----------|
| `apply` | `/tmp/.interfaces.apply` unserialized; `interface_reset()` and `interface_configure()` for each interface in it, `system_routing_configure()` for them, `filter_configure()`, `webgui restart 3`; then `clear_subsystem_dirty('interfaces')` and the file removed | `interfaces.php`'s Apply |
| `ppps <interface>` | `interface_ppps_configure()` | `interfaces_ppps_edit.php`, for each assigned interface on the saved link |
| `clone <device> <parent> <mode>` | `_interfaces_wlan_clone()`, answering the device or nothing | `interfaces_wireless_edit.php`; `interfaces.php`'s mode test |
| `destroy <device>` | `legacy_interface_destroy()`, refused unless the config names the device as a wireless clone (or it is that name with `_`, the mode test's clone) | `interfaces_wireless.php`'s delete, the edit page's parent change, the mode test |
| `list <device> caps\|chan\|txpower\|scan\|sta` | the pages' `ifconfig … list` lines, raw | `interfaces.php`'s wireless settings, `status_wireless.php` |
| `scan <device>` | `ifconfig <device> scan` | `status_wireless.php`'s Rescan |

What the pages compute from that output (the modes and channels, the scan and station
tables) is ported to Rust. The rest of their work reads or writes only `$config`, and is
ported too (`crates/ferrowall-model/src/interfaces_inc.rs`). ferrowall writes the files the
stock pages share as they write them: `/tmp/.interfaces.apply` with PHP's `serialize()`, but
mode 0600, where 26.7's `file_safe()` leaves it 0644 while it holds the PPP passwords; and
`/tmp/interfaces.dirty`. A save in either GUI can be applied in the other.

`port/test/configure.sh` checks on the throwaway VM, on a wtap(4) radio
(`tools/goldens/interfaces_seed.sh wireless`):
- an unknown step or list is refused, and so is `destroy vtnet0` (LAN stays up);
- `list` answers the radio's capabilities and channels;
- `clone` makes an ad-hoc clone and answers nothing for a mode wtap lacks.

### What would retire it

configd actions for Apply (`interface apply legacy`, reading the same file), a PPP link's
reconfigure (`interface ppp configure <interface>`) and the wireless clone work (`interface
wireless clone|destroy|list|scan …`), or names the maintainers prefer. Whether and when to ask
is Stephen's call.

## `ferrowall-openvpn.php`

Installed as `/usr/local/ferrowall/libexec/ferrowall-openvpn.php`, with the configd action
`ferrowall openvpn <step> <path>`. Client Export's download builds the client's file with
OpenSSL and the export providers (`OPNsense\OpenVPN\ExportFactory`: a plain `.ovpn`, a zip
with its PKCS#12, a Viscosity bundle), which have no configd action. ferrowall assembles
`downloadAction()`'s config itself (the instance, the presets, stored as PHP stores them);
the helper runs only `Store::getCertificate()` and the provider. Its input is a JSON file
written 0600 in a 0700 directory and removed on every path, as the Trust helper's is, so the
client's private key and the PKCS#12 password are never a configd argument (configd logs an
action's first parameter only: the step). `certificates` answers stored private keys, so the
action is `allowed_groups:wheel`: configd's socket is open to every local account, and only
wheel (ferrowall runs as root) may run it.

| Step | Calls | Needed by |
|------|-------|-----------|
| `certificates` | `Store::getCertificate()` of the instance's certificate (is it a server's, its name, subject and CA chain) and of the chosen one (its CN, certificate and key, or `false` without a subject CN) | `download`, before the presets are stored, so a missing client certificate is PHP's UserException first |
| `export` | `ExportFactory::getProvider($template)` given the config: the file's name, type and content (base64), `{}` without such a provider, or the provider's UserException | `download` |

`port/test/configure.sh` checks on the throwaway VM: an unknown step and input that isn't JSON
are refused, and `nobody` gets no answer; with the OpenVPN lab (`tools/goldens/openvpn_seed.sh lab`,
`port/test/openvpn-check.php`), both certificates of a server and user, unknown ones (`false`)
and none asked (`null`), each provider's file (the plain file's remote and inline keys, the
zip and the gzip'd tar), and an unknown provider.

### What would retire it

A configd action for a client export by server and certificate, taking its presets and
password from a file; or the providers moved into a script configd runs. Whether and when to
ask is Stephen's call.

## `ferrowall-ipsec.php`

Installed as `/usr/local/ferrowall/libexec/ferrowall-ipsec.php`, with the configd action
`ferrowall ipsec <step> <path>`. IPsec's key pairs are parsed and made with PHP's OpenSSL:
`IPsec::performValidation()` parses each changed pair (the key's type and size, the SHA1
fingerprint of its public key, OpenSSL's own error text in its messages) and
`genKeyPairAction()` makes RSA and EC keys. ferrowall would otherwise need crypto crates and
OpenSSL's messages word for word. The input is a JSON file written 0600 in a 0700 directory
and removed on every path, so a private key is never a configd argument; `generate` answers
one, so the action is `allowed_groups:wheel`.

| Step | Calls | Needed by |
|------|-------|-----------|
| `key` | `IPsec::parseCryptographicKey()` of each of a list of keys, in order in one process from an emptied OpenSSL error queue (PHP's message is the oldest queued error): `size` and `fingerprint`, or `message`, the text it throws | the IPsec model's validation (and the `keySize` and `keyFingerprint` it stores), for each changed key pair |
| `generate` | `genKeyPairAction()`'s OpenSSL for a type and size ferrowall has checked: `pubkey`, `privkey`, `status` | `key_pairs/gen_key_pair` |

`port/test/configure.sh` checks on the throwaway VM: an unknown step, input that isn't JSON
and an unknown key type are refused, and `nobody` gets no answer; an RSA and two EC pairs it
generates parse back with their size and one fingerprint per pair, and a broken key answers
PHP's message.

### What would retire it

configd actions to parse a key and to make a key pair, taking the key from a file. Whether and
when to ask is Stephen's call.

## `ferrowall-opendns.php`

Installed as `/usr/local/ferrowall/libexec/ferrowall-opendns.php`, with the configd action
`ferrowall opendns register <path>`. Services: OpenDNS's Test/Update button calls
`opendns_register()` (plugins.inc.d/opendns.inc), which sends the posted username and
password to `updates.opendns.com` with curl and returns its answer; nothing in configd does
that. The input (username, password, network) is a JSON file written 0600 in a 0700
directory and removed on every path, so the password is never a configd argument or a log
line; the action is `allowed_groups:wheel`.

| Step | Calls | Needed by |
|------|-------|-----------|
| `register` | `opendns_register()` with the input's `username`, `password` and `host`: `result`, its answer (or `false`) | `services_opendns.php`'s Test/Update |

`port/test/configure.sh` only lints it and checks that configd refuses an unknown step:
`register` would reach OpenDNS with the lab's account, so it never runs on the throwaway. The
page's tests run it against a fake configd.

### What would retire it

A configd action for OpenDNS's update taking its credentials from a file, or the stock page's
Test reading the saved account. Whether and when to ask is Stephen's call.

## `ferrowall-vouchers.php`

Installed as `/usr/local/ferrowall/libexec/ferrowall-vouchers.php`, with the configd action
`ferrowall vouchers <op> <path>`. Services: Captive Portal: Vouchers works on the voucher
databases (`/conf/vouchers_<refid>.db`, SQLite, passwords stored as `$6$` hashes) through
`AuthenticationFactory` and its Voucher provider; the portal itself reads those databases, so
they stay PHP's, and no configd action reaches them. The input (provider, group, counts, a
username) is a JSON file written 0600 in a 0700 directory and removed on every path. Generated
passwords exist only in the `generate` answer, which ferrowall passes to the browser: never
an argument, a log line or a file. The action is `allowed_groups:wheel`.

| Step | Calls | Needed by |
|------|-------|-----------|
| `providers` | `listServers()`, the voucher servers' names | `voucher/list_providers` |
| `groups` | `listVoucherGroups()` | `voucher/list_voucher_groups` |
| `vouchers` | `listVouchers($group)` | `voucher/list_vouchers` |
| `drop` | `dropVoucherGroup($group)` | `voucher/drop_voucher_group` |
| `expired` | `dropExpired($group)`: how many | `voucher/drop_expired_vouchers` |
| `generate` | `generateVouchers($group, $count, $validity, $expirytime)` | `voucher/generate_vouchers` |
| `expire` | `expireVoucher($username)` | `voucher/expire_voucher` |

Each answers `{"provider": true, "result": …}`, or `{"provider": false}` when the provider isn't
a voucher server (the controller's `$auth == null || !method_exists()`). The controller's own checks (the POST, the counts, the
group's `&` and `#`) stay in ferrowall. `port/test/configure.sh` lints it, lists the voucher
servers and checks configd refuses an unknown step; the portal recordings exercise the rest.

### What would retire it

configd actions for the voucher database's operations, taking their input from a file.
Whether and when to ask is Stephen's call.

## What ferrowall reads directly

System: Settings: Miscellaneous offers the crypto and thermal modules this system has,
which the stock page finds with `file_exists("/boot/kernel/<name>.ko")`. ferrowall checks
the same files itself: reading a file runs no program, so it needs no configd action or
helper step.

System: Firmware: Status reads the product's id and version from the core's version file
(`/usr/local/opnsense/version/core`), as `opnsense-version -nv` does; the Reporter reads the
product's name, version, hash and architecture from the same file, as `product` does.

Interfaces: an interface's DHCP and DHCPv6 "Configuration Override" checks that the posted
file exists, as `file_exists()` does on the stock page. This is the one path ferrowall takes
from a request: it is only tested for existence, never opened, and both pages put it behind
`page-interfaces`, while saving an override at all needs `page-all` (the page reports both
errors, and so does ferrowall).

Firewall: an alias's type list offers the static aliases (`bogons`, `virusprot` and the
others) that OPNsense keeps as JSON in the Firewall model's `static_aliases/*.json`; ferrowall
reads those files, merged in their order as `array_merge()` merges them, as the Alias model
does. The GeoIP alias editor lists the countries by region from the contrib time zone files
(`iana/tzdata-iso3166.tab` and `iana/tzdata-zone.tab`), as `listCountriesAction()` reads them.

## What the package installs

The port (`port/`, laid out as `www/ferrowall`) installs:

| Path (under `/usr/local`) | What |
|---|---|
| `ferrowall/bin/ferrowall` | the server |
| `ferrowall/ui/` | the built UI |
| `ferrowall/libexec/ferrowall-*.php` | the helpers below |
| `etc/rc.d/ferrowall` | the rc script: `ferrowall_enable` (NO), `ferrowall_listen` (`0.0.0.0:8443`), `ferrowall_args` |
| `opnsense/service/conf/actions.d/actions_ferrowall.conf` | configd's `ferrowall start\|stop\|restart\|status` and the helpers' actions |

None of these lies under the trees the update guard tracks (a test reads `pkg-plist`).
Installing restarts configd so it knows the actions; removing stops a running ferrowall and
restarts configd; an upgrade or a reinstall restarts ferrowall if it was running (pkg's `PKG_UPGRADE`
marks an upgrade, so removing it and installing it again later leaves it stopped). The sessions directory,
`/var/db/ferrowall`, is made at start and left on removal.
