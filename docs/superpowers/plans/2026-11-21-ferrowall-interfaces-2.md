# ferrowall Interfaces, part 2: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Interfaces menu's legacy pages work in ferrowall as in the stock GUI, with the
same input errors and the same writes to `config.xml`:
- `interfaces.php`: each assigned interface ([LAN], [WAN], [OPTn]), its save and its Apply;
- Point-to-Point: `interfaces_ppps.php` and `interfaces_ppps_edit.php`;
- Wireless: `interfaces_wireless.php`, `interfaces_wireless_edit.php` and
  `status_wireless.php`.

Then the area's parity run over all 29 Interfaces pages.

**Architecture:** As System part 2 (`2026-11-20-ferrowall-system-2.md`) built the legacy
pages, which this plan extends:
- **Twins by path.**
  - `www/<page>.php` → `crates/ferrowall-api/src/www/<page>.rs`, a `legacy::Page`
    registered in `legacy.rs`.
  - `interfaces.php` is too big for one file: it's the directory module
    `www/interfaces/` (`mod.rs`, `ipv4.rs`, `ipv6.rs`, `wireless.rs`, `apply.rs`), still
    one module named after the page.
  - The UI is `ui/src/www/<page>.tsx`, and `ui/src/www/interfaces/` for that page's
    sections, each registered in `ui/src/pages.ts`.
- **Config-only library code is ported** to `crates/ferrowall-model/src/interfaces_inc.rs`,
  the twin of the `interfaces.inc` and `util.inc` functions these pages call that only
  read or change `$config`. `routing.rs`'s private `real_interface` moves there as
  `get_real_interface`.
- **Everything that runs a program goes through configd.**
  - OPNsense's own actions, where it has one: `interface list ifconfig` (for
    `legacy_interface_details()`, `get_interface_list()` and `does_interface_exist()`), and
    `system sysctl values net.wlan.devices` and `system sysctl values dev.u3g` (for
    `legacy_interface_listget('wlan')` and `serial_devices()`).
  - The rest goes through a fifth port helper, `ferrowall-interfaces.php` (Task 1), named
    in `PORT.md`.
- **State files the stock GUI shares** are written with the same name and format, because
  the stock page and the helper read them:
  - `/tmp/.interfaces.apply`, PHP `serialize()`d, read with `unserialize()`;
  - `/tmp/interfaces.dirty`, `mark_subsystem_dirty('interfaces')`;
  - `/tmp/<device>_oldmac`, written by `_interfaces_wlan_clone()` in the helper.

  A save in ferrowall can be applied in the stock GUI, and the other way round.
- **PHP behaviour kept as it is** (ported faithfully, each an upstream candidate once it's
  confirmed on the throwaway):
  - `interfaces_ppps.php`'s `ppp_inuse()` tests `!is_array($config['ppps']['ppp'])` after
    `config_read_array()` made it an array, so it never finds a use. An assigned PPP link
    can be deleted.
  - `interfaces.php`'s Apply with nothing pending adds to `$intput_errors` (sic), so
    "You have already applied your settings!" never shows.
  - `/tmp/.interfaces.apply` is written 0644 by `file_safe()` though it carries the PPP
    list with its passwords. ferrowall writes it 0600: the stock GUI and the helper run as
    root and still read it. This is the one deliberate difference.

**Tech Stack:** As the System plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 6
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`, part 2 of 2. Part 1
(`2026-11-21-ferrowall-interfaces-1.md`, branch `rebuild` at 60ea8fc) did the 23 MVC pages.

## Global Constraints

- **Everything in the System plans' and part 1's Global Constraints applies:**
  - no `unsafe`, `#[allow]`, `#[expect]`, `eslint-disable` or `ts-ignore`;
  - the commit author and trailer, pushes as `stephencox`;
  - the reference VM is not written to, and recordings are made only on the throwaway;
  - the PHP is the authority, never made-up data, and live answers only in testdata;
  - each page is compared with the stock GUI before its commit.
