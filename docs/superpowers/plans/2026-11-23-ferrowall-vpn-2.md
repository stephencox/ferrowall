# ferrowall VPN, part 2: IPsec: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The VPN menu's IPsec pages work in ferrowall as in the stock GUI, with the same API
answers and the same writes to `config.xml`:
- Connections (`/ui/ipsec/connections`: connections, their locals, remotes and children,
  the pools tab, IPsec's enable switch, Apply);
- Pre-Shared Keys (`/ui/ipsec/pre_shared_keys`), Key Pairs (`/ui/ipsec/key_pairs`, with
  key generation);
- Mobile & Advanced Settings (`/ui/ipsec/connections/settings`, with the swanctl.conf
  view);
- Virtual Tunnel Interfaces (`/ui/ipsec/vti`), the legacy Tunnels view
  (`/ui/ipsec/tunnels`: phase 1 and 2 entries, their toggle and delete, the legacy apply);
- Status Overview (`/ui/ipsec/sessions`), Lease Status (`/ui/ipsec/leases`), SAD
  (`/ui/ipsec/sad`), SPD (`/ui/ipsec/spd`, with the manual SPD entries);
- the IPsec log (`/ui/diagnostics/log/core/ipsec`), if it isn't already matched.

VPN comes in three plans:
- Part 1: OpenVPN (done, `rebuild` at 35570e8).
- **Part 2 (this plan): IPsec.**
- Part 3: WireGuard and the area's parity run. Instances, Peers, the config builder and
  Diagnostics, on the Wireguard General, Server and Client models; then every VPN page.

**Architecture:** As VPN part 1 (`2026-11-22-ferrowall-vpn-1.md`, Architecture):
- **Twins by path.**
  - `IPsec/Api/<Name>Controller.php` → `crates/ferrowall-api/src/ipsec/<name>.rs`
    (`PreSharedKeysController` → `pre_shared_keys.rs`, `ManualSpdController` →
    `manual_spd.rs`, `LegacySubsystemController` → `legacy_subsystem.rs`).
  - `IPsec/FieldTypes/*` → `crates/ferrowall-model/src/fields/ipsec/` (where
    `charon_log_level_field.rs` already is); `Swanctl.php`'s and `IPsec.php`'s own code →
    `crates/ferrowall-model/src/ipsec.rs`.
  - Volt views → `ui/src/views/ipsec/<name>.tsx`, each registered in `ui/src/pages.ts`.
- **Every page reaches the system through configd**, as its PHP does: `ipsec list
  status|leases|spd|sad|legacy_vti`, `ipsec get swanctl`, `ipsec connect|disconnect
  '<id>'`, `ipsec spddelete|saddelete '<id>'`, `ipsec reload`, and the service base's
  `template reload OPNsense/IPsec`, `ipsec start|stop|restart|status`, `interface invoke
  registration`, `filter reload`.
- **Keys are parsed and made by PHP's OpenSSL**, through an eighth port helper,
  `port/files/ferrowall-ipsec.php` (Task 2). `IPsec::performValidation()` parses each changed
  key pair (`parseCryptographicKey()`: the key's type, size, the SHA1 fingerprint of its
  public key, OpenSSL's own error text) and `genKeyPairAction()` makes RSA and EC keys;
  ferrowall would otherwise need new crypto crates and OpenSSL's messages word for word. The
  input is a 0600 JSON file, as the Trust and OpenVPN helpers' are, so no private key is
  ever a configd argument or a log line.
- **A validation that changes the model.** `IPsec::performValidation()` writes `keySize`
  and `keyFingerprint` into each changed key pair. ferrowall's `Model::perform_validation`
  is `&self`, so this plan adds a derive step: `Model::derive(&mut self, ctx, full)`, which
  runs `model_rules::derive(class, &mut root, ctx, full)` and which the controller base's
  `validate` and `save` paths call before validating, where PHP's `validate()` and
  `serializeToConfig()` each run `performValidation()`.

**Tech Stack:** As the System plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 8
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`, part 2 of 3.

## Global Constraints

- **Everything in VPN part 1's Global Constraints applies**, including:
  - no `unsafe`, `#[allow]`, `#[expect]`, `eslint-disable`, `ts-ignore` or other lint
    bypass (shellcheck directives included);
  - the commit author and trailer, pushes as `stephencox`;
  - the reference VM is not written to, and recordings are made only on the throwaway;
  - the PHP is the authority, never made-up data;
  - each page is compared with the stock GUI before its commit;
  - user input reaches configd only as quoted parameters;
  - nothing on the throwaway downloads, and nothing cuts the recorder's own connection.
- **CI runs locally:** every task's last check is `sh tools/ci-local.sh` (rust, parity, ui,
  freebsd), and a push follows only its pass. GitHub Actions' quota is spent.
- **No secret reaches the repo, a configd argument or a log.** This area holds them:
  pre-shared keys (`preSharedKey.Key`, any text), key pairs' private keys, generated keys,
  and swanctl.conf's `secret = …` lines (`connections/swanctl`).
  - The recorders mask each PSK value as `masked-psk`, each PEM block as part 1 does, and
    each swanctl.conf `secret = …` value as `masked-psk`.
  - **The key guards are hardened** (part 1's deferred minor): `record.sh`'s `no_keys`
    refuses, besides what it refuses today, a WireGuard-form key (44 base64 characters
    ending in `=`), and any value listed in the lab's secrets file
    `~/vm/opn-26.7/ipsec_lab.secrets` (0600, never in the repo), which the seed writes.
- **The lab's IPsec on the throwaway** (Task 1's seed) carries no real traffic:
  - a loopback device `lo1`, assigned as `LABIPSEC`, with `192.0.2.1/32` and an IP alias
    `192.0.2.2/32` (TEST-NET-1);
  - connection `lab_ipsec_a` (192.0.2.1 → 192.0.2.2, PSK, a child with traffic selectors
    `198.51.100.1/32` ↔ `198.51.100.2/32`, started) and its mirror `lab_ipsec_b`, so charon
    connects to itself and Status, SAD and SPD have entries of their own;
  - a pool `lab_pool` (`198.51.100.128/28`), a manual SPD on `lab_ipsec_a`'s child, a
    disabled VTI, an RSA and an EC key pair, a PSK, and a certificate-matching remote on a
    lab CA (`lab_ipsec_ca`, `lab_ipsec_cert`);
  - legacy entries written into `config.xml` by the seed (26.7 has no page that makes
    them): a disabled phase 1 (`ikeid` 1) with a tunnel phase 2, a route-based one and one
    with `spd`, for the Tunnels view, the legacy VTIs and the SPD field's static items;
  - no traffic selector, pool or VTI touches LAN's subnet; `vtnet0` is never used.
  - If charon won't bring `lab_ipsec_a` up against itself, rule it in the ledger and record
    Status with the connections down (real answers with no SAs); never write an answer.
- **After a session that started IPsec or reconfigured it, run `scratch.sh reset`.**
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md` (re-read the file before
  writing; another session edits it). Ported as PHP has it unless a ruling says otherwise.
  Two to check on the throwaway first: `ConnnectionField`'s and `PoolsField`'s static caches
  (a second `Swanctl` in one request sees the first's children and pools), and
  `IPsecProposalField`'s label `aes128gcm16-sha512curve25519` (a missing dash).

## Review Focus

1. **Key pairs that don't parse or don't match.** Covered: a public key that isn't PEM, a
   private key that isn't, a DSA key ("Unsupported OpenSSL key type"), a private key of
   another pair ("This private key does not belong to the given public key."), an empty
   private key beside a good public key, and an unchanged pair on another field's save
   (not reparsed). Each gives PHP's message on PHP's field, and `keySize` and
   `keyFingerprint` stored as PHP stores them (0 and "" when the public key fails). Pinned
   in Task 2 (`ipsec_key_pairs_match_php`).
2. **Secrets kept out of everything but the config and their own answers.** Covered: a
   PSK's value, a key pair's private key, a generated key and swanctl.conf's secrets are
   in no configd argument (the fake configd's log holds none), in no ferrowall log line, and
   the helper's input file is 0600 and removed on every path, a failing parse included.
   Pinned in Task 2 (`a_key_pair_keeps_its_private_key_out_of_configd_and_logs`) and
   Task 3 (`the_swanctl_answer_is_never_logged`).
3. **Connections with their children.** Covered: deleting a connection removes its locals,
   remotes and children and nothing else; a copy (`fetchmode=copy`, `org_uuid`) copies
   them only when the new connection has none; `get_local`/`get_remote`/`get_child` with
   `?connection=` select it; a search filtered by connection; the connection grid's
   `local_ts` and `remote_ts` from its enabled children, deduplicated (`ConnnectionField`).
   Pinned in Task 3 (`connection_copies_and_deletes_answer_as_php_does`).
4. **Hostile and loose ids.** Covered: `connect`, `disconnect`, `sad/delete`, `spd/delete`
   with spaces, `;`, `'` or `../` reach configd as one quoted parameter;
   `tunnel/toggle_phase1/1abc` toggles ikeid 1 as PHP's `intval()` does, while
   `del_phase2/1abc` and an out-of-range seqid answer `not_found`; a GET where PHP wants a
   POST answers `failed` and changes nothing. Pinned in Task 5
   (`legacy_ids_answer_as_php_does`) and Task 6 (`hostile_status_ids_reach_configd_quoted`).
5. **Status with nothing running, and with configd down.** Covered: no connection up, a
   connection with no `sas`, a legacy phase 1 beside MVC connections (the `con<ikeid>`
   name), SAD and SPD records with an unknown reqid (ikeid and descriptions null),
   `leases/pools` with nothing loaded (`{"pools": []}`), and configd answering nothing for
   each list. Pinned in Task 6 (`status_without_sas_answers_as_php_does`).

---

### Task 1: The Swanctl field types and model, the seed, and the key guards

**Files:**
- Create in `crates/ferrowall-model/src/fields/ipsec/`, each the twin of
  `IPsec/FieldTypes/<Name>.php`: `connnection_field.rs` (PHP's spelling), `ikeaddress_field.rs`,
  `ipsec_proposal_field.rs` (the `Phase` property), `pools_field.rs`, `spd_field.rs`,
  `vti_field.rs` (static children from `ipsec list legacy_vti`, through `ctx.backend`);
  registered in `fields/ipsec/mod.rs`.
- Create `crates/ferrowall-model/src/ipsec.rs`: `pub const SWANCTL`, `pub const IPSEC`,
  `swanctl_validation()` (`Swanctl::performValidation()`: VTIs, SPDs, remotes), wired in
  `model_rules.rs`; `is_enabled()`. `getConfig()`, `getVtiDevices()` and
  `getUsedCertrefs()` aren't ported: no ported page calls them.
- Modify `tests/models.rs`: Swanctl leaves `UNPORTED`; the README's model count to 50 of 59
  (51 after Task 2).
- Create `tools/goldens/ipsec_seed.sh`, modes as `openvpn_seed.sh`'s (`seed`, `record`,
  `lab`, `start`, `combine`): the lab of Global Constraints through the stock GUI's API
  (the legacy entries by a guest PHP snippet), the secrets file, and
  `crates/ferrowall-model/testdata/xml/ipsec_lab.xml` masked. The unmasked copy is
  `~/vm/opn-26.7/ipsec_lab.private.xml` (0600).
- Create `tools/goldens/ipsec_rules.php` as `openvpn_rules.php`: Swanctl's validation over
  `ipsec_rules.cases.json`, recorded in `testdata/goldens/`.
- Modify `tools/goldens/record.sh` (`no_keys`, Global Constraints; the secrets file's path
  overridable for the test) and `http.sh` (the `masked-psk` masks), and document both in
  `tools/goldens/README.md`; create `tools/goldens/test_guards.sh` and call it from
  `tools/ci-local.sh`'s parity job.

**Interfaces:**
- Produces: Swanctl loads, validates and saves as PHP does, for Tasks 3–6.
- Produces: `ferrowall_model::ipsec::{SWANCTL, IPSEC, is_enabled(model: &Model) -> bool}`.

- [ ] **Step 1: Write the failing tests:**
  - `model_matches_php_for_every_loadable_core_model`, with Swanctl loading over the lab;
  - each new field type's cases in `tools/goldens/fields.php`, recorded, with its test in
    `tests/fields.rs` (the proposal lists of phase 1 and 2, the pools with `radius`, an
    `IKEAddressField` entry that's neither address, subnet nor domain);
  - `swanctl_validation_matches_php`: every case's messages, fields and order: a VTI with
    one address of a pair, mixed families in each pair, a legacy VTI (skipped); an SPD with
    both or neither of reqid and child; a remote with both certificates and authorities;
  - `tools/goldens/test_guards.sh`, run by ci-local's parity job: `no_keys` deletes a file
    holding a WireGuard-form key or a listed secret (a temporary secrets file), and keeps
    one holding `masked-psk`.
- [ ] **Step 2: Run them.** Expected: fail ("class OPNsense\IPsec\FieldTypes\ConnnectionField
  missing").
- [ ] **Step 3: Implement** each field from its PHP class, and the validation from Swanctl.php.
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Commit.** Message: "IPsec: the Swanctl field types and model, so Swanctl loads".

### Task 2: Key Pairs and Pre-Shared Keys

**Files:**
- Create: `port/files/ferrowall-ipsec.php`, the eighth port helper: `key <input>`
  (`parseCryptographicKey()` of `key` as `type`: `size` and `fingerprint`, or `message`,
  the exception's text) and `generate <input>` (`genKeyPairAction()` for `type` and
  `size`: its whole answer); its action in `actions_ferrowall.conf` with
  `allowed_groups:wheel`; its checks in `port/test/configure.sh`; its section in PORT.md.
- Modify `crates/ferrowall-model/src/model.rs` and `model_rules.rs`: `Model::derive` and
  `model_rules::derive` (Architecture); the controller base calls it.
- Modify `crates/ferrowall-model/src/ipsec.rs`: `key_pairs()`, the IPsec class's
  validation and derive, through the helper's `key` step (`trust::helper(ctx.backend,
  ctx.system.trust_dir(), "ipsec", "key", …)`), each changed key pair (keyType set) once
  per pass.
- Create: `crates/ferrowall-api/src/ipsec/{mod.rs, key_pairs.rs, pre_shared_keys.rs}`:
  `searchItem`, `getItem`, `addItem`, `setItem`, `delItem` for each, the key pairs'
  saves touching `/tmp/ipsec.dirty` (`SystemFiles`' tmp) as PHP's do, and `genKeyPair/<type>/
  <size>` (the size checks answered in Rust, the key from the helper).
- Create: `ui/src/views/ipsec/{key_pairs.tsx, pre_shared_keys.tsx}` from their volts and
  `dialogKeyPair.xml`/`dialogPSK.xml`, Generate filling both keys, Apply
  (`service/reconfigure`, Task 4's); registered in `pages.ts`.
- Modify `tests/models.rs`: IPsec leaves `UNPORTED_RULES`.
- Test: `tests/http/ipsec_key_pairs.rs`, `tests/http/ipsec_pre_shared_keys.rs`, the UI tests.

**Interfaces:**
- Consumes: Task 1's model and masks.
- Produces: `ipsec::routes(api: &mut Endpoints)`, called from `lib.rs`, which Tasks 3–6 add to;
  `Model::derive(&mut self, ctx: &Context, full: bool)`.

- [ ] **Step 1: Write the failing tests:**
  - `ipsec_key_pairs_match_php` (Review Focus 1), from `ipsec_rules.php`'s key cases, the
    helper's answers recorded from the throwaway (keys masked; the fake configd answers
    them by the masked input);
  - `the_key_pairs_controller_answers_like_php_in_sequence` and
    `the_pre_shared_keys_controller_answers_like_php_in_sequence`, from the `http.sh
    ipsec_keypairs_` and `ipsec_psk_` recordings: search, get, add, set, del, genKeyPair for
    rsa (no size, 1024, 4096, 999), ecdsa (256, 521, 999) and `dsa`;
  - `a_key_pair_keeps_its_private_key_out_of_configd_and_logs` (Review Focus 2);
  - `the_dirty_marker_is_touched_only_on_a_saved_key_pair`;
  - in the UI, `a_key_pair_is_generated_into_the_dialog` and `a_psk_is_saved`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`, and `sh port/test/configure.sh` on the throwaway.**
  Expected: every job ok; the helper's checks pass.
- [ ] **Step 5: Parity:** both pages and their calls in `tools/parity/sets/vpn.json`, with
  `--verify-config`. Expected: match. Then `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "IPsec: Key Pairs and Pre-Shared Keys".

### Task 3: Connections and pools

**Files:**
- Create: `crates/ferrowall-api/src/ipsec/connections.rs`, the twin of
  `ConnectionsController.php`: `searchConnection`, `getConnection` (`org_uuid`, a fresh
  uuid when new or `fetchmode=copy`), `setConnection` (the posted uuid when none in the
  path, and the copy of the original's locals, remotes and children when the target has
  none, saved unvalidated), `addConnection`, `toggleConnection`, `connectionExists`,
  `delConnection` (its locals, remotes and children first); the same five actions for
  locals, remotes and children (`?connection=` filtering the search and selecting the
  get's option); `isEnabled`, `toggle` (`ipsec.enable`, no dirty marker), `swanctl`.
- Create: `crates/ferrowall-api/src/ipsec/pools.rs`, the twin of `PoolsController.php`.
- Create: `ui/src/views/ipsec/connections.tsx` from `connections.volt`, `dialogConnection.xml`,
  `dialogLocal.xml`, `dialogRemote.xml`, `dialogChild.xml`, `dialogPool.xml`: the
  connections grid, its dialog with the locals, remotes and children grids shown once
  `connection_exists` says so, each dialog's `auth` showing its own fields, the pools tab,
  the enable switch, Apply; registered for `/ui/ipsec/connections`.
- Test: `tests/http/ipsec_connections.rs`, `tests/http/ipsec_pools.rs`, the UI test.

- [ ] **Step 1: Write the failing tests:**
  - `the_connections_controller_answers_like_php_in_sequence`, from the `http.sh
    ipsec_connections_` recordings over the lab: every action above, and the model's
    messages for a bad local, remote and child;
  - `connection_copies_and_deletes_answer_as_php_does` (Review Focus 3);
  - `the_pools_controller_answers_like_php_in_sequence`;
  - `the_swanctl_answer_is_never_logged` (Review Focus 2), and `swanctl` with configd
    answering an `error` (`failed` with its message);
  - in the UI, `the_connection_dialog_shows_its_children_once_saved` and
    `the_local_dialog_shows_the_fields_of_its_auth`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Parity:** `/ui/ipsec/connections` and its calls, with `--verify-config`.
  Expected: match. Then `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "IPsec: Connections and pools".

### Task 4: Mobile & Advanced Settings and the service

**Files:**
- Create: `crates/ferrowall-api/src/ipsec/settings.rs` (`get`: `general` and `charon` only;
  `set` from the base) and `service.rs` (`ApiMutableServiceControllerBase` with
  `general.enabled`, template `OPNsense/IPsec`, name `ipsec`, interface registration and
  firewall reload on, no forced restart).
- Create: `ui/src/views/ipsec/settings.tsx` from `settings.volt` and `forms/settings.xml`:
  the settings tabs, the swanctl.conf tab (`connections/swanctl`), Apply excluding the
  config tab as the volt does; registered for `/ui/ipsec/connections/settings`.
- Modify: `ui/src/pages.ts`'s `SYSTEM_LOGS` with `ipsec`, if the log isn't matched yet.
- Test: `tests/http/ipsec_settings.rs`, `tests/http/ipsec_service.rs`, the UI test.

- [ ] **Step 1: Write the failing tests:**
  - `the_settings_controller_answers_like_php_in_sequence`: get, a set with the charon
    tunables, a set PHP refuses (a bad passthrough network);
  - `the_ipsec_service_answers_like_php_in_sequence`: status, start, stop, restart,
    reconfigure with IPsec on and off, the configd calls each sends in order;
  - in the UI, `the_settings_page_saves_and_shows_swanctl_conf`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Parity:** the settings page, the IPsec log and their calls (a reconfigure).
  Expected: match. Then `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "IPsec: Mobile & Advanced Settings and the service".

### Task 5: VTIs, manual SPDs and the legacy Tunnels view

**Files:**
- Create: `crates/ferrowall-api/src/ipsec/{vti.rs, manual_spd.rs}` (the base's six actions
  each), `tunnel.rs` (the twin of `TunnelController.php`: `searchPhase1`, `searchPhase2`
  with `ikeid`, `delPhase1`, `togglePhase1`, `delPhase2`, `togglePhase2`, `toggle`, each
  POST-only, writing the legacy `<ipsec>` section and the dirty marker as PHP does) and
  `legacy_subsystem.rs` (`status`, `applyConfig`: `ipsec reload`, `OK` clearing the
  marker).
- Create: `ui/src/views/ipsec/{vti.tsx, tunnels.tsx}` from their volts and `dialogVTI.xml`:
  the tunnels view's phase 1 grid with each entry's phase 2 grid, the enable switch, the
  legacy apply bar shown while dirty; registered for `/ui/ipsec/vti` and `/ui/ipsec/tunnels`.
  (The manual SPD grid lives on the SPD page, Task 6.)
- Test: `tests/http/ipsec_vti.rs`, `tests/http/ipsec_tunnel.rs`, the UI tests.

- [ ] **Step 1: Write the failing tests:**
  - `the_vti_controller_answers_like_php_in_sequence` (the lab's VTI and the legacy one,
    read-only, with `origin`) and `the_manual_spd_controller_answers_like_php_in_sequence`;
  - `the_tunnel_controller_answers_like_php_in_sequence`, from the lab's legacy entries:
    both searches (all, one ikeid, an unknown one), each toggle with and without
    `enabled`, each delete, the config written each time;
  - `legacy_ids_answer_as_php_does` (Review Focus 4);
  - in the UI, `the_tunnels_view_lists_each_phase1s_phase2s` and
    `the_apply_bar_shows_while_dirty`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Parity:** both pages and their calls, with `--verify-config`. Expected: match.
  Then `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "IPsec: VTIs, manual SPDs and the Tunnels view".

### Task 6: The Status pages

**Files:**
- Create: `crates/ferrowall-api/src/ipsec/{sessions.rs, leases.rs, sad.rs, spd.rs}`, the
  twins of their controllers: `sessions/searchPhase1` (the descriptions of legacy phase 1s
  and MVC connections, `ikeid` from a uuid or `con<ikeid>`, the child SAs' counters summed,
  `install-time` the largest), `searchPhase2` (`id`, the reqid's or child's descriptions,
  arrays joined with ` , `), `connect`, `disconnect`; `leases/search` (the `pool` filter)
  and `pools`; `sad` and `spd` `search` (legacy then MVC reqids) and `delete`.
- Create: `ui/src/views/ipsec/{sessions.tsx, leases.tsx, sad.tsx, spd.tsx}` from their
  volts: sessions with each connection's phase 2 detail and connect/disconnect, the pool
  picker, the SAD and SPD grids with delete, and the SPD page's manual SPD tab with Apply;
  registered for their routes.
- Modify: `tools/parity/src/masks.js`'s `API_LIVE` with the status answers' live values
  (bytes, packets, times, SPIs, ports), as part 1 masked OpenVPN's.
- Test: `tests/http/ipsec_sessions.rs`, `ipsec_leases.rs`, `ipsec_sad.rs`, `ipsec_spd.rs`,
  the UI tests.

- [ ] **Step 1: Write the failing tests:**
  - `the_status_controllers_answer_like_php_in_sequence`, from the `http.sh ipsec_status_`
    recordings over the running lab (live values masked as `API_LIVE` masks them): each
    search, a disconnect and connect of `lab_ipsec_a`, a SAD and an SPD delete;
  - `status_without_sas_answers_as_php_does` (Review Focus 5);
  - `hostile_status_ids_reach_configd_quoted` (Review Focus 4);
  - in the UI, `the_sessions_page_shows_a_connections_phase2s_and_disconnects` and
    `the_leases_page_filters_by_pool`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Parity:** the four pages and their calls. Expected: match. Then
  `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "IPsec: the Status pages".

### Task 7: The part's parity, and the record

**Files:**
- Modify: `README.md` (Status: VPN part 2 done, the model count 51 of 59) and PORT.md.

- [ ] **Step 1: Seed a fresh throwaway**: `scratch.sh reset`, `ipsec_seed.sh seed`, the
  helpers installed, IPsec reconfigured so `lab_ipsec_a` is up, and deploy this build.
- [ ] **Step 2: Run `bin/parity.mjs`** over the IPsec pages in `pages.json` (the ten
  pages and the log), then `--self-check`. Expected: match, and every change detected.
- [ ] **Step 3: Run `bin/api.mjs --set sets/vpn.json --verify-config`.** Expected: every call
  matches (part 1's included), and `config.xml` is unchanged.
- [ ] **Step 4: Run `bin/menu.mjs`** as `root`, `limited` and `deutsch`. Expected: 0
  differences.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Parity: VPN part 2" with the run's results. Push, then
  `scratch.sh reset`.
