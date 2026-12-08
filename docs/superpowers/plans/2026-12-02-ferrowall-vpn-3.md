# ferrowall VPN, part 3: WireGuard and the area's parity: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The VPN menu's WireGuard pages work in ferrowall as in the stock GUI, with the same
API answers and the same writes to `config.xml`:
- `/ui/wireguard/general`, with its three tabs: Instances (`#instances`, key pair
  generation), Peers (`#peers`, the instance filter, PSK generation) and the Peer generator
  (`#configbuilder`: the next free address, the client config and its QR code, Store and
  generate next); WireGuard's enable switch and Apply;
- Status (`/ui/wireguard/diagnostics/`);
- the WireGuard log (`/ui/diagnostics/log/core/wireguard`).

Then the whole VPN area (OpenVPN, IPsec, WireGuard: 25 pages) is compared with the stock GUI
in one run.

VPN comes in three plans:
- Part 1: OpenVPN (done, `rebuild` at 35570e8).
- Part 2: IPsec (done, `rebuild` at c0798aa).
- **Part 3 (this plan): WireGuard and the area's parity run.**

All three run against 26.7.0. The move to 26.7.10 is a separate plan that comes after this
one (Stephen's choice on 2026-11-24).

**Architecture:** As VPN part 2 (`2026-11-23-ferrowall-vpn-2.md`, Architecture):
- **Twins by path.**
  - `Wireguard/Api/<Name>Controller.php` → `crates/ferrowall-api/src/wireguard/<name>.rs`
    (`client.rs`, `general.rs`, `server.rs`, `service.rs`).
  - `Wireguard/FieldTypes/*` → `crates/ferrowall-model/src/fields/wireguard/`
    (`client_field.rs`, `server_field.rs`).
  - The volts → `ui/src/views/wireguard/<name>.tsx`. `general.volt` becomes `general.tsx`
    (the tabs, the general form, Apply), with each tab in its own file: `instances.tsx`,
    `peers.tsx` and `peer_generator.tsx`. `diagnostics.volt` becomes `diagnostics.tsx`.
- **Every page reaches the system through configd**, as its PHP does:
  - `wireguard gen_keypair`, `wireguard gen_psk` and `wireguard show`;
  - the reconfigure: `interface invoke registration`, `template reload
    'OPNsense/Wireguard'`, `wireguard configure`;
  - the service base's `wireguard start|stop|restart|status`.
  No port helper is needed.
- **Peers and instances point at each other.**
  - An instance's `peers` is stored.
  - A peer's `servers` is volatile: `ClientField` fills it from every instance's `peers`
    when it loads.
  - `ClientController`'s set, add, del and add-builder actions edit the instances' `peers`
    before saving the peer. PHP does this through a second model whose
    `serializeToConfig(false, true)` writes into the same in-memory config; ferrowall does
    it as one save of both sections, written only when the peer's save is.
  - `ClientField` reads the stored instances from `ctx.models.node_content(SERVER)`, so
    `Chain` breaks the Client → Server → Client loop as it breaks the others.
- **The next free address** (`getServerInfo`) is `Util::cidrRangeIterator()` over the
  instance's first IPv4 and first IPv6 tunnel subnet. IPv4 skips the network and broadcast
  addresses below /31. IPv6 starts at the subnet's own address and stops at 2^min(128-bits,
  32). It is ported into `crates/ferrowall-api/src/wireguard/client.rs` as
  `cidr_range(cidr) -> impl Iterator<Item = IpAddr>`, with IPv6 included. The model crate's
  IPv4-only `initial_setup::hosts()` is left alone.

**Tech Stack:** As the System plans. No new crates and no npm packages; the QR code is
`ui/src/qr.ts`'s.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 8
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`, part 3 of 3.

## Global Constraints

- **Everything in VPN part 2's Global Constraints applies.** That includes:
  - no `unsafe`, `#[allow]`, `#[expect]`, `eslint-disable`, `ts-ignore` or other lint
    bypass;
  - the commit author and trailer, and pushes as `stephencox`;
  - recordings only on the throwaway (`scratch.sh`, SSH 10122), never the reference VM;
  - the PHP is the authority, never made-up data;
  - each page is compared with the stock GUI before its commit;
  - user input reaches configd only as quoted parameters;
  - every task's last check is `sh tools/ci-local.sh`, and a push follows only its pass.