- **No downloads.**
- **The throwaway's network, as part 1:**
  - `vtnet0` is LAN and carries SSH and the GUI. It's never relinked, deleted or applied.
  - A LAN save may be recorded, since `legacy.sh` puts the config back, but never with Apply.
  - Apply runs only on interfaces of `vtnet1`, `vtnet2` or the wtap clone.
  - Run `scratch.sh reset` after every session that applied anything or loaded `wtap`.
- **Wireless on the throwaway.**
  - The seed's `wireless` mode (Task 1) loads `wtap.ko`. It then makes the radio `wtap0`
    with the `WTAPIOCTLCRT` ioctl (`0x80045701`) on `/dev/wtapctl`, from the guest's
    `python3`, since 26.7 ships no wtap tool.
  - wtap supports ad-hoc mode only. Station and hostap clones fail, which records the
    pages' failure paths.
  - A scan finds no peers.
- **Secrets never leave the config.** PPP passwords, WPA passphrases, RADIUS shared secrets
  and WEP keys are never configd parameters, never logged and never in a step's name.
- **User input reaches configd only as parameters**, through `configdp`'s quoting. The
  helper's `destroy` acts only on a device the config names as a wireless clone.

## Review Focus

1. **Several saves before one Apply, and the stock GUI in between.**
   - Two saves of the same interface keep the first one's running config in
     `/tmp/.interfaces.apply`, as PHP does, so Apply resets from what is really running.
   - A file ferrowall writes is read by PHP's `unserialize()`, and the other way round.
   - Pinned in Task 1 (`the_pending_apply_file_round_trips_with_php`) and Task 4
     (`a_second_save_before_apply_keeps_the_running_config`).
2. **A request naming something that isn't there.** Examples: `?if=../x`, an unassigned
   `if`, a PPP or clone `id` past the end, an empty id.
   - A GET does what PHP does: `interfaces.php` redirects to `/ui/interfaces/assignment`,
     and the edit pages open as new.
   - A POST writes nothing PHP wouldn't. If the recording shows PHP writing an interface
     with an empty name, ferrowall refuses instead, and the ruling is ledgered.
   - Pinned in Task 4 (`an_unknown_interface_is_redirected_and_never_written`), Task 2
     (`an_unknown_clone_id_edits_a_new_clone`) and Task 3 (`an_unknown_ppp_id_edits_a_new_link`).
3. **Secrets on the way to the backend.** After a save and Apply with a PPP password, a
   WPA passphrase and a RADIUS secret:
   - none of them is in the fake configd's log, nor in an answer the page didn't already
     give;
   - `/tmp/.interfaces.apply` is mode 0600.

   Pinned in Task 3 (`a_ppp_password_never_reaches_configd`) and Task 7
   (`wireless_secrets_never_reach_configd`).
4. **Shell characters in device names and modes** that reach the helper (a posted wireless
   parent `wtap0;id`, a mode `adhoc $(id)`). Each arrives as one quoted parameter, and
   `destroy` refuses a name that isn't a configured clone, `vtnet0` included. Pinned in
   Task 1 (`configure.sh`: `destroy vtnet0` refused) and Task 2
   (`a_parent_with_shell_characters_reaches_configd_as_one_parameter`).
5. **An Apply whose backend step fails** (configd down, or the helper missing):
   - the save stays saved;
   - the failure is reported as the other legacy pages report one;
   - `/tmp/.interfaces.apply` and `/tmp/interfaces.dirty` are left, so Apply can be tried
     again.

   Pinned in Task 4: `a_failed_apply_keeps_the_pending_changes`.

---

### Task 1: The interfaces helper, the library functions, and the lab

