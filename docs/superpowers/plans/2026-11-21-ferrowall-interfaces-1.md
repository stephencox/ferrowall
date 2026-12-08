# ferrowall Interfaces, part 1: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Interfaces menu's 23 MVC pages work in ferrowall as in the stock GUI, with the
same API answers and the same writes to `config.xml`. The pages:
- Assignments, Overview and Settings;
- Devices: Bridge, GIF, GRE, LAGG, Loopback, VLAN and VXLAN;
- Neighbors: Automatic Discovery, Static Assignments and the Discovery log;
- Virtual IPs: Settings and Status;
- Diagnostics: ARP Table, DNS Lookup, NDP Table, Netstat, Packet Capture, Ping, Port Probe
  and Trace Route.

Part 2 (written when this one is done) takes the legacy pages and the area's parity run:
- `interfaces.php` (each assigned interface, [LAN], [WAN] and [OPTn]);
- Point-to-Point (`interfaces_ppps.php` and its edit page);
- Wireless (`interfaces_wireless.php`, its edit page and `status_wireless.php`).

**Architecture:** As the System plans (`2026-11-18-ferrowall-system-1.md`, Architecture),
which this plan extends:
- **Twins by path.**
  - `Interfaces/Api/<Name>Controller.php` → `crates/ferrowall-api/src/interfaces/<name>.rs`
    (`VlanSettingsController` → `vlan_settings.rs`).
  - `Diagnostics/Api/<Name>Controller.php` → `src/diagnostics/<name>.rs`.
  - `Hostdiscovery/Api/*` → `src/hostdiscovery/`.
  - `views/OPNsense/Interface/<name>.volt` → `ui/src/views/interface/<name>.tsx`, and the
    Diagnostics and Hostdiscovery views likewise, each registered in `ui/src/pages.ts`.
- **Field types.**
  - `Interfaces/FieldTypes/*` live in `crates/ferrowall-model/src/fields/interfaces/`.
  - `Diagnostics/FieldTypes/InterfaceField` lives in `fields/diagnostics/`.
- **Every page here reaches the system through configd**, as its PHP does: no helper and no
  `pluginctl` call beyond configd's own actions. The state files the PHP keeps are written
  by ferrowall with the same name, format and mode, because OPNsense's scripts read them:
  - `/tmp/.interfaces.todo` (JSON, 0600, under `LOCK_EX`);
  - `/tmp/.gif.todo`, `/tmp/.gre.todo` and `/tmp/.lagg.todo` (a device per line, 0750);
  - `/tmp/.vlans.removed`;
  - `/tmp/delete_vip_<uuid>.todo`;
  - `/tmp/ping/<uuid>.json` and `/tmp/captures/<uuid>.json`.
- **NetworkInterface is not a plain model.**
  - Its `__construct` builds the items from the legacy `<interfaces>` section, merging the
    pending todo file.
  - Its `serializeToConfig` writes descriptions and locks back, records relinks and deletes
    as todos for Apply, and numbers new interfaces `optN`.
  - Both get hooks in `Model::load` and `Model::serialize_to_config`, beside InitialSetup's.

**Tech Stack:** As the System plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 6
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`, part 1 of 2. The spec leaves
"how to split large PHP areas (for example the interface pages)" to the builder; this split
puts the MVC pages first because each is small, and keeps `interfaces.php` for a plan of its
own.

## Global Constraints

- **Everything in the System plans' Global Constraints applies:**
  - no `unsafe`, `#[allow]`, `#[expect]`, `eslint-disable` or `ts-ignore`;
  - the commit author and trailer, pushes as `stephencox`;
  - the reference VM is not written to, and recordings are made only on the throwaway;
  - the PHP is the authority, never made-up data;
  - each page is compared with the stock GUI before its commit.
- **No downloads.** Nothing in this plan needs one.
- **The throwaway's network.**
  - The throwaway has one NIC, `vtnet0`, which is LAN and carries its SSH and GUI. Task 1
    gives it two spare NICs, `vtnet1` and `vtnet2`, on an isolated QEMU network
    (`-netdev user,restrict=on`).
  - VLANs, LAGGs, bridges, assignments and relinks are made only on `vtnet1` and `vtnet2`
    and the devices built on them. `vtnet0` is never relinked or deleted, and never used as
    a VLAN parent, LAGG member or bridge member.
  - After a session that applied interface changes, the CARP maintenance mode or a capture,
    run `scratch.sh reset`.