- **WireGuard keys.** WireGuard's public keys, private keys and PSKs share one form: 44
  base64 characters ending in `=`.
  - `record.sh`'s `no_keys` refuses every key of that form unless it is listed in
    `tools/goldens/wireguard_lab.public`. That file holds the lab's public keys and the
    all-zero test key `AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=` (a test value, not a
    secret).
  - The lab's private keys and real PSKs are listed in `~/vm/opn-26.7/wireguard_lab.secrets`
    (0600, never in the repo). `no_keys` refuses them too. `LAB_SECRETS` becomes a list of
    files: the IPsec file and this one.
  - The recorders mask instance `privkey` values and peer `psk` values as `masked-key`.
  - `gen_keypair` and `gen_psk` answers are compared by shape, as `gen_key_pair` was in
    part 2.
  - Sequences that post a PSK post the all-zero test key.
- **The lab's WireGuard on the throwaway** (Task 1's seed) carries no real traffic and
  touches neither LAN nor `vtnet0`. It holds:
  - `general.enabled` = 1;
  - instance `lab_wg_a`: port 51830, tunnel addresses `203.0.113.1/25` and
    `2001:db8:a::1/64`, disable routes on, peer `lab_peer_b`;
  - instance `lab_wg_b`: port 51831, tunnel address `203.0.113.129/25`, disable routes on,
    peer `lab_peer_a`;
  - instance `lab_wg_off`: disabled, port 51832, tunnel address `203.0.113.253/30`, disable
    routes on, gateway `203.0.113.254`, debug on;
  - peer `lab_peer_a`: A's public key, endpoint `127.0.0.1` port 51830, allowed IP
    `203.0.113.1/32`, keepalive 25;
  - peer `lab_peer_b`: B's public key, endpoint `127.0.0.1` port 51831, allowed IP
    `203.0.113.129/32`, keepalive 25, a real PSK shared with `lab_peer_a`;
  - peer `lab_peer_spare`: disabled, on `lab_wg_a` and `lab_wg_off`, the all-zero PSK,
    allowed IPs `203.0.113.2/32` and `2001:db8:a::2/128`;
  - peer `lab_peer_none`: on no instance.

  With keepalives on both sides, `wg0` and `wg1` shake hands over 127.0.0.1, so Status has
  online peers of its own. If pf drops the handshakes, the seed adds a pass rule, as part 2
  did for IKE. The keys are made once with `wg genkey` on the guest. The unmasked lab is kept
  as `~/vm/opn-26.7/wireguard_lab.private.xml` (0600), and `wireguard_seed.sh lab` restores
  it after a reset.