**Files:**
- Create `port/files/ferrowall-interfaces.php`, with the configd action
  `ferrowall interfaces <step> [<arg> …]` added to `port/files/actions_ferrowall.conf`
  (`parameters:%s %s %s %s`). It takes one step and refuses any other.

  | Step | Calls |
  |------|-------|
  | `apply` | `interfaces.php`'s Apply block unchanged: `/tmp/.interfaces.apply` unserialized, `interface_reset()` and `interface_configure(false, $if, true)` for each, `system_routing_configure(false, $ifs)`, `filter_configure()`, `configd_run('webgui restart 3', true)`, then `clear_subsystem_dirty('interfaces')` and the file removed |
  | `ppps <interface>` | `interface_ppps_configure($interface)` |
  | `clone <device> <parent> <mode>` | `_interfaces_wlan_clone($device, ['if' => $parent, 'mode' => $mode])`, printing the device or nothing |
  | `destroy <device>` | `legacy_interface_destroy($device)`, only for a configured clone's `cloneif` or that name with `_` appended (`interfaces.php`'s mode test) |
  | `list <device> <caps\|chan\|txpower\|scan\|sta>` | `ifconfig` as the pages run it (`list caps`, `-v … list chan`, `list txpower`, `list scan`, `list sta`), raw output |
  | `scan <device>` | `ifconfig <device> scan` |

  The output parsing stays in Rust: it is computation.
- Modify:
  - `PORT.md`: the helper's section, in the existing sections' form, and what would retire
    it;
  - `port/test/configure.sh`: unknown step refused, `destroy vtnet0` refused, `list` and
    `clone` run through configd on the seeded wtap radio.
- Create `crates/ferrowall-model/src/interfaces_inc.rs`. Each function is a twin of the PHP
  function of the same name, and each takes the `Document`:
  - `get_real_interface(doc, interface, family) -> String`;
  - `get_real_interfaces(doc, interface) -> Vec<String>`, for `'both'`;
  - `interface_get_wireless_base(device) -> String`;
  - `legacy_config_get_interfaces(doc, virtual_: Option<bool>) -> Map<String, Value>`;
  - `interface_ppps_capable(doc, interface) -> bool`;
  - `interface_dhcpv6_id(doc, interface) -> u32`;
  - `link_interface_to_track6(doc, interface) -> Map<String, Value>`;
  - `is_ipaddr_configured(doc, address, ignore_if) -> bool`;
  - `interface_parent_devices(doc, device) -> Vec<String>`;
  - `get_configured_interface_with_descr(doc) -> Map<String, Value>`;
  - `convert_friendly_interface_to_friendly_descr(doc, name) -> String`;
  - `interface_sync_wireless_clones(doc, ifcfg: &mut Map<String, Value>, sync_changes)`.

  `routing.rs` calls `get_real_interface` in place of its own.
- Modify:
  - `crates/ferrowall-model/src/php.rs`: `serialize(&Value) -> String` and
    `unserialize(&str) -> Option<Value>`, PHP's format for null, bool, int, string and
    arrays (keys int or string);
  - `crates/ferrowall-api/src/www/legacy_util.rs`: `is_subsystem_dirty(tmp, name)`,
    `mark_subsystem_dirty` and `clear_subsystem_dirty` (`util.inc`), and
    `Step::interfaces(step, args)` in `legacy.rs` (`ferrowall interfaces …` through
    `configdp`).
- Create `tools/goldens/interfaces_inc.php`, a recorder in `interface_stats.php`'s form. On
  the throwaway it runs each function above over the lab config, with `interface list
  ifconfig`'s answer where one reads it, and `serialize()` over the round-trip cases below.
  The output goes to `crates/ferrowall-model/testdata/interfaces_inc.json`.
- Modify `tools/goldens/interfaces_seed.sh`. Its new `wireless` mode makes `wtap0` (see
  Global Constraints), then posts the stock pages' forms as `legacy.sh` does:
  - an ad-hoc clone `wtap0_wlan1`;
  - a PPPoE link on `vtnet2`, user `lab`, password `lab-ppp-secret`;
  - both assigned through the stock Assignments API.

  Their sections are copied into `testdata/xml/lab.in.xml`.
- Re-record: `record.sh models` and `record.sh configd`, with the radio present.

**Interfaces:**
- Produces, for Tasks 2-7:
  - the `interfaces_inc` functions above;
  - `php::serialize` and `php::unserialize`;
  - the dirty-marker functions;
  - `Step::interfaces(step: &'static str, args: &[&str]) -> Step`;
  - the lab's clone and PPPoE link.

