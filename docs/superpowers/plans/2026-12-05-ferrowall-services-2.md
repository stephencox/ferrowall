# ferrowall Services, part 2: DHCP: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The DHCP pages work in ferrowall as in the stock 26.7.10 GUI, with the same API answers
and the same writes to `config.xml`:
- Services › Kea DHCP: Control Agent (`/ui/kea/dhcp/ctrl_agent`), DDNS Agent
  (`/ui/kea/dhcp/ddns`), Kea DHCPv4 (`/ui/kea/dhcp/v4`: Settings, Subnets, Reservations with
  their CSV, Options, HA Peers), Kea DHCPv6 (`/ui/kea/dhcp/v6`: the same and PD Pools), Leases
  DHCPv4 and DHCPv6 (`/ui/kea/dhcp/leases4`, `leases6`), Log File (`/ui/diagnostics/log/core/kea`),
  and `/ui/kea/dhcp/` itself (no index action: record what the stock page shows);
- Services › Dnsmasq DNS & DHCP: Settings (`/ui/dnsmasq/settings`, tabs General, Domains,
  Hosts with their CSV, DHCP ranges, options, boot, tags), Leases (`/ui/dnsmasq/leases`), Log
  File (`/ui/diagnostics/log/core/dnsmasq`);
- Services › DHCRelay: Configuration (`/ui/dhcrelay/relay`), Log File
  (`/ui/diagnostics/log/core/dhcrelay`);
- Services › Router Advertisements (`/ui/radvd/settings`).

That is the 24 `pages.json` entries of these areas (19 menu pages and their tab and search
entries), and four of the five unported core models: KeaDhcpv4, KeaDhcpv6, Dnsmasq and Radvd.
KeaCtrlAgent, KeaDdns and DHCRelay already load; DHCRelay's own `performValidation()` is ported
here.

Services comes in three plans: part 1 (Unbound DNS, done 2026-12-05 at rebuild ba67833),
**part 2 (this plan): DHCP**, part 3: NTP, Monit, Intrusion Detection, captive portal, and the
whole area's parity run.

**Architecture:** As Services part 1 (`2026-12-04-ferrowall-services-1.md`, and its ledger's
rulings), on 26.7.10:
- **Twins by path.**
  - `<Module>/Api/<Name>Controller.php` → `crates/ferrowall-api/src/<module>/<name>.rs`, for
    the modules `kea` (`ctrl_agent.rs`, `ddns.rs`, `dhcpv4.rs`, `dhcpv6.rs`, `service.rs`,
    `leases.rs`), `dnsmasq` (`settings.rs`, `service.rs`, `leases.rs`), `dhcrelay`
    (`settings.rs`, `service.rs`) and `radvd` (`settings.rs`, `service.rs`).
  - `<Module>/FieldTypes/*` → `crates/ferrowall-model/src/fields/<module>/`; each model class's
    own code → `crates/ferrowall-model/src/{kea,dnsmasq,dhcrelay,radvd}.rs`.
  - Volt views → `ui/src/views/<module>/<name>.tsx`, registered in `ui/src/pages.ts`; the logs
    by adding `kea`, `dnsmasq` and `dhcrelay` to `SYSTEM_LOGS`.
- **Kea's subnet actions are shared.** `Dhcpv4Controller` and `Dhcpv6Controller` differ only
  in their paths (`subnet4`/`subnet6`), v6's PD Pools, and the reservation import's subnet
  match. `kea/subnets.rs` holds the shared actions over a
  `Family { V4, V6 }` (`path()`, `post_field()`); `dhcpv4.rs` and `dhcpv6.rs` are the routes.
  The UI does the same: one `views/kea/dhcp.tsx` takes the family.