- **User input reaches configd only as parameters.** Hosts, ports, filters and job ids go
  through `configdp`'s escaping, never into a command string. Nothing builds a filesystem
  path from a request value.
- **Recorded live data only in tests.** Every live answer (ifconfig, ARP, NDP, netstat,
  CARP, hostwatch, a ping or capture job) appears only in testdata, recorded from configd on
  the throwaway by `http.sh` `configd` cases.

## Review Focus

1. **Deleting something in use.** This covers:
   - a VLAN that is assigned or carries a QinQ;
   - a LAGG, GIF, GRE or bridge in use;
   - a VIP alias left on a CARP VHID;
   - an interface in a group, bridge or tunnel, or locked.

   Each is refused with PHP's message, and neither `config.xml` nor a todo file changes.
   Pinned in Task 2 (`a_vlan_in_use_is_not_deleted_or_retagged`), Task 4
   (`an_interface_in_use_or_locked_is_not_deleted`) and Task 7
   (`a_carp_vip_with_aliases_is_not_deleted`).
2. **Assignment changes waiting for Apply.** A relink or delete is stored in
   `/tmp/.interfaces.todo`, and `config.xml` keeps the old device until Apply. If
   `interface apply` doesn't answer `OK`, neither the config nor the todo changes. Pinned in
   Task 4: `a_relink_waits_for_apply`, `a_failed_apply_changes_nothing`.
3. **Shell characters in what the diagnostics tools take.** For example `;`, `$(…)`,
   spaces and newlines in a host, port or capture filter. Each reaches configd as one
   escaped parameter, as `configdpRun` passes it, or is refused by the model with PHP's
   message. Pinned in Task 10:
   `a_host_with_shell_characters_reaches_configd_as_one_parameter`.
4. **A job id from the request** in Ping and Packet Capture (`../../conf/config.xml`, empty,
   unknown). It goes to configd only as a parameter. The download streams only the file
   configd names in its answer, so ferrowall never opens a path made from the id. Pinned in
   Task 11: `a_capture_download_streams_only_what_configd_names`.
5. **A configured device that's gone from the system**, such as a removed NIC or a VLAN
   whose parent is gone. Assignments and Overview still list it as PHP does, and saving
   another row neither drops nor rewrites it. Pinned in Task 4
   (`an_assigned_device_missing_from_the_system_still_lists`) and Task 5
   (`an_interface_missing_from_ifconfig_shows_as_php_shows_it`).

---

### Task 1: Interfaces field types and models, and the throwaway's spare NICs

**Files:**
- Create in `crates/ferrowall-model/src/fields/interfaces/`, each the twin of
  `Interfaces/FieldTypes/<Name>.php`:
  - `device_field.rs` (options from configd `interface list assign-opts`, timeout 20);
  - `link_address_field.rs`, `vlan_interface_field.rs`, `lagg_interface_field.rs`
    (the last two read `interface list ifconfig`);
  - `bridge_member_field.rs`, `neighbor_field.rs`, `if_desc_field.rs`, `duid_field.rs`;
  - `vip_field.rs`, `vip_interface_field.rs`, `vip_network_field.rs`.
- Create: `crates/ferrowall-model/src/fields/diagnostics/interface_field.rs`
  (`Diagnostics/FieldTypes/InterfaceField.php`).