- [ ] **Step 1: Write the failing tests:**
  - `interfaces_inc_matches_php`, in `crates/ferrowall-model/tests/interfaces_inc.rs`, one
    case per recorded call;
  - `the_pending_apply_file_round_trips_with_php` (Review Focus 1). PHP's recorded
    `serialize()` of the lab's `<interfaces>` and `<ppps>` arrays equals ferrowall's, and
    `unserialize()` gives back the same value. The cases include a nested `wireless`, an
    empty tag and an integer key;
  - `the_interfaces_step_quotes_each_argument` (Review Focus 4): `Step::interfaces("clone",
    &["wtap0_wlan1", "wtap0;id", "adhoc"])` is the event `ferrowall interfaces clone
    'wtap0_wlan1' 'wtap0;id' 'adhoc'`, as `configdp` quotes it.
- [ ] **Step 2: Run them.** Expected: fail ("unresolved import interfaces_inc").
- [ ] **Step 3: Implement**, the helper last.
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: On the throwaway:** install the helper as Task 7 of System part 2 did, then
  run `port/test/configure.sh`. Expected: `interfaces helper: ok`, with `destroy vtnet0`
  refused and `vtnet0` still up. Then `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "Interfaces: the interfaces helper, and interfaces.inc's
  config functions".

### Task 2: Wireless: Devices

**Files:**
- Create `crates/ferrowall-api/src/www/interfaces_wireless.rs`
  (`www/interfaces_wireless.php`): the clone list. Its delete:
  - refused with the page's message when `legacy_config_get_interfaces()` assigns the
    clone;
  - otherwise `Step::interfaces("destroy", [cloneif])` runs before the unset and
    `write_config()`, as PHP orders them.
- Create `crates/ferrowall-api/src/www/interfaces_wireless_edit.rs`
  (`www/interfaces_wireless_edit.php`). Its GET:
  - the parents are `system sysctl values net.wlan.devices`, split on spaces;
  - a new clone opens with mode `bss`.

  Its POST:
  - `do_input_validation` on `if` and `mode`;
  - the next free `<parent>_wlanN`;
  - the in-use and mode checks.

  Then, under the lock and still in validation as PHP has it:
  - `ferrowall interfaces clone <cloneif> <parent> <mode>`. An empty answer is the page's
    "Error creating interface with mode %s…" input error;
  - on success, a changed parent destroys the old clone;
  - the list is sorted with `strnatcmp`.
- Create `ui/src/www/interfaces_wireless.tsx` and `ui/src/www/interfaces_wireless_edit.tsx`,
  registered for their paths.
- Modify `tools/goldens/legacy.cases.json`, adding `wireless_` cases:
  - an ad-hoc clone added;
  - a bss clone, which wtap refuses;
  - an empty mode;
  - the assigned clone's parent and mode changed;
  - an unassigned clone deleted, and the assigned one refused.
- Test: `crates/ferrowall-api/tests/http/interfaces_wireless.rs`, and a UI test.

**Interfaces:**
- Consumes: Task 1's `legacy_config_get_interfaces`, `Step::interfaces` and the lab's clone.
- Produces: `www::interfaces_wireless_edit::WLAN_MODES`, the page's
  `bss`/`adhoc`/`hostap` labels, for Task 7.

- [ ] **Step 1: Write the failing tests:**
  - `wireless_clone_saves_write_what_php_writes` and
    `wireless_clone_messages_are_phps_in_order`, against the recordings, in
    `system_general.rs`'s form. The fake configd answers `clone` with what the guest
    answered;
  - `an_assigned_clone_is_not_deleted_or_destroyed`. No `destroy` is in the configd log;
  - `an_unknown_clone_id_edits_a_new_clone` (Review Focus 2);
  - `a_parent_with_shell_characters_reaches_configd_as_one_parameter` (Review Focus 4);
  - in the UI, `the_wireless_pages_add_and_delete_a_clone`.
- [ ] **Step 2: Record** `sh tools/goldens/legacy.sh wireless_` on a seeded throwaway, then
  run the tests. Expected: fail (404 for `/ferrowall/www/interfaces_wireless_edit.php`).
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/interfaces_wireless.php` and `/interfaces_wireless_edit.php`
  (new, and `?id=0`), then `scratch.sh reset`. Expected: match.
- [ ] **Step 6: Commit.** Message: "Interfaces: Wireless devices, as interfaces_wireless.php
  and its edit page".