- **After a session that started WireGuard or reconfigured it, run `scratch.sh reset`.**
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md`; re-read the file before
  writing, because another session edits it. Each is ported as PHP has it unless a ruling
  says otherwise. Check these on the throwaway first:
  - `client/search_client` with `servers` as a string instead of a list (`array_intersect()`
    on a string);
  - `service/show` with `type` as a string (`in_array()` on a string);
  - `service/show` with a `wg` device that no instance owns (`$ifnames[$record['if']]`);
  - `client/add_client_builder` without `configbuilder.server`;
  - `get_server_info` on an IPv6 tunnel: whether it offers the subnet's own address (`::`,
    the subnet-router anycast address), and what it does past 65,536 used addresses
    (`dechex($i)` grows a fifth digit).

## Review Focus

1. **Peers and instances kept in step.** Covered:
   - a set that adds a peer to one instance and drops it from another;
   - a new peer (its uuid in the instances' `peers` and in the answer);
   - a set PHP refuses, which writes neither section;
   - a delete, which removes the peer from every instance;
   - an instance whose `peers` lists an unknown uuid, or one uuid twice;
   - the peer's `servers` as `ClientField` back-fills it;
   - Store and generate next, which adds the peer to the chosen instance.

   Pinned in Task 2 (`peer_links_answer_as_php_does`).
2. **Keys kept out of everything but the config and their own answers.** Covered:
   - an instance's private key, a peer's PSK, and generated key pairs and PSKs appear in no
     configd argument and no ferrowall log line;
   - the recorders refuse any unlisted WireGuard-form key;
   - `service/show` never answers a private key or PSK (`wg_show.py` drops both).

   Pinned in Task 1 (`tools/goldens/test_guards.sh`) and Task 2
   (`wireguard_keys_stay_out_of_configd_and_logs`).
3. **The next free address.** Covered:
   - an instance with an IPv4 and an IPv6 subnet whose peers hold the first addresses;
   - only the first subnet of each family counting;
   - a /32 instance (nothing free, an empty `address`) and a /31;
   - a peer address written in another form (`2001:DB8:A:0::2/128`), matched once
     canonicalised;
   - an unknown uuid, and a POST (`{"status":"failed"}`).

   Pinned in Task 3 (`server_info_answers_as_php_does`).
4. **Status with nothing up, and odd records.** Covered:
   - WireGuard off (`records` empty) and configd answering nothing;
   - a device no instance owns;
   - `type` as a list, as a string and as an unknown type;
   - handshakes 300 s ago (online) and 301 s ago (stale), and none at all (offline);
   - a peer whose public key two instances share (the name taken per device).

   Pinned in Task 4 (`show_answers_as_php_does`), with the clock fixed.
5. **Hostile and loose ids.** Covered:
   - `get_server_info/<id>` and the del and toggle actions with `;`, `'`, `../`, spaces and
     an unknown uuid (PHP's answers, nothing written);
   - each action PHP keeps to POST, sent as a GET, changing nothing.

   Pinned in Task 2 (`hostile_wireguard_ids_answer_as_php_does`).

---

### Task 1: The WireGuard field types and models, the lab and the key guard

**Files:**
- Create `crates/ferrowall-model/src/fields/wireguard/{mod.rs, client_field.rs,
  server_field.rs}`, each the twin of its PHP class, and register them in `fields/mod.rs`:
  - `ClientField` (`post_load_items`): each item's `servers` is the instances listing it,
    in the instances' order and comma-joined, from
    `ctx.models.node_content(r"OPNsense\Wireguard\Server", ctx)`.
  - `ServerField` (`post_load_items`, stored items only): `cnfFilename`
    `/usr/local/etc/wireguard/wg<instance>.conf`, `statFilename` `…/wg<instance>.stat`,
    `interface` `wg<instance>`.
- Create `crates/ferrowall-model/src/wireguard.rs` with `pub const CLIENT`, `SERVER` and
  `GENERAL`, the class names, and export it from `lib.rs`.
- Modify `tests/models.rs`: both Wireguard classes leave `UNPORTED`.
- Modify `README.md`: the model count becomes 53 of 59, and the stale list of models still
  waiting is corrected.
- Create `tools/goldens/wireguard_seed.sh`, with modes as `ipsec_seed.sh`'s (`seed`,
  `record`, `lab`, `start`, `combine <file>`; `lab` merges its sections into the guest's
  config, so the three labs compose). It does the following:
  - builds the lab of Global Constraints through the stock GUI's API, with keys from the
    guest's `wg genkey`;
  - writes the secrets file and `tools/goldens/wireguard_lab.public`;
  - writes `crates/ferrowall-model/testdata/xml/wireguard_lab.xml`, masked, and
    `~/vm/opn-26.7/wireguard_lab.private.xml` unmasked;
  - `start` runs `service/reconfigure` and waits for both handshakes.
- Modify `tools/goldens/record.sh` (`no_keys` and `LAB_SECRETS`, per Global Constraints),
  `http.sh` (the `masked-key` masks for `privkey` and `psk`), `test_guards.sh` and
  `tools/goldens/README.md`.

**Interfaces:**
- Produces: Client, Server and General load, validate and save as PHP does, for Tasks 2–4.
- Produces: `ferrowall_model::wireguard::{CLIENT, SERVER, GENERAL}`.
- Produces: `tests/http/lab.rs`'s `with_wireguard_lab` and `wireguard_secrets()` masks,
  built as part 2's `with_ipsec_lab` and `ipsec_secrets()`.

- [ ] **Step 1: Write the failing tests:**
  - `wireguard_loads_the_lab_as_php_does` in `tests/wireguard.rs`: Client's and Server's
    `getNodes()` over the lab, each peer's `servers` and each instance's virtuals, from a
    `models.php` recording of `wireguard_lab.xml`;
  - `models_with_unported_fields_name_the_class`, with both Wireguard classes gone from
    `UNPORTED`;
  - `test_guards.sh`: `no_keys` deletes a file holding an unlisted WireGuard-form key or a
    listed secret. It keeps a file holding a listed public key, the all-zero key or
    `masked-key`.
- [ ] **Step 2: Run them.** Expected: they fail with "class
  OPNsense\Wireguard\FieldTypes\ClientField missing".
- [ ] **Step 3: Implement** both fields from their PHP classes, then the seed and the guard.
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Commit.** Message: "WireGuard: the field types and models, the lab".