- Modify:
  - `fields/mod.rs` (the `.\` names resolve for `OPNsense\Interfaces` and
    `OPNsense\Diagnostics`);
  - `model_rules.rs`, with the `performValidation()` of Bridge, Gif, Gre, Lagg, Vlan and
    Vip;
  - `tests/models.rs`: Bridge, Gif, Gre, Lagg, Neighbor, Settings, Vip, Vlan and
    `Diagnostics\PacketCapture` leave `UNPORTED`. NetworkInterface stays there until Task 4.
- Modify `~/vm/opn-26.7/scratch.sh`. Add two NICs to the QEMU line:
  `-netdev user,id=n1,restrict=on -device virtio-net-pci,netdev=n1`, and the same for `n2`.
- Create `tools/goldens/interfaces_seed.sh`. It makes one item of each kind through the
  stock GUI's own API on the throwaway:
  - a VLAN on `vtnet1` with tag 10, and a QinQ on that VLAN;
  - a LAGG of `vtnet2`, and a bridge of the VLAN;
  - a GIF and a GRE on LAN;
  - an IP alias and a CARP VIP on LAN;
  - a static ARP and a static NDP neighbor.

  Their sections are copied into `testdata/xml/lab.in.xml`, so the model goldens cover
  stored items. The items hold no secrets.
- Re-record: `record.sh models` and `record.sh configd`, with the spare NICs present.

**Interfaces:**
- Produces: the nine models above load, validate and save as PHP does, for Tasks 2-11.
- Produces: `fields::interfaces::DeviceField`'s options, which are what
  `interface list assign-opts` answers, for Task 4.

- [ ] **Step 1: Write the failing tests:**
  - `model_matches_php_for_every_loadable_core_model`, which now expects
    `59 - UNPORTED.len() - UNPORTED_RULES.len()` with the nine models loading;
  - each new type's cases in `tools/goldens/fields.php`, recorded, each with its test in
    `tests/fields.rs`'s list (`vlan_interface_field_matches_php`, and so on for the other
    eleven).
- [ ] **Step 2: Run them.** Expected: fail ("class OPNsense\Interfaces\FieldTypes\
  BridgeMemberField missing").
- [ ] **Step 3: Implement** each field from its PHP class, and each model's validation from
  its `performValidation()`.
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Check the throwaway.** `scratch.sh reset && scratch.sh start`, then
  `ifconfig -l` on the guest. Expected: `vtnet0 vtnet1 vtnet2 lo0 …`, with SSH and the GUI
  still on `vtnet0`.
- [ ] **Step 6: Commit.** Message: "Interfaces: the field types, so the device and VIP models
  load".

### Task 2: Devices: VLAN and LAGG

**Files:**
- Create: `crates/ferrowall-api/src/interfaces/{mod.rs, vlan_settings.rs, lagg_settings.rs}`.
  - VLAN:
    - `generateVlanIfName()`: a name given is kept; a stored `<if>_vlan<tag>` keeps its
      legacy name; otherwise `vlan0<N>`, or `qinq0<N>` on a VLAN parent;
    - `interfaceAssigned()` with its two messages for a change of tag or device;
    - the delete refusals (assigned, or used by a QinQ);
    - `/tmp/.vlans.removed`, and `interface vlan configure`.
  - LAGG: the stash in `/tmp/.lagg.todo`, the delete refusal ("Cannot delete LAGG.
    Currently in use by %s"), and `interface lagg configure`.
- Create: `ui/src/views/interface/{vlan,lagg}.tsx`, registered for `/ui/interfaces/vlan`
  and `/ui/interfaces/lagg`.
- Create: `tools/parity/sets/interfaces.json`, which grows with each task.
- Test: `tests/http/interfaces_vlan.rs`, `tests/http/interfaces_lagg.rs` and the UI tests.

**Interfaces:**
- Consumes: Task 1's Vlan and Lagg models.
- Produces: `interfaces::routes(api: &mut Endpoints)`, called from `lib.rs`'s `endpoints()`,
  which Tasks 3-7 add to.

- [ ] **Step 1: Write the failing tests:**
  - `the_vlan_controller_answers_like_php_in_sequence`, replaying the `http.sh
    interfaces_vlan_` recordings: add, a second add, set, search, del, reconfigure;
  - `a_new_vlan_is_named_as_php_names_it`:
    - two VLANs on `vtnet1` become `vlan01` and `vlan02`;
    - a VLAN on `vlan01` becomes `qinq01`;
    - a stored `vtnet1_vlan10` keeps its name when saved;
  - `a_vlan_in_use_is_not_deleted_or_retagged` (Review Focus 1). The answers and messages
    are PHP's recorded ones, and the config and `/tmp/.vlans.removed` are unchanged;
  - `the_lagg_controller_answers_like_php_in_sequence`;
  - `a_lagg_in_use_is_not_deleted`;
  - `each_save_stashes_the_device_for_reconfigure`. `/tmp/.lagg.todo` holds one device per
    line with mode 0750, as `stashUpdate()` leaves it (the files go to SystemFiles' tmp dir
    in tests);
  - in the UI, `the_vlan_and_lagg_pages_list_add_and_apply`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/interfaces/vlan` and `/ui/interfaces/lagg`, and their calls in
  `sets/interfaces.json` run with `--verify-config`. Expected: match.
- [ ] **Step 6: Commit.** Message: "Devices: VLAN and LAGG, as their settings controllers".

### Task 3: Devices: Bridge, GIF, GRE, Loopback and VXLAN

**Files:**
- Create in `crates/ferrowall-api/src/interfaces/`:
  - `bridge_settings.rs`, with the delete refusal ("Cannot delete bridge. Currently in use
    by [%s] %s");
  - `gif_settings.rs` and `gre_settings.rs`, each with `getIfOptions` (the interfaces and
    VIPs a tunnel may start from, and "Manual address"), its stash file and its delete
    refusal;
  - `loopback_settings.rs`, `vxlan_settings.rs`;
  - each one's `reconfigure`, the configd action its PHP runs.
- Create: `ui/src/views/interface/{bridge,gif,gre,loopback,vxlan}.tsx`, registered under
  their `/ui/interfaces/…` URLs.
- Test: `tests/http/interfaces_devices.rs` and the UI tests

- [ ] **Step 1: Write the failing tests:**
  - `each_device_controller_answers_like_php_in_sequence`, over the `http.sh
    interfaces_bridge_`, `_gif_`, `_gre_`, `_loopback_` and `_vxlan_` recordings;
  - `the_tunnel_start_options_match_php`, for `getIfOptions` of GIF and GRE with the lab's
    VIPs;
  - `a_bridge_or_tunnel_in_use_is_not_deleted`;
  - in the UI, `each_device_page_lists_edits_and_applies`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** the five pages and their calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Devices: Bridge, GIF, GRE, Loopback and VXLAN".

### Task 4: Assignments

**Files:**
- Create `crates/ferrowall-model/src/network_interface.rs`, the twin of
  `Interfaces/NetworkInterface.php`.
  - `init(root, ctx)`: the items from `<interfaces>`, skipping `virtual` ones and those
    pending delete, each `if` taken from a pending relink.
  - `serialize_to_config(model, doc, ctx)`:
    - descriptions and locks are written back;
    - a removed item or a changed `if` becomes a todo (`delete`, or `relink` with
      `pending_if`) in `/tmp/.interfaces.todo`, merged as `store_if_todo()` merges it;
    - new items are added as the first free `optN`.
  - `validation`: a bridge can't be a member of itself.
  - Called from `Model::load`, `Model::serialize_to_config` and `model_rules`.
- Create `crates/ferrowall-api/src/interfaces/assignment.rs`.
  - `searchItem`, `getItem`, `addItem`, `setItem`.
  - `delItem`, with the four in-use paths (ifgroups, bridges, gres, gifs, matched without
    their `_vip` suffix), checked before the lock check. The messages are PHP's.
  - `reconfigure`:
    1. `interface apply` answers `OK`;
    2. under `Config::lock()`, each todo is applied: `delete` removes the interface after
       `cleanRules()` over its seven rule sources, and `relink` sets `if`;
    3. the config is saved and the todo removed;
    4. `filter reload skip_alias` runs.

    Any other answer is `{"status":"failed"}`, with nothing changed.
- Create: `ui/src/views/interface/assignment.tsx` (`assignment.volt`, with its "New
  interface" row from DeviceField's options), registered for `/ui/interfaces/assignment`.
- Test: `tests/http/interfaces_assignment.rs`, `crates/ferrowall-model/tests/network_interface.rs`
  and the UI test

**Interfaces:**
- Consumes: Task 1's DeviceField, and Tasks 2 and 3's devices as assignable options.

- [ ] **Step 1: Write the failing tests:**
  - `the_assignment_controller_answers_like_php_in_sequence`, replaying `http.sh
    interfaces_assignment_`:
    - `vtnet1` added and described;
    - `vlan01` added;
    - `vtnet1`'s interface relinked to `vtnet2`;
    - reconfigure;
    - one deleted, then reconfigure;
  - `a_new_interface_takes_the_next_free_opt_number` (`opt1`, `opt3` with `opt2` taken);
  - `a_relink_waits_for_apply` (Review Focus 2);
  - `a_failed_apply_changes_nothing` (Review Focus 2);
  - `deleting_an_interface_removes_its_rules_as_php_does`. A rule naming only that
    interface goes, and one naming it with another keeps the other. The config change is
    PHP's recorded one;
  - `an_interface_in_use_or_locked_is_not_deleted` (Review Focus 1);
  - `an_assigned_device_missing_from_the_system_still_lists` (Review Focus 5). The lab's
    `opt1` names a device absent from `assign-opts`;
  - in the model crate, `network_interface_loads_and_saves_as_php_does`, against
    `record.sh models`' NetworkInterface golden, which leaves `UNPORTED`;
  - in the UI, `the_assignments_page_adds_relinks_and_applies`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/interfaces/assignment` and its calls, on `vtnet1` and
  `vtnet2` only; then `scratch.sh reset`. Expected: match.
- [ ] **Step 6: Commit.** Message: "Interfaces: Assignments, as AssignmentController and
  NetworkInterface".

### Task 5: Overview

**Files:**
- Create `crates/ferrowall-api/src/interfaces/overview.rs`
  (`Interfaces/Api/OverviewController.php`).
  - `interfacesInfo`, with its configd reads:
    - `interface list ifconfig` and `interface list stats`;
    - `interface routes list -n json`;
    - `interface address`.

    `parseIfInfo` merges them as PHP does, with `translations()`' labels.
  - `getInterface`, `reloadInterface` (`interface reconfigure <id>`) and `export` (the
    JSON download).
- Create: `ui/src/views/interface/overview.tsx` (`overview.volt`: the table, the details
  dialog, Reload and Export), registered for `/ui/interfaces/overview`.
- Test: `tests/http/interfaces_overview.rs` and the UI test

- [ ] **Step 1: Write the failing tests:**
  - `the_overview_answers_like_php`, replaying `http.sh interfaces_overview_` with configd's
    recorded answers;
  - `an_interface_missing_from_ifconfig_shows_as_php_shows_it` (Review Focus 5);
  - `the_export_is_what_php_exports` (body, content type and file name);
  - in the UI, `the_overview_lists_shows_details_and_reloads`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/interfaces/overview` and its calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Interfaces: Overview, as OverviewController".

### Task 6: Settings and Neighbors

**Files:**
- Create in `crates/ferrowall-api/src/interfaces/`:
  - `settings.rs`: `get`, with the DUID from `interface settings gen_duid
    <client address>`, the request's remote address; `set`; and `reconfigure`
    (`interface settings configure`);
  - `neighbor_settings.rs`: CRUD and `interface neighbor configure`.
- Create `crates/ferrowall-api/src/hostdiscovery/{mod.rs, settings.rs, service.rs}`:
  - the Hostwatch settings;
  - the service controller on part 1's service base;
  - `search`, from `hostwatch dump_full` with each device named by its interface's
    description, or its key in capitals;
  - `hostdiscovery::routes(api: &mut Endpoints)`, called from `lib.rs`'s `endpoints()`.
- Create the views:
  - `ui/src/views/interface/{settings,neighbor}.tsx`;
  - `ui/src/views/hostdiscovery/settings.tsx`;
  - `hostwatch` added to `pages.ts`'s log scopes, for the Discovery log.
- Test: `tests/http/interfaces_settings.rs`, `tests/http/hostdiscovery.rs` and the UI tests

- [ ] **Step 1: Write the failing tests:**
  - `the_interface_settings_answer_like_php_in_sequence`;
  - `a_generated_duid_is_asked_for_the_clients_address`, the configd parameter being the
    request's remote address;
  - `the_neighbor_controller_answers_like_php_in_sequence`;
  - `the_discovered_hosts_are_named_by_interface_as_php_names_them`;
  - `the_hostdiscovery_service_answers_like_php`;
  - in the UI, `the_settings_neighbor_and_discovery_pages_load_and_save`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/interfaces/settings`, `/ui/interfaces/neighbor`,
  `/ui/hostdiscovery/settings` and `/ui/diagnostics/log/core/hostwatch`, and their calls.
  Expected: match.
- [ ] **Step 6: Commit.** Message: "Interfaces: Settings, and Neighbors with host discovery".

### Task 7: Virtual IPs: Settings

**Files:**
- Create `crates/ferrowall-api/src/interfaces/vip_settings.rs`
  (`Interfaces/Api/VipSettingsController.php`).
  - `searchItem` with `getVipOverlay()`, and `getItem`, `addItem`, `setItem`.
  - `delItem`, which refuses:
    - a VIP in use ("Item in use by");
    - a CARP VIP with an alias still on its VHID.

    A delete otherwise leaves `/tmp/delete_vip_<uuid>.todo`.
  - `getUnusedVhid`: the first of 1-255 no VIP uses, or `not_found`.
  - `handleFormValidations()`, which moves `subnet` and `subnet_bits` messages to `network`.
  - `reconfigure`: `interface vip configure`.
- Create: `ui/src/views/interface/vip.tsx` (`vip.volt`, with `getUrlHash('search')` as the
  grid's first search), registered for `/ui/interfaces/vip`.
- Test: `tests/http/interfaces_vip.rs` and the UI test

- [ ] **Step 1: Write the failing tests:**
  - `the_vip_controller_answers_like_php_in_sequence`: an IP alias, a CARP VIP and an
    alias on its VHID added; search; set; reconfigure;
  - `the_first_unused_vhid_is_offered`: 1 with no VIPs, 2 with VHID 1 used, `not_found`
    with all 255 used;
  - `a_carp_vip_with_aliases_is_not_deleted` (Review Focus 1);
  - `a_deleted_vip_leaves_its_todo_for_reconfigure`;
  - `a_subnet_message_is_shown_on_the_network_field`;
  - in the UI, `the_vip_page_adds_a_carp_vip_with_a_free_vhid` and
    `a_search_hash_filters_the_grid`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/interfaces/vip` and `/ui/interfaces/vip#search`, and their
  calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Virtual IPs: Settings, as VipSettingsController".

### Task 8: Virtual IPs: Status

**Files:**
- Modify `crates/ferrowall-api/src/diagnostics/interface.rs`, adding:
  - `getVipStatus`: the config's VIPs with `interface show carp`;
  - `carpStatus`: `interface carp_set_status <status>`, POST only;
  - `getPfsyncNodes`: `filter list pfsync json`.
- Create: `ui/src/views/diagnostics/vip.tsx` (`Diagnostics/vip.volt`: the status table,
  the maintenance mode and disable/enable buttons, the pfsync nodes), registered for
  `/ui/diagnostics/interface/vip`.
- Test: `tests/http/diagnostics_vip.rs` and the UI test

- [ ] **Step 1: Write the failing tests:**
  - `the_vip_status_answers_like_php`, with configd's recorded answers for one CARP VIP;
  - `carp_status_changes_only_on_post`;
  - in the UI, `the_vip_status_page_lists_and_enters_maintenance`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/diagnostics/interface/vip` and its calls; then `scratch.sh
  reset`. Expected: match.
- [ ] **Step 6: Commit.** Message: "Virtual IPs: Status, from InterfaceController".

### Task 9: Diagnostics: ARP Table, NDP Table and Netstat

**Files:**
- Modify `crates/ferrowall-api/src/diagnostics/interface.rs`, adding:
  - ARP: `getArp`, and `searchArp` (with `-r` when names are resolved), each entry named
    by its interface's description;
  - `flushArp`: `interface flush arp`, POST only;
  - NDP: `getNdp` and `searchNdp`;
  - the six statistics behind Netstat's tabs (`getBpfStatistics`,
    `getInterfaceStatistics`, `getMemoryStatistics`, `getNetisrStatistics`,
    `getProtocolStatistics`, `getSocketStatistics`);
  - `getInterfaceConfig` (`interface list ifconfig`) and `getInterfaceNames`. No view in
    this area calls them, but the API offers them (spec, No gaps).
- Create: `ui/src/views/diagnostics/{arp,ndp}.tsx`, registered for their URLs.
- Netstat: `/ui/diagnostics/interface/netstat` is part 1's `treeview.tsx` with
  InterfaceController's six tabs, in its order and captions.
- Test: `tests/http/diagnostics_interface.rs` and the UI tests

- [ ] **Step 1: Write the failing tests:**
  - `the_arp_and_ndp_searches_answer_like_php`, with resolved and unresolved names;
  - `flushing_arp_runs_configd_only_on_post`;
  - `each_netstat_tab_answers_like_php`;
  - in the UI, `the_arp_page_searches_and_flushes` and `the_netstat_page_shows_each_tab`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** the three pages and their calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Interfaces: Diagnostics: ARP, NDP and Netstat".

### Task 10: Diagnostics: DNS Lookup, Port Probe and Trace Route

**Files:**
- Create in `crates/ferrowall-api/src/diagnostics/`, each `set` validating its model and
  then running one configd action with the parameters in PHP's order:
  - `dns_diagnostics.rs` (`dns query`);
  - `portprobe.rs` (`interface portprobe`);
  - `traceroute.rs` (`interface traceroute`).
- Create: `ui/src/views/diagnostics/{dns_diagnostics,portprobe,traceroute}.tsx`, registered
  for their URLs.
- Test: `tests/http/diagnostics_tools.rs` and the UI tests

- [ ] **Step 1: Write the failing tests:**
  - `each_tool_runs_configd_with_phps_parameters`: the exact configdp line PHP sent, from
    the recordings, and the answer rendered as PHP's;
  - `a_host_with_shell_characters_reaches_configd_as_one_parameter` (Review Focus 3), with
    `example.org; reboot`, `$(id)` and a newline;
  - `an_invalid_host_is_refused_with_phps_message`;
  - in the UI, `each_tool_page_runs_and_shows_its_answer`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** the three pages and their calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Interfaces: Diagnostics: DNS Lookup, Port Probe and
  Trace Route".

### Task 11: Diagnostics: Ping and Packet Capture

**Files:**
- Create `crates/ferrowall-api/src/diagnostics/{ping.rs, packet_capture.rs}`.
  - `set`: validate, make a uuid, and write `/tmp/ping/<uuid>.json` or
    `/tmp/captures/<uuid>.json` (the directory made if missing). The file holds the
    settings' nodes, each list field joined with commas, written as `json_encode()` writes
    it.
  - `start`, `stop`, `remove`, `searchJobs`, and for captures `view`, `macInfo` and
    `download`.
  - The download streams the file named in `interface capture archive`'s answer, with
    PHP's headers.
- Modify: `crates/ferrowall-api/src/php.rs`, adding `json_encode(value: &Value) -> String`
  with PHP's default flags, built on `json_string`.
- Create: `ui/src/views/diagnostics/{ping,packetcapture}.tsx`, registered for
  `/ui/diagnostics/ping` and `/ui/diagnostics/packet_capture`.
- Test: `tests/http/diagnostics_jobs.rs` and the UI tests

- [ ] **Step 1: Write the failing tests:**
  - `the_ping_jobs_answer_like_php_in_sequence`: set, start, search, stop, remove;
  - `the_capture_jobs_answer_like_php_in_sequence`: set, start, stop, view, macInfo,
    remove;
  - `a_job_file_holds_what_php_writes`, byte for byte against the file PHP left on the
    throwaway;
  - `a_capture_download_streams_only_what_configd_names` (Review Focus 4);
  - in the UI, `the_ping_page_starts_and_stops_a_job` and
    `the_capture_page_starts_views_and_downloads`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** the two pages and their calls; then `scratch.sh reset`. Expected:
  match.
- [ ] **Step 6: Commit.** Message: "Interfaces: Diagnostics: Ping and Packet Capture".

### Task 12: The part's parity, and the record

**Files:**
- Modify: `README.md` Status ("Interfaces: the 23 MVC pages …; interfaces.php,
  Point-to-Point and Wireless come next"), and `tools/parity/sets/interfaces.json` (every
  call of Tasks 2-11 that needs no seeded item).

- [ ] **Step 1: Run on a fresh throwaway** (`scratch.sh reset`, the seed of Task 1 applied):
  - `bin/parity.mjs` with `--only` for each of the 23 pages, in one run;
  - `bin/api.mjs --set sets/interfaces.json --verify-config <config copy>`;
  - `bin/menu.mjs` as root, `limited` and `deutsch`;
  - `bin/parity.mjs --self-check` over that run's signatures.

  Expected: every page and call matches, the config is unchanged, the menus match, and the
  self-check detects every change.
- [ ] **Step 2: Commit, push, and confirm CI's four jobs.** Message: "Parity: Interfaces, the
  MVC pages matched on 26.7", with each run's summary. Then `scratch.sh reset`.