### Task 3: Point-to-Point: Devices

**Files:**
- Create `crates/ferrowall-api/src/www/interfaces_ppps.rs` (`www/interfaces_ppps.php`):
  - the list, with each link's ports through
    `convert_friendly_interface_to_friendly_descr`;
  - the delete, with `ppp_inuse()` as PHP has it (Architecture).
- Create `crates/ferrowall-api/src/www/interfaces_ppps_edit.rs`
  (`www/interfaces_ppps_edit.php`). Its GET:
  - the link's `$pconfig`, with `interfaces_ptpid_next()` for a new one;
  - `serial_devices()`: the `/dev/cua?[0-9]{,.[0-9]}` glob, read directly as `PORT.md`'s
    "What ferrowall reads directly" allows, merged with `system sysctl values dev.u3g`
    parsed as PHP parses `sysctl -qa dev.u3g`;
  - the port list from `interface list ifconfig` and the assigned interfaces;
  - no provider list: the page's script asks `getserviceproviders.php` for it.

  Its POST:
  - the page's validation per type (`ppp`, `pppoe`, `pptp`, `l2tp`), in its order;
  - the per-port arrays joined with commas;
  - then `write_config()`;
  - then `Step::interfaces("ppps", [ifname])` for each assigned interface whose `if` is
    the link's.
- Create `crates/ferrowall-api/src/www/getserviceproviders.rs`
  (`www/getserviceproviders.php`): the countries, providers and plans from the contrib
  `serviceproviders.xml` and the zone's `iso3166.tab`, read directly. The answer is the
  page's XML, with its `Content-type`.
- Create `ui/src/www/interfaces_ppps.tsx` and `ui/src/www/interfaces_ppps_edit.tsx`, the
  edit page's country, provider and plan selects filled as its script fills them.
- Modify `legacy.cases.json`, adding `ppps_` cases:
  - a PPPoE link added on `vtnet1`, and the seeded link's MTU changed (assigned, so `ppps`
    runs);
  - a PPTP link with a bad local IP;
  - a PPP link with no port;
  - the assigned link deleted. This records whether PHP really deletes it.
- Test: `crates/ferrowall-api/tests/http/interfaces_ppps.rs`, and a UI test.

**Interfaces:**
- Consumes: Task 1's library functions, `Step::interfaces` and the lab's PPPoE link.
- Produces: `www::interfaces_ppps_edit::ptp_types()`, for Task 5's type list.

- [ ] **Step 1: Write the failing tests:**
  - `ppp_saves_write_what_php_writes` and `ppp_messages_are_phps_in_order`;
  - `saving_an_assigned_link_reconfigures_its_interface`. The configd log has
    `ferrowall interfaces ppps 'opt2'`, and nothing for an unassigned link;
  - `a_ppp_password_never_reaches_configd` (Review Focus 3);
  - `an_unknown_ppp_id_edits_a_new_link` (Review Focus 2);
  - `service_providers_answer_as_php_does`, for no argument, a country, and a country with
    a provider, against `http.sh` recordings of the stock endpoint;
  - in the UI, `the_ppp_pages_add_and_edit_a_pppoe_link`.