### Task 2: Instances, Peers and the service

**Files:**
- Create `crates/ferrowall-api/src/wireguard/mod.rs`, with `routes(api: &mut Endpoints)`
  called from `lib.rs`, and:
  - `general.rs`: the base's `get` and `set`;
  - `server.rs`: `keyPair` (configd's JSON as it comes), plus `searchServer`, `getServer`,
    `addServer`, `delServer`, `setServer` and `toggleServer` from the base;
  - `client.rs`: `psk` (trimmed), `listServers` (GET only; otherwise `{"status":"failed"}`),
    `searchClient` (the `servers` filter), `getClient`, `addClient`, `delClient`,
    `setClient` and `toggleClient`, with the peer links of Architecture;
  - `service.rs`: the service base with `general.enabled` and name `wireguard`, and its own
    `reconfigure`: POST only, the three configd calls in PHP's order, `{"result":"ok"}`.
- Create `ui/src/views/wireguard/general.tsx`, `instances.tsx` and `peers.tsx`, from
  `general.volt`, `dialogEditWireguardServer.xml`, `dialogEditWireguardClient.xml` and
  `general.xml`:
  - the tabs follow the URL's hash, as the volt does;
  - each tab reloads its grid when shown;
  - the gear by the public key fills both keys;
  - the gear by the PSK fills it;
  - the Instances filter on the peers grid comes from `list_servers`;
  - Apply saves the general form, then reconfigures.
  Register the page for `/ui/wireguard/general` in `pages.ts`.
- Test: `tests/http/wireguard_server.rs`, `wireguard_client.rs`, `wireguard_general.rs`,
  `wireguard_service.rs`, and the UI tests.

**Interfaces:**
- Consumes: Task 1's models, lab and masks.
- Produces: `wireguard::routes`, which Tasks 3 and 4 add to.
- Produces: `client.rs`'s `fn link_peer(doc, peer: &str, servers: &[String])`, which
  Task 3's add-builder calls.

- [ ] **Step 1: Write the failing tests:**
  - `the_server_controller_answers_like_php_in_sequence`, `the_client_controller_…`,
    `the_general_controller_…` and `the_wireguard_service_answers_like_php_in_sequence`.
    They come from the `http.sh wireguard_server_`, `wireguard_client_`,
    `wireguard_general_` and `wireguard_service_` recordings over the lab and cover:
    - every action above, with the model's messages for a bad name, key, tunnel address,
      port and keepalive;
    - the duplicate public key (`UniqueConstraint` with endpoint address and port);
    - a gateway without disable routes (`DependConstraint`);
    - reconfigure with WireGuard on and off, with the configd calls in order;
  - `peer_links_answer_as_php_does` (Review Focus 1);
  - `wireguard_keys_stay_out_of_configd_and_logs` (Review Focus 2);
  - `hostile_wireguard_ids_answer_as_php_does` (Review Focus 5);
  - in the UI: `the_instances_tab_generates_a_key_pair_into_the_dialog`,
    `the_peers_grid_filters_by_instance` and `apply_saves_the_switch_then_reconfigures`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Parity:** `#instances` and `#peers` and their calls in
  `tools/parity/sets/vpn.json`, with `--verify-config`. Expected: match. Then run
  `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "WireGuard: Instances, Peers and the service".

### Task 3: The peer generator

**Files:**
- Modify `crates/ferrowall-api/src/wireguard/client.rs`:
  - `getClientBuilder`: the base's `get` of a new peer, as `configbuilder`;
  - `addClientBuilder`: the peer added to `configbuilder.server` through `link_peer`, then
    the base's `set` as `configbuilder`;
  - `getServerInfo/<uuid>`: GET only; `endpoint`, `peer_dns`, `mtu` and `pubkey`, plus
    `address`, the first free address of each family through `cidr_range`
    (Architecture), joined with `,`.
- Create `ui/src/views/wireguard/peer_generator.tsx` from the volt's config builder and
  `dialogConfigBuilder.xml`:
  - choosing an instance fetches `get_server_info` and fills the address, DNS and
    endpoint;
  - the config text is built as `configbuilder_update_config()` builds it, line by line,
    with its QR code from `ui/src/qr.ts`;
  - Store and generate next posts the peer, remaps `tunneladdress` errors to `address`,
    saves the instance's `endpoint` and `peer_dns` when they changed, then starts a new
    peer with a fresh key pair and `0.0.0.0/0,::/0`.
- Test: `tests/http/wireguard_builder.rs` and the UI test.

**Interfaces:**
- Consumes: Task 2's `link_peer` and routes.
- Produces: `cidr_range(cidr: &str) -> Box<dyn Iterator<Item = IpAddr>>` (empty for a
  malformed CIDR).

- [ ] **Step 1: Write the failing tests:**
  - `the_peer_generator_answers_like_php_in_sequence`, from the `http.sh
    wireguard_builder_` recordings: get, a store into `lab_wg_a`, a store PHP refuses, the
    instance's endpoint saved, and `get_server_info` before and after;
  - `server_info_answers_as_php_does` (Review Focus 3), its cases recorded through the
    stock API on throwaway instances;
  - `cidr_range_iterates_as_php_does`: `/24`, `/31`, `/32`, `/126` and `/64` (the first
    five), compared with `Util::cidrRangeIterator()` output recorded by a guest snippet;
  - in the UI: `the_generator_builds_the_config_and_its_qr_code` (exact text for a fixed
    key, address, DNS, MTU, PSK and keepalive) and `store_remaps_the_address_error`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Parity:** `#configbuilder` and its calls, with `--verify-config`. Expected:
  match. Then run `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "WireGuard: the peer generator".

### Task 4: Status and the log

**Files:**
- Modify `crates/ferrowall-api/src/wireguard/service.rs` with `show`: configd's
  `records`, each with:
  - `name`, from the device and public key;
  - `latest-handshake-age` and `latest-handshake-epoch` (`Y-m-d H:i:s` in the box's
    timezone), or null when there has been no handshake;
  - `peer-status`;
  - `ifname`.
  Then the `type` filter, and the base's recordset search. The clock comes in as a
  parameter of `fn show_records(records, …, now: i64)`, so the test fixes it.
- Create `ui/src/views/wireguard/diagnostics.tsx` from `diagnostics.volt`:
  - the formatters (bytes, epoch, seconds, the status icon with its Online, Stale and
    Offline titles);
  - the type filter;
  - no selection.
  Register it for `/ui/wireguard/diagnostics/`. Add `wireguard` to `SYSTEM_LOGS` if the
  log isn't matched yet.
- Modify `tools/parity/src/masks.js`'s `API_LIVE` for `show`'s live values (handshake
  times and ages, transfer counters, endpoints' source ports).
- Test: `tests/http/wireguard_show.rs` and the UI test.

- [ ] **Step 1: Write the failing tests:**
  - `the_show_answer_matches_php_in_sequence`, from the `http.sh wireguard_show_`
    recordings over the running lab (live values masked): all records, each type, a
    search phrase and a sort;
  - `show_answers_as_php_does` (Review Focus 4), its odd records answered by a fake
    configd and PHP's answers taken through a guest wrapper around `wg_show.py`, as part
    2's `ipsec_seed.sh status` did;
  - in the UI: `the_status_page_shows_online_stale_and_offline` and
    `the_type_filter_reloads_the_grid`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Parity:** the Status page, the log and their calls. Expected: match. Then
  run `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "WireGuard: Status and the log".

### Task 5: The VPN area's parity, and the record

**Files:**
- Modify `README.md`: Status gets VPN done, with the area's results.
- Modify `PORT.md`, if any action list changed.

- [ ] **Step 1: Seed a fresh throwaway** as part 2's Task 7 did, with WireGuard added. Run
  `scratch.sh reset`, then `ipsec_seed.sh` (seed) and `ipsec_seed.sh lab`,
  `openvpn_seed.sh lab` and `wireguard_seed.sh lab`, so all three labs are in one config.
  Install the helpers (`sh port/test/configure.sh`), start each area (`ipsec_seed.sh start`
  and `ipsec_seed.sh status`, `openvpn_seed.sh start`, `wireguard_seed.sh start`), and deploy this
  build.
- [ ] **Step 2: Run `bin/parity.mjs`** over the 25 VPN pages in `pages.json` (OpenVPN 6,
  IPsec 13, WireGuard 6), then `--self-check`. Expected: match, and every change is
  detected.
- [ ] **Step 3: Run `bin/api.mjs --set sets/vpn.json --verify-config`.** Expected: every
  call of all three parts matches, and `config.xml` is unchanged.
- [ ] **Step 4: Run `bin/menu.mjs`** as `root`, `limited` and `deutsch`. Expected: 0
  differences.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Parity: VPN" with the run's results. Push, then run
  `scratch.sh reset`.