- **KeaDhcpv4's own `setNodes()`** fills each auto-collecting subnet's `routers`,
  `domain_name_servers` and `ntp_servers` from `interface list ifconfig` before setting the
  posted values. Only the model-wide `setNodes()` runs it (the base's `setAction()`, i.e. the
  Settings tab's Apply), not a subnet's own dialog. ferrowall keeps the model layer free of
  configd here:
  - `ferrowall_model::kea::autocollect(model: &mut Model, ifconfig: &Value)` does the filling;
  - the `kea dhcpv4 set` route asks configd, calls it, then runs the base's set.
- **Leases are configd's.** Kea's come from `kea list leases4|leases6` and Dnsmasq's from
  `dnsmasq list leases`, each joined with `interface list macdb` and the config's interfaces,
  then searched as a record set (`search_recordset_base`). Lease deletion is
  `kea delete lease`.
- **The relay's status** comes from `service list dhcrelay` (one status per relay uuid).

**Tech Stack:** As the earlier area plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 9
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md` (Services), part 2 of 3.

## Global Constraints

- **Everything in Services part 1's Global Constraints applies.** Its ledger's rulings stand,
  among them:
  - aliases-style model side effects run once per set (`Model::reflect(reference)`);
  - configd cases asked through PHP's Backend may carry `exact`;
  - live numbers are masked in replays where configd's answer and PHP's call are moments
    apart;
  - legacy.sh and every tunnel are stopped by PID, never `pkill -f`;
  - no lint bypass of any kind.
- **26.7.10 is the target**, recorded and compared on the throwaway (`scratch.sh`, SSH 10122)
  from the `golden-2026-12-03` golden, never the reference VM. The parity procedure is
  `tools/release/README.md` step 6.
- **CI:** every task's last check is `sh tools/ci-local.sh`; a push follows only its pass, and
  `gh run list --branch rebuild` must be green after it.
- **vtnet0 is never touched.** The DHCP lab is on the spare devices, each on an isolated
  user-mode network (`restrict=on`):
  - vtnet1 assigned as `opt1` (`LABDHCP`): `192.0.2.1/24` and `2001:db8:1::1/64`;
  - vtnet2 assigned as `opt2` (`LABRELAY`): `198.51.100.1/24`.
  `interfaces_seed.sh lab` (which uses vtnet1 as a VLAN parent and vtnet2 in a LAGG) is not
  run in the DHCP states.
- **Nothing on the throwaway reaches out.** Every lab address a service talks to is on opt1's
  or opt2's isolated network:
  - Kea's DDNS server `192.0.2.53`;
  - the HA peer `http://192.0.2.2:8001/`;
  - the relay's destination `192.0.2.67`;
  - Dnsmasq's upstream for its lab domain `192.0.2.53`.
  No lab subnet or range sits on LAN.
- **Secrets.** A subnet's TSIG secret (`ddns_domain_key_secret`, a Base64Field):
  - the lab's is random, made once, listed in `~/vm/opn-26.7/dhcp_lab.secrets` (0600), which
    record.sh's `LAB_SECRETS` adds, so `no_keys` refuses it anywhere;
  - it is masked as `bWFza2VkLXRzaWc=` (base64 of `masked-tsig`, so the field still
    validates) in `testdata/xml/dhcp_lab.xml` and in every recording: a new mask in `http.sh`
    for `kea_` cases.
- **The lab** (Task 1, `tools/goldens/dhcp_seed.sh`, modes `seed`, `record`, `lab`, `start`,
  `leases`, `combine`, as `unbound_seed.sh`'s). Its sections are recorded in
  `crates/ferrowall-model/testdata/xml/dhcp_lab.xml`; the private copy is
  `~/vm/opn-26.7/dhcp_lab.private.xml`.
  - The interfaces above.
  - Kea DHCPv4 enabled on opt1:
    - a subnet `192.0.2.0/24` with pool `192.0.2.100-192.0.2.199`, auto-collected options,
      static routes, the TSIG name and secret, DDNS to `192.0.2.53`;
    - a second subnet `192.0.2.128/25` that is disabled-by-pool (no pool);
    - two reservations (one with a hostname, one with a client id);
    - an option (code 252, string `http://192.0.2.1/wpad.dat`);
    - an HA peer `lab-peer` at `http://192.0.2.2:8001/`.
  - Kea DHCPv6 enabled on opt1:
    - a subnet `2001:db8:1::/64` with pool `2001:db8:1::100-2001:db8:1::1ff`;
    - a PD pool `2001:db8:100::/56` delegating `/64`;
    - a reservation by DUID;
    - an option (DNS servers `2001:db8:1::53`).
  - The Control Agent on `127.0.0.1:8000`, and DDNS off.
  - The DHCP relay: an enabled relay on opt2 to a destination `lab_dest` (`192.0.2.67`), and a
    disabled relay on opt1.
  - Router Advertisements on opt1:
    - one entry, managed, DNS from the interface, prefix `2001:db8:1::/64`;
    - one disabled entry on opt2 with a link-local VIP that is not there (so
      `VipLinkLocalField`'s message can be recorded).
  - Dnsmasq stays off in this state.
  - `leases` writes Kea's lease files (two v4 leases for TEST-NET clients, one of them
    matching a reservation; one v6 lease) and Dnsmasq's (`/var/db/dnsmasq.leases`: a v4 and a
    v6 lease, one with a reserved MAC). Before writing, read
    `/usr/local/opnsense/scripts/kea/*` and `scripts/dnsmasq/*` on the box for the files
    `kea list leases4|leases6` and `dnsmasq list leases` read, and rule the paths and formats
    in the ledger.
- **Two recipe states.**
  - `dhcp`: golden, then `dhcp_seed.sh lab`, `leases` and `start` (Kea, the relay, radvd).
  - `dnsmasq`: golden, then `dhcp_seed.sh lab-dnsmasq` (the same interfaces with Kea off and
    Dnsmasq on, with its DHCP on opt1: range `192.0.2.100-192.0.2.150`, a v6 range on opt1's
    prefix, three tags, an option, a boot entry, a host with a MAC and one with a client id, a
    domain override to `192.0.2.53`), then `leases` and `start-dnsmasq`. Dnsmasq and Kea never
    run together: both bind DHCP on opt1.
  The golden state, where Kea and Dnsmasq are not configured, records the `dhcp_none_` cases.
- **After a session that started a DHCP service, run `scratch.sh reset`.**
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md` (re-read the file before
  writing: another session edits it). Check these on the throwaway first:
  - `KeaDhcpv4::setNodes()` auto-collects a subnet's options only on a model-wide set, so
    ticking "auto collect" in a subnet's dialog fills nothing until Settings is applied;
  - `DHCRelay/Api/SettingsController::searchRelayAction()` iterates
    `json_decode(configdpRun('service list', …))` without a null check (as #94);
  - `Dnsmasq/Api/SettingsController::getOptionOverlay()` reads `getPost()['option']` and its
    `type` unchecked (an add or set without `option` or `type`);
  - `Dnsmasq/Api/LeasesController::searchAction()` asks configd for `interface list ifconfig`
    and never uses it;
  - `Radvd/Api/ServiceController::serviceEnabled()` always answers true ("radvd_enabled() code
    is complicated"), so the widget shows radvd as stopped rather than disabled when nothing
    is configured.

## Review Focus

1. **Kea option data.** `KeaOptionDataField` encodes each type (`hex`, `ipv4-address`,
   `ipv6-address`, `uint8`/`16`/`32`, `string`, `boolean`, `fqdn`, lists), refuses a value
   its type can't hold with PHP's message, and `encodeValue()` gives PHP's hex. Covered in
   Task 3 (`fields.php` cases for every type and a bad value of each:
   `field_matches_php_for_kea_option_data_field`).
2. **Leases when Kea or Dnsmasq can't answer.** Covered for the search: configd says nothing,
   or something that isn't JSON; a lease on an interface that isn't in the config; an empty
   leases file. Covered for the delete: `kea delete lease` answering nothing, `{"failed":[…]}`
   (the UserException naming the addresses), or a GET. The `dhcp_none_` recordings and Task 4's
   `leases_without_answers_as_php_does` on the fake configd.
3. **CSV in and out.**
   - Kea reservations: `hw_address` and `subnet` as keys, each record's subnet found from its
     `ip_address` (the last matching subnet wins, as PHP's loop does), a record whose address is
     in no subnet.
   - Dnsmasq hosts: the `ip_address`/`hw_address`/`hostname`/`description` columns renamed both
     ways, `host`+`domain`+`ip` as keys, `comments` left out of the export.
   - Covered by the `kea_v4_reservation_*` and `dnsmasq_hosts_*` recordings (Tasks 4 and 7).
4. **Dnsmasq's filters and overlays.**
   - `tags[]` narrowing the ranges, options and boot grids by `interface`, `set_tag` or `tag`
     (comma lists trimmed, strict match).
   - The tags grid narrowed by uuid; `get_tag_list` sorted case-insensitively without interface
     groups.
   - An option of type `set` clearing `set_tag`, of type `match` clearing `tag`, `interface` and
     `force`; an add without `option` (PHP's warning path: record what it answers).
   - Covered by `dnsmasq_settings_*` recordings (Task 7).
5. **Validation across models and services.**
   - Dnsmasq's port against another service's `dns_ports` (Unbound's 53 from `service list`),
     and its other cross-field rules.
   - Kea: a subnet on an interface missing from the general interfaces ("Interface is not
     selected in the general settings."), and v6's dynamic-prefix and PD pool rules.
   - DHCRelay: mixed address families, a second IPv4 or IPv6 destination.
   - Radvd: the constructor equal to the interface, a prefix size outside 32–96, interval
     bounds.
   - A link-local VIP not on the interface.
   - Covered by `dhcp_rules.cases.json` (Tasks 1, 3 and 6).

---

### Task 1: The lab, and the Radvd and DHCRelay models

**Files:**
- Create `tools/goldens/dhcp_seed.sh` (Global Constraints: the lab, its modes and both states'
  starts), `crates/ferrowall-model/testdata/xml/dhcp_lab.xml`, and the recipe states `dhcp` and
  `dnsmasq` in `tools/goldens/rerecord.sh`, `recipes.txt` and `test_recipes.sh`.
- Create `tools/goldens/dhcp_rules.php` with `dhcp_rules.cases.json`, recorded by a new
  `record.sh dhcp` into `testdata/goldens/dhcp_rules{,.validate}.json`. It works as
  `unbound_rules.php`: `facts` (each DHCP model's `getNodes()` and `getNodeContent()` over the
  lab, and `service list`), and `validate` per case (`model`, the case's `set` on an item path or
  the model, `full`).
- Create `crates/ferrowall-model/src/fields/radvd/vip_link_local_field.rs` (registered in
  `fields/radvd/mod.rs`), `crates/ferrowall-model/src/radvd.rs` and `dhcrelay.rs` (`pub const
  CLASS`, `pub fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message>`), wired in
  `model_rules.rs`.
- Modify `crates/ferrowall-model/tests/models.rs` (Radvd leaves `UNPORTED`) and README.md's
  model count (55 of 59; it lists IDS, Kea and Dnsmasq as left);
  `tools/goldens/record.sh` (`LAB_SECRETS` += `dhcp_lab.secrets`); `tools/goldens/http.sh`
  (the TSIG mask for `kea_` cases); `tools/goldens/README.md` (the lab, the recorder).
- Test: `crates/ferrowall-model/tests/dhcp.rs` with `tests/dhcp_lab/mod.rs` (`dhcp_lab()`, as
  `unbound_lab()`), and `VipLinkLocalField`'s cases in `tests/fields.rs`.

**Interfaces:**
- Produces:
  - `ferrowall_model::{radvd, dhcrelay}::{CLASS, validation}`;
  - the `dhcp` and `dnsmasq` states;
  - `dhcp_lab()` and `dnsmasq_lab()` for the model tests (`tests/dhcp_lab/mod.rs`).

- [ ] **Step 1: Seed the lab on the throwaway.**
  - Read the leases scripts and rule the leases files' paths and formats.
  - Then `dhcp_seed.sh seed`, `leases`, `start`, and `record`.
  - Expected: Kea answers `kea list leases4` with the two seeded leases; `radvd` and `dhcrelay`
    run; `no_keys` passes on `dhcp_lab.xml`.
- [ ] **Step 2: Write the failing tests:**
  - `model_matches_php_for_every_loadable_core_model` with Radvd loading;
  - `field_matches_php_for_vip_link_local_field` (a link-local VIP on the interface, one on
    another interface, a global address, empty);
  - `radvd_and_dhcrelay_validation_matches_php`, the recorded cases:
    - constructor = interface;
    - prefix size `/60` refused, `/64` accepted;
    - the router lifetime over 9000 ("Value cannot be greater than %s.");
    - MinRtrAdvInterval outside its bounds;
    - DHCRelay: an IPv4 and an IPv6 server in one destination; two IPv4 destinations on one
      relay.
- [ ] **Step 3: Run them.** Expected: fail ("class OPNsense\Radvd\FieldTypes\VipLinkLocalField
  missing").
- [ ] **Step 4: Implement** the field and both validations from their PHP.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "DHCP: the lab, and the Radvd and DHCRelay models".

### Task 2: Router Advertisements and the DHCP relay

**Files:**
- Create `crates/ferrowall-api/src/radvd/{mod.rs, settings.rs, service.rs}`:
  - the base's entry actions over `entries.entry`;
  - the service base over `radvd`, with `serviceEnabled()` always true and its own
    `reconfigure` (`radvd configure`, `{"status":"ok"}` on a POST).
- Create `crates/ferrowall-api/src/dhcrelay/{mod.rs, settings.rs, service.rs}`:
  - the relays (`searchBase('relays', [enabled, interface, destination, agent_info,
    circuit_id, remote_id], 'interface')` with each row's `status` red, green or grey from
    `service list dhcrelay` by uuid);
  - the destinations;
  - `reconfigure` (`dhcrelay configure`). The service controller is an `ApiControllerBase`:
    no start, stop or status.
- Routes in `crates/ferrowall-api/src/lib.rs`; cases `radvd_` and `dhcrelay_` on `dhcp`:
  - every action;
  - refused saves for each validation of Task 1;
  - a relay search with `service list` answering nothing (golden: `dhcp_none_relay_search`);
  - GETs where PHP wants a POST.
- Create `ui/src/views/radvd/settings.tsx` (the entries grid over dialogEntry, Apply) and
  `ui/src/views/dhcrelay/relay.tsx` (Relays with the status dot, Destinations, Apply); add
  `dhcrelay` to `SYSTEM_LOGS`.
- Test: `crates/ferrowall-api/tests/http/{radvd.rs, dhcrelay.rs}`;
  `ui/src/views/{radvd,dhcrelay}/*.test.tsx`.

**Interfaces:**
- Consumes: Task 1's models and states.
- Produces: `with_dhcp_lab(&Lab)` and `with_dnsmasq_lab(&Lab)` in `tests/http/lab.rs`
  (`dhcp_lab.xml`'s sections as `dhcp_seed.sh lab` and `lab-dnsmasq` put them, the TSIG
  secret masked).

- [ ] **Step 1: Record** `rerecord.sh dhcp radvd_ dhcrelay_` and `rerecord.sh golden
  dhcp_none_relay_`, then write the replays:
  - `the_radvd_controllers_answer_like_php_in_sequence`;
  - `the_relay_controllers_answer_like_php_in_sequence`;
  - `a_relay_search_without_service_list_answers_as_php_does`;
  - the configd calls each reconfigure sends.
  The UI tests:
  - the relay grid's status dot from `status`;
  - Apply posting `radvd/service/reconfigure`.
- [ ] **Step 2: Run them.** Expected: fail (404).
- [ ] **Step 3: Implement** them from the PHP and the volts.
- [ ] **Step 4: Parity:** `/ui/radvd/settings`, `/ui/dhcrelay/relay`,
  `/ui/diagnostics/log/core/dhcrelay`, then `--self-check`. Expected: match.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "DHCP: Router Advertisements and the DHCP relay".

### Task 3: The Kea models

**Files:**
- Create in `crates/ferrowall-model/src/fields/kea/`, each from its PHP class, registered in
  `fields/kea/mod.rs`:
  - `kea_option_data_field.rs`: the encodings, `setCodeSource`, `setEncodingSource` and
    `setOptionSpace`, the callback validator, `encodeValue()`;
  - `kea_pools_field.rs`;
  - `kea_static_routes_field.rs`;
  - `kea_classless_static_route_field.rs`.
- Create `crates/ferrowall-model/src/kea.rs`:
  - `pub const DHCPV4`, `DHCPV6`;
  - `pub fn validation_v4(root: &Field, ctx: &Context, full: bool) -> Vec<Message>`, and
    `validation_v6` the same;
  - `pub fn autocollect(model: &mut Model, ifconfig: &Value)` (Architecture), wired in
    `model_rules.rs`.
- Modify `tests/models.rs` (KeaDhcpv4 and KeaDhcpv6 leave `UNPORTED`) and the README's count
  (57 of 59).
- Cases: `fields.php` cases for each field (Review Focus 1); `dhcp_rules.cases.json` cases for
  both models' validation; an `autocollect` fact (the lab subnet's options after the model's own
  `setNodes([])` over the recorded `interface list ifconfig`).
- Test: `tests/fields.rs`, `tests/dhcp.rs`.

**Interfaces:**
- Produces: `ferrowall_model::kea::{DHCPV4, DHCPV6, autocollect}` for Task 4.

- [ ] **Step 1: Record and write the failing tests:**
  - `field_matches_php_for_kea_option_data_field`, `_kea_pools_field`,
    `_kea_static_routes_field`, `_kea_classless_static_route_field`;
  - `kea_validation_matches_php`, each message PHP gives:
    - v4:
      - a subnet on an interface outside the general interfaces ("Interface is not selected
        in the general settings.");
      - a reservation's address outside its subnet ("Address not in specified subnet");
      - a reservation with both a client ID and a MAC, and with neither;
      - a TSIG name without a secret, and a duplicate subnet ID (the model's own constraints);
    - v6:
      - a pool outside its subnet (`Pool "%s" not in specified subnet.`);
      - two overlapping pools;
      - a dynamic-prefix subnet with a subnet set, and a second one on opt1;
      - dynamic prefix on opt1, which has no identity association ("Interface has no identity
        association prefix configuration.");
      - a PD pool with a delegated length shorter than its prefix length;
      - a reservation with both a DUID and a MAC, and with neither;
  - `autocollect_fills_a_subnets_options_as_php_does`.
- [ ] **Step 2: Run them.** Expected: fail (class missing).
- [ ] **Step 3: Implement** them.
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Commit.** Message: "Kea: the field types and the DHCPv4 and DHCPv6 models".

### Task 4: The Kea API

**Files:**
- Create `crates/ferrowall-api/src/kea/`:
  - `mod.rs`;
  - `ctrl_agent.rs`, `ddns.rs`: get and set; get keeps only `general`, as PHP's `getAction()`;
  - `subnets.rs` (Architecture): the subnet, reservation, option, peer and (v6) PD pool actions.
    It covers:
    - `getAction()` with `ha.%this_server_name` (the system hostname), keeping `general`,
      `lexpire`, `ha`;
    - a copied subnet's `subnet_id` as the largest plus one;
    - the reservation CSV (`download_reservations`, `upload_reservations` keyed on
      `hw_address` and `subnet`, each record's subnet from its `ip_address`).
  - `dhcpv4.rs`, `dhcpv6.rs`: the routes, and v4's `set` asking `interface list ifconfig` and
    calling `autocollect` before the base's set;
  - `service.rs`: the service base over `kea`, template `OPNsense/Kea`, enabled when either
    DHCPv4 or DHCPv6 is;
  - `leases.rs`, the record-set search over configd's records:
    - `if_descr`, `if_name`, `mac_info`, `lease_type`, the `sort_*` keys;
    - `stats` and `interfaces`;
    - `selected_interfaces`;
    - `del_lease/<ips>` with its two errors.
- Cases on `dhcp`: `kea_agent_`, `kea_ddns_`, `kea_v4_`, `kea_v6_`, `kea_service_`,
  `kea_leases_`. On golden: `dhcp_none_kea_` (searches and leases with Kea unconfigured).
- Test: `crates/ferrowall-api/tests/http/{kea_settings.rs, kea_leases.rs, dhcp_none.rs}`.

**Interfaces:**
- Consumes: Task 3's `kea::autocollect`.
- Produces: the routes Task 5 calls; `kea::subnets::Family { V4, V6 }`.

- [ ] **Step 1: Record and write the replays:**
  - `the_kea_controllers_answer_like_php_in_sequence`;
  - `the_kea_leases_answer_like_php` (live lifetimes masked);
  - `leases_without_answers_as_php_does` (Review Focus 2, fake configd: nothing, `not json`,
    `{"failed":["192.0.2.100"]}`, a lease on `vtnet9`);
  - `the_kea_service_sends_phps_configd_calls`;
  - `set_autocollects_before_saving` (configd's ifconfig asked once, before the save).
- [ ] **Step 2: Run them.** Expected: fail (404).
- [ ] **Step 3: Implement** them.
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Commit.** Message: "Kea: the API".

### Task 5: The Kea pages

**Files:**
- Create in `ui/src/views/kea/`:
  - `ctrl_agent.tsx`, `ddns.tsx`: the form and Apply (`kea/service/reconfigure`);
  - `dhcp.tsx`, for both families:
    - the tabs (Settings, Subnets, Reservations, Options, HA Peers, and v6's PD Pools), the
      hash picking one;
    - each grid over its form grid (`getFormGrid(dialog, prefix, id)` as the controller names
      them);
    - the reservations' CSV;
    - Apply;
  - `leases.tsx`, for both families:
    - the interface filter and the stats;
    - each row's Add Reservation and Find Reservation, opening the family's Reservations tab
      with the address, or the MAC as the search;
    - Delete Lease.
- Register them in `pages.ts`, `/ui/kea/dhcp/` included: open it in the stock GUI first (its
  controller has no `indexAction`) and draw what it draws. Add `kea` to `SYSTEM_LOGS`.
- Test: `ui/src/views/kea/*.test.tsx` over Task 4's recordings.

**Interfaces:**
- Consumes: Task 4's routes.

- [ ] **Step 1: Write the failing UI tests**, one behaviour each:
  - v4's Reservations tab exporting `download_reservations` and importing through
    `upload_reservations`;
  - v6 showing PD Pools and v4 not;
  - a lease's Add Reservation opening `#reservations` with the lease's MAC and address in the
    new reservation;
  - Delete Lease posting `del_lease/192.0.2.100`, and its UserException shown;
  - the agent page's Apply posting `kea/service/reconfigure`.
- [ ] **Step 2: Run them.** Expected: fail (no such page).
- [ ] **Step 3: Implement** them from the volts.
- [ ] **Step 4: Parity:** the 7 Kea menu pages, `/ui/kea/dhcp/`, `v4#reservations`,
  `v4#settings` and `v6#reservations`, then `--self-check`. Expected: match (leases' lifetimes masked as live).
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Kea: the pages".

### Task 6: The Dnsmasq model

**Files:**
- Create in `crates/ferrowall-model/src/fields/dnsmasq/`, registered in
  `fields/dnsmasq/mod.rs`:
  - `hostname_field.rs`: `setIsDomain`, `setIsWildcardAllowed`, `setLegacyXML` and its
    `setValue()`;
  - `range_address_field.rs`;
  - `domain_ip_field.rs`.
- Create `crates/ferrowall-model/src/dnsmasq.rs`:
  - `pub const CLASS`;
  - `pub fn init(root: &mut Field)` (the volatile `dns_port` from `port`, 53 when empty), wired
    into `Model::load` as Unbound's was;
  - `pub fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message>`
    (`performValidation()`, `service list` included).
- Modify `tests/models.rs` (Dnsmasq leaves `UNPORTED`) and the README's count (58 of 59, IDS
  the one left; CaptivePortal stays in `UNPORTED` for part 3, as the README's count has never
  included it).
- Cases: `fields.php` cases for the three fields; `dhcp_rules.cases.json` cases over the
  `dnsmasq` lab: each of the model's messages, the port Unbound uses (53, from the lab's
  `service list`), a faulty `dns_ports` skipped.
- Test: `tests/fields.rs`, `tests/dhcp.rs` (`dnsmasq_validation_matches_php`).

**Interfaces:**
- Produces: `ferrowall_model::dnsmasq::{CLASS, init, validation}` for Task 7.

- [ ] **Step 1: Record and write the failing tests:**
  - `field_matches_php_for_dnsmasq_hostname_field`, `_range_address_field`,
    `_domain_ip_field`;
  - `dnsmasq_validation_matches_php` (Review Focus 5).
- [ ] **Step 2: Run them.** Expected: fail ("class OPNsense\Dnsmasq\FieldTypes\HostnameField
  missing").
- [ ] **Step 3: Implement** them.
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Commit.** Message: "Dnsmasq: the field types and model".

### Task 7: The Dnsmasq API and pages

**Files:**
- Create `crates/ferrowall-api/src/dnsmasq/`:
  - `settings.rs`:
    - get with `dhcp.%domain` (the system domain);
    - the hosts, domains, tags, ranges, options and boot actions;
    - the `tags[]` filter (Review Focus 4);
    - the hosts' CSV with its column map;
    - the options' overlay by `type`;
    - `get_tag_list`;
  - `service.rs`: the service base over `dnsmasq`, enabled by `enable`, the firewall reloaded
    (`invokeFirewallReload()`), the base's forced restart;
  - `leases.rs`: the record-set search over `dnsmasq list leases`, with the interfaces,
    `mac_info`, the reserved marks from the hosts' client ids and MACs, `selected_interfaces`
    and `selected_protocol`.
- Create `ui/src/views/dnsmasq/settings.tsx`:
  - the seven tabs by hash: General with its form, and Domains, Hosts with CSV, DHCP ranges,
    options, boot and tags, each a grid;
  - the tag and interface filter over the ranges, options and boot grids, from `get_tag_list`;
  - Apply.
- Create `ui/src/views/dnsmasq/leases.tsx`: the interface and IPv4/IPv6 filters, Add and Find
  Reservation into `settings#hosts`. Add `dnsmasq` to `SYSTEM_LOGS`.
- Cases: `dnsmasq_settings_`, `dnsmasq_service_`, `dnsmasq_leases_` on `dnsmasq`;
  `dhcp_none_dnsmasq_` on golden.
- Test: `crates/ferrowall-api/tests/http/{dnsmasq_settings.rs, dnsmasq_leases.rs}` (the
  golden cases in `dhcp_none.rs`); `ui/src/views/dnsmasq/*.test.tsx`.

**Interfaces:**
- Consumes: Task 6's model; Task 1's `dnsmasq` state; Task 2's `with_dnsmasq_lab(&Lab)`.

- [ ] **Step 1: Record and write the tests:**
  - `the_dnsmasq_settings_answer_like_php_in_sequence` (Review Focus 3 and 4);
  - `the_dnsmasq_leases_answer_like_php` (the filters, a reserved MAC, a v6 lease);
  - `the_dnsmasq_service_sends_phps_configd_calls`;
  - UI tests:
    - a tag chosen in the filter narrowing the ranges grid's search (`tags[]` posted);
    - the Hosts tab's import posting `upload_hosts`;
    - the leases page's IPv6 filter posting `selected_protocol=ipv6`.
- [ ] **Step 2: Run them.** Expected: fail (404, no such page).
- [ ] **Step 3: Implement** them.
- [ ] **Step 4: Parity:** the 9 Dnsmasq menu entries and `/ui/dnsmasq/leases#search`, then
  `--self-check`. Expected: match.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Dnsmasq: the API and pages".

### Task 8: Parity for DHCP, and the record

**Files:**
- Create `tools/parity/sets/dhcp.json` (every read of Tasks 2, 4 and 7 and the refused saves;
  no succeeding save, no lease delete, no reconfigure) and `sets/dnsmasq.json` (the same for
  the `dnsmasq` state). Add masks to `tools/parity/src/masks.js` only for values that move
  between two stock reads (lease expiry and lifetimes, `service list` statuses).
- Modify `README.md` (Status: Services part 2), `PORT.md` if a helper was needed (none is
  planned), and `tools/release/README.md` (the `dhcp` and `dnsmasq` states and their sets).

- [ ] **Step 1: Seed a fresh throwaway in the `dhcp` state**, install the helpers
  (`port/test/configure.sh`), clear the wizard trigger, deploy this build.
- [ ] **Step 2: Run `bin/parity.mjs`** over the Kea, relay and radvd pages, then
  `--self-check`. Expected: match, and every change detected.
- [ ] **Step 3: Run `bin/api.mjs --set sets/dhcp.json --verify-config`.** Expected: every call
  matches, `config.xml` unchanged.
- [ ] **Step 4: Reset into the `dnsmasq` state** and run Steps 2 and 3 for the Dnsmasq pages and
  `sets/dnsmasq.json`. Expected: the same.
- [ ] **Step 5: Run `bin/menu.mjs`** as `root`, `limited` and `deutsch`. Expected: 0
  differences.
- [ ] **Step 6: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 7: Commit.** Message: "Parity: DHCP" with the run's results. Push, check `gh run
  list --branch rebuild`, then run `scratch.sh reset`.