- [ ] **Step 2: Record** `legacy.sh ppps_` and run the tests. Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/interfaces_ppps.php` and `/interfaces_ppps_edit.php` (new, and
  `?id=0`), then `scratch.sh reset`. Expected: match. Confirm on the throwaway that
  deleting the assigned link succeeds in the stock GUI. If it does, ledger it as an
  upstream candidate.
- [ ] **Step 6: Commit.** Message: "Interfaces: Point-to-Point devices, as interfaces_ppps.php
  and its edit page".

### Task 4: interfaces.php: the page, static addresses, and Apply

**Files:**
- Create `crates/ferrowall-api/src/www/interfaces/mod.rs` (`www/interfaces.php`).

  Its GET:
  - the redirect to `/ui/interfaces/assignment` for a missing or unknown `if`;
  - `$pconfig` built as lines 426-640 build it;
  - the type lists (`$types4` and `$types6`, by `interface_ppps_capable()` and the PPP
    type);
  - the gateway lists, and `supported_media` from `interface list ifconfig`;
  - whether Apply is pending (`is_subsystem_dirty`).

  Its POST:
  - the disable path;
  - the generic and static validation, lines 720-760 and 860-940: `none`, `staticv4` and
    `staticv6`, the description and its uniqueness, MTU, MSS, MAC (normalized as PHP
    normalizes it), the gateway checks, the DHCP-server conflicts;
  - `$new_config` for those;
  - then `Saved::Custom`: `write_config()`, then `/tmp/.interfaces.apply` merged as PHP
    merges it (written only when the interface has no entry, mode 0600), then
    `mark_subsystem_dirty('interfaces')`.
- Create `crates/ferrowall-api/src/www/interfaces/apply.rs`. The POST with `apply`, when
  dirty:
  - `Step::interfaces("apply", [])`;
  - a failed step is reported, and the files are left (Review Focus 5);
  - the redirect is PHP's, with `group` kept.
- Create `ui/src/www/interfaces.tsx`:
  - the page with its Basic and Generic sections and the static IPv4 and IPv6 sections;
  - the Apply banner (`base_apply_button`'s look, the page's own text);
  - the type selects showing their sections as the page's script shows them.

  Registered for `/interfaces.php`; the menu's `?if=` links already point there.
- Modify `legacy.cases.json`, adding `ifpage_` cases:
  - on `opt1` (`vtnet1`): static IPv4 set, a bad address, a duplicate description, a bad
    MTU, an upper-case and hyphenated MAC, disabled;
  - LAN saved unchanged, with no Apply;
  - an unknown `if` posted;
  - a sequence: two saves of `opt1`, then Apply. `legacy.sh` gains `before` page posts
    (`"page"` and `"set"`) beside its `before` API calls.
- Test: `crates/ferrowall-api/tests/http/interfaces_php.rs`, and
  `ui/src/www/interfaces.test.tsx`.

**Interfaces:**
- Consumes: Task 1's library, serialize and dirty functions, and `Step::interfaces`.
- Produces, for Tasks 5-7:
  - `www::interfaces::Form`, the page's `$pconfig` as a `Map<String, Value>`;
  - `www::interfaces::validate_type4` and `validate_type6`
    (`fn(&Visit, &str, &Form, &mut Vec<String>)`) and `store_type4` and `store_type6`
    (`fn(&Form, &mut Map<String, Value>)`), each a `match` that Tasks 5 and 6 extend with
    their types;
  - the UI's `InterfaceSection` props (`form`, `onChange`, `errors`), which Tasks 5-7's
    sections take.

- [ ] **Step 1: Write the failing tests:**
  - `interface_saves_write_what_php_writes` and `interface_messages_are_phps_in_order`;
  - `a_save_marks_the_interfaces_dirty_and_records_the_running_config`. The apply file
    unserializes to PHP's recorded value and is mode 0600, and `/tmp/interfaces.dirty`
    exists;
  - `a_second_save_before_apply_keeps_the_running_config` (Review Focus 1);
  - `apply_runs_the_helper_then_redirects` (the configd log has
    `ferrowall interfaces apply`);
  - `a_failed_apply_keeps_the_pending_changes` (Review Focus 5);
  - `an_unknown_interface_is_redirected_and_never_written` (Review Focus 2);
  - in the UI, `the_interface_page_saves_a_static_address_and_applies`.
- [ ] **Step 2: Record** `legacy.sh ifpage_` and run the tests. Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: On the throwaway, live:**
  1. Set `opt1` to `192.0.2.10/24` in ferrowall and Apply. Record `ifconfig vtnet1 inet`.
  2. `scratch.sh reset`.
  3. Do the same in the stock GUI.

  Expected: the same output. Then save in ferrowall and Apply in the stock GUI (Review
  Focus 1). Expected: applied, with no PHP warning in `/var/log/lighttpd`.
- [ ] **Step 6: Parity:** `/interfaces.php?if=lan` and `?if=opt1`, then `scratch.sh reset`.
  Expected: match.
- [ ] **Step 7: Commit.** Message: "Interfaces: interfaces.php, static addresses and Apply".

### Task 5: interfaces.php: DHCP and the PPP types

**Files:**
- Create `crates/ferrowall-api/src/www/interfaces/ipv4.rs`. `validate_type4` and
  `store_type4` gain:
  - `dhcp` with its advanced and override options. That covers `userIsAdmin()`, the
    override file's `file_exists()` (read directly), `dhcphostname`, `dhcprejectfrom`, the
    VLAN priority and the MTU honouring;
  - `ppp`, `pppoe`, `pptp` and `l2tp`, which store only `ipaddr`, with the page's link to
    the PPP edit page for the link's id.
- Create `ui/src/www/interfaces/ipv4.tsx`: the DHCP section (basic, advanced and
  config-file modes as the page toggles them) and the PPP sections' link.
- Modify `legacy.cases.json`, adding `ifpage_dhcp_` cases on `opt1`:
  - DHCP basic;
  - advanced, with every field;
  - an override path that doesn't exist;
  - a bad reject-from address;
  - as the `limited` user, refused as not admin.

  Also `ifpage_ppp_`: `opt2` (the seeded PPPoE link) saved as `pppoe`.

**Interfaces:**
- Consumes: Task 4's `Form`, `validate_type4`/`store_type4`, `InterfaceSection`, and Task 3's
  `ptp_types()`.

- [ ] **Step 1: Write the failing tests:**
  - the `ifpage_dhcp_` and `ifpage_ppp_` recordings through Task 4's two tests, which now
    count them;
  - `a_pppoe_interface_offers_pppoe_and_pppoev6_only`, the type lists for `opt2`;
  - in the UI, `the_dhcp_section_switches_between_basic_advanced_and_file`.
- [ ] **Step 2: Record and run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Live:** set `opt1` to DHCP in ferrowall and Apply. Expected: `vtnet1` takes
  QEMU's address (`10.0.2.15`), as with the stock Apply. Then `scratch.sh reset`.
- [ ] **Step 6: Parity:** `/interfaces.php?if=opt1` set to DHCP, and `?if=opt2`. Then
  `scratch.sh reset`. Expected: match.
- [ ] **Step 7: Commit.** Message: "Interfaces: interfaces.php, DHCP and the PPP types".

### Task 6: interfaces.php: IPv6

**Files:**
- Create `crates/ferrowall-api/src/www/interfaces/ipv6.rs`. `validate_type6` and
  `store_type6` gain:
  - `dhcp6` with its advanced options and the prefix-id and interface-id hex checks
    (`interface_dhcpv6_id`, `link_interface_to_track6`);
  - `linklocal`, `slaac`, `pppoev6`, `6rd` and `6to4`, with their one-per-system checks;
  - `track6` and `idassoc6` (`validate_track6_idassoc6`, `find_track6_idassoc6` and
    `store_track6_idassoc6`);
  - the `dhcpd6track6allowoverride` handling.
- Create `ui/src/www/interfaces/ipv6.tsx`, the section of each type.
- Modify `legacy.cases.json`, adding `ifpage_v6_` cases:
  - DHCPv6, basic and advanced;
  - a non-hex prefix id, and an id out of range;
  - SLAAC;
  - 6rd with a bad border relay;
  - 6to4 with IPv4 `none`;
  - a second 6to4;
  - track6 on `opt1` tracking `opt2`, and a clashing prefix id;
  - identity association.

**Interfaces:**
- Consumes: Task 4's `Form`, `validate_type6`/`store_type6`, `InterfaceSection`.

- [ ] **Step 1: Write the failing tests:**
  - the `ifpage_v6_` recordings through Task 4's two tests;
  - `a_track6_prefix_id_clash_is_refused_with_phps_message`;
  - in the UI, `each_ipv6_type_shows_its_section`.
- [ ] **Step 2: Record and run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/interfaces.php?if=opt1` as SLAAC and as track6, then
  `scratch.sh reset`. Expected: match.
- [ ] **Step 6: Commit.** Message: "Interfaces: interfaces.php, IPv6".

### Task 7: interfaces.php's wireless settings, and the wireless status

**Files:**
- Create `crates/ferrowall-api/src/www/interfaces/wireless.rs`. The GET for a wireless
  interface:
  - `interface_sync_wireless_clones($cfg, false)`;
  - `test_wireless_capability()`, `get_wireless_modes()` and `get_wireless_channel_info()`,
    each parsing `ferrowall interfaces list <device> caps|chan|txpower` with the page's
    regular expressions;
  - the regulatory domains from `/etc/regdomain.xml`, read directly and parsed as
    `parse_xml_regdomain()` does. The `/tmp/regdomain.cache` it writes is left to PHP: it
    is a cache.

  The POST:
  - the wireless validation (WEP key sizes, WPA, RADIUS, the channel);
  - the mode change's test clone, under the lock: `clone <device>_` then
    `destroy <device>_`, with the page's message when the clone fails;
  - `$new_config['wireless']`;
  - `persistcommonwireless`;
  - `interface_sync_wireless_clones($new_config, true)`.
- Create `crates/ferrowall-api/src/www/status_wireless.rs` (`www/status_wireless.php`):
  - the redirect to `/index.php` without `if`;
  - `rescanwifi` as `scan` then the redirect;
  - the scan and station tables, parsed from `list scan` and `list sta` with the page's
    expressions.
- Create `ui/src/www/interfaces/wireless.tsx` and `ui/src/www/status_wireless.tsx`.
- Modify `legacy.cases.json`, adding `ifpage_wifi_` cases on the clone's interface:
  - ad-hoc saved, with channel 1;
  - WPA with a passphrase and RADIUS;
  - a 6-character WEP key;
  - a mode change to hostap, which wtap refuses.
- Modify `http.sh`, adding `configd` cases for `ferrowall interfaces list wtap0_wlan1
  caps|chan|txpower|scan|sta`.
- Test: `interfaces_php.rs` (the wireless cases), `crates/ferrowall-api/tests/http/status_wireless.rs`,
  and UI tests.

**Interfaces:**
- Consumes: Task 1's helper steps and `interface_sync_wireless_clones`, Task 2's
  `WLAN_MODES`, and Task 4's `Form` and `InterfaceSection`.

- [ ] **Step 1: Write the failing tests:**
  - the `ifpage_wifi_` recordings through Task 4's two tests;
  - `the_wireless_lists_parse_as_php_parses_them`. The recorded `caps`, `chan` and
    `txpower` answers give the modes and channel table that the stock GUI drew, recorded
    by `interfaces_inc.php` over the same answers;
  - `a_refused_mode_change_keeps_the_mode_and_destroys_nothing`;
  - `wireless_secrets_never_reach_configd` (Review Focus 3);
  - `status_wireless_lists_what_ifconfig_lists`, and its redirects;
  - in the UI, `the_wireless_section_offers_the_radios_modes_and_channels`.
- [ ] **Step 2: Record and run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/interfaces.php?if=<the clone's interface>` and
  `/status_wireless.php?if=<it>`, then `scratch.sh reset`. Expected: match.
- [ ] **Step 6: Commit.** Message: "Interfaces: interfaces.php's wireless settings, and
  status_wireless.php".

### Task 8: The area's parity, and the record

**Files:**
- Modify:
  - `README.md` Status: Interfaces done, all 29 pages, with the next area named;
  - `tools/parity/sets/interfaces.json`: the legacy pages' GETs that need no seeded item.

- [ ] **Step 1: Run on a fresh throwaway**, after `scratch.sh reset` and both seeds
  (part 1's and Task 1's `wireless`):
  - `bin/parity.mjs` with `--only` for all 29 Interfaces pages, in one run, the legacy
    ones at each `pages.json` entry;
  - `bin/api.mjs --set sets/interfaces.json --verify-config <config copy>`;
  - `bin/menu.mjs` as root, `limited` and `deutsch`;
  - `bin/parity.mjs --self-check` over that run's signatures.

  Expected: every page and call matches, the config is unchanged, the menus match, and the
  self-check detects every change.
- [ ] **Step 2: Commit, push, and confirm CI's four jobs.** Message: "Parity: Interfaces, all
  29 pages matched on 26.7", with each run's summary. Then `scratch.sh reset`.
