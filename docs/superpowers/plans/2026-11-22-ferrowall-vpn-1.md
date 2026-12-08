# ferrowall VPN, part 1: OpenVPN: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The VPN menu's OpenVPN pages work in ferrowall as in the stock GUI, with the same
API answers and the same writes to `config.xml`:
- Instances (`/ui/openvpn/instances`: the instances, the static keys, key generation);
- Client Specific Overrides (`/ui/openvpn/client_overwrites`);
- Client Export (`/ui/openvpn/export`);
- Connection Status (`/ui/openvpn/status`: sessions, routes, a session's kill, a
  service's start, stop and restart);
- the OpenVPN log (`/ui/diagnostics/log/core/openvpn`), if it isn't already matched.

26.7 has no VPN legacy pages: the whole area is MVC. It comes in three plans, each written
when the one before it is done:
- **Part 1 (this plan): OpenVPN.**
- **Part 2: IPsec.** Connections (with their children, locals, remotes and pools),
  Pre-Shared Keys, Key Pairs, Advanced Settings, Virtual Tunnel Interfaces, the legacy
  Tunnels view, and the Status pages (Overview/Sessions, Leases, SAD, SPD), on the IPsec
  and Swanctl models.
- **Part 3: WireGuard and the area's parity run.** Instances, Peers, the config builder and
  Diagnostics, on the Wireguard General, Server and Client models; then every VPN page.

**Architecture:** As the Firewall plans (`2026-11-21-ferrowall-firewall-1.md`,
Architecture), which this plan extends:
- **Twins by path.**
  - `OpenVPN/Api/<Name>Controller.php` → `crates/ferrowall-api/src/openvpn/<name>.rs`
    (`ClientOverwritesController` → `client_overwrites.rs`).
  - `OpenVPN/FieldTypes/*` → `crates/ferrowall-model/src/fields/openvpn/`; the model's own
    code (`performValidation()`, `getOverwrite()`, `usedVPNIds()`, `isEnabled()`,
    `serverDevices()`, `getInstanceById()`) → `crates/ferrowall-model/src/openvpn.rs`.
  - Volt views → `ui/src/views/openvpn/<name>.tsx`, each registered in `ui/src/pages.ts`.
- **Every page reaches the system through configd**, as its PHP does: `openvpn
  connections`, `openvpn kill`, `openvpn genkey`, `openvpn configure`, `service
  start|stop|restart openvpn <id>`, `interface invoke registration`, `interface list
  ifconfig`.
- **Certificates are read through the Trust helper's `parse` step**
  (`port/files/ferrowall-trust.php`), as `Trust\Store::getCertificate()` reads them: the subject, the
  CA chain, `is_server`.
- **Client Export's download is PHP's own exporters**, run by a seventh port helper,
  `port/files/ferrowall-openvpn.php` (Task 5): `ExportFactory` and its providers (plain
  `.ovpn`, the archive with its PKCS#12, Viscosity) build files with the client's private
  key, a PKCS#12 password and zip archives, which ferrowall would otherwise have to rebuild
  byte for byte with new crates. The helper's input is a 0600 JSON file, as the Trust
  helper's is, so no key or password is ever a configd argument or a log line.

**Tech Stack:** As the System plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 8
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`, part 1 of 3. Firewall
(parts 1–3, branch `rebuild` at 9729291) is done.

## Global Constraints

- **Everything in the Firewall plans' Global Constraints applies**, including:
  - no `unsafe`, `#[allow]`, `#[expect]`, `eslint-disable`, `ts-ignore` or other lint
    bypass (shellcheck directives included);
  - the commit author and trailer, pushes as `stephencox`;
  - the reference VM is not written to, and recordings are made only on the throwaway;
  - the PHP is the authority, never made-up data;
  - each page is compared with the stock GUI before its commit;
  - user input reaches configd only as quoted parameters;
  - nothing on the throwaway downloads, and nothing cuts the recorder's own connection.
- **CI runs locally:** GitHub Actions' quota is spent, so a run there proves nothing. Every
  task's last check is `sh tools/ci-local.sh` (all four jobs: rust, parity, ui, freebsd,
  the last with `--version` on the throwaway when it is up), and a push follows only its
  pass. Report its result, not GitHub's.
- **No secret reaches the repo, a configd argument or a log.** This area makes them: static
  keys, TLS keys and token secrets (`openvpn genkey`), the export's client private key and
  PKCS#12 password.
  - The recorders replace every key block (`-----BEGIN … -----` to `-----END … -----`) and
    every `genkey` answer with `<key>`, and refuse to write a file that still holds one, as
    `legacy.sh` refuses `PRIVATE KEY` today. The tests replay against the same masks.
  - An export download is recorded as its file name, type and, for text, its content with
    the keys masked; for an archive, its member names and sizes.
  - The lab's CA, certificates and keys are made on the throwaway and never copied out.
- **The lab's OpenVPN on the throwaway** (Task 1's seed) carries no real traffic:
  - one server on UDP port 1195, its tunnel networks in TEST-NET-3 (`203.0.113.0/24`) and
    `2001:db8:1195::/64`;
  - one client of that server at `127.0.0.1:1195`, so Status has a session and a route of
    its own;
  - a tap server with a bridge pool, disabled, for the tap checks;
  - every instance on LAN or loopback only; `vtnet0` is never a bridge member.
- **After a session that started OpenVPN or reconfigured it, run `scratch.sh reset`.**
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md` (re-read the file before
  writing; another session edits it). Ported as PHP has it unless a ruling says otherwise.

## Review Focus

1. **Instance settings that conflict.** Covered: a client with no remote; a username
   without a password and the reverse; neither a certificate nor a CA; a tun server with no
   tunnel network, or an IPv4 one with a bad prefix; a tap server's gateway without a pool,
   a pool that isn't two IPv4 addresses, or one outside its subnet; client certificate
   verification without a certificate; no verification and no authentication mode;
   username-as-CN without authentication; the token, renegotiation and token secret rules;
   port sharing over UDP; keepalive's timeout under twice the interval; DCO (`ovpn`) with
   TCP, fragment or fast-io; fast-io without UDP. Each gives PHP's message on PHP's field,
   in PHP's order. Pinned in Task 1 (`openvpn_validation_matches_php`).
2. **A certificate that changes under an instance.** Covered: an instance whose
   certificate's CA is missing ("Unable to locate a CA for this certificate."), a
   certificate deleted from Trust while an instance uses it, and an export for a server
   whose certificate is gone. PHP's answer each time; the export of a missing client
   certificate is the UserException "Client certificate not found". Pinned in Task 1
   (`a_missing_ca_is_reported_as_php_reports_it`) and Task 5
   (`an_export_without_its_certificate_answers_as_php_does`).
3. **Secrets kept out of everything but the config and the download.** Covered: genkey's
   answer, a static key, the export's private key and PKCS#12 password are never in a
   configd argument (the fake configd's log of what was sent holds none), never in
   ferrowall's log, and the helper's input file is 0600 and removed on every path,
   including a failing export. Pinned in Task 2 (`a_generated_key_is_never_a_configd_argument`)
   and Task 5 (`an_export_keeps_its_secrets_out_of_configd_and_logs`).
4. **Hostile ids and session ids.** Covered: `start_service`, `stop_service` and
   `restart_service` with an id holding spaces, `;`, `'` or `../`; `kill_session` with a
   server id and a session id the same; `download` and `accounts` with an unknown vpnid
   and a certref of another server's CA. Each reaches configd as one quoted parameter (or
   not at all where PHP doesn't ask), and answers as PHP does. Pinned in Task 4
   (`hostile_service_ids_reach_configd_quoted`) and Task 5
   (`hostile_export_requests_answer_as_php_does`).
5. **Status with nothing running, and with configd down.** Covered: no instance running
   (the enabled ones listed without stats, PHP's `service_id`), a legacy
   `openvpn-server` section in the config beside the MVC instances, every record given
   every key, and configd answering nothing for `openvpn connections` (an empty list, as
   `?? []` makes it). Pinned in Task 4 (`status_without_running_instances_answers_as_php_does`).

---

### Task 1: The OpenVPN field types and model, and the seed

**Files:**
- Create in `crates/ferrowall-model/src/fields/openvpn/`, each the twin of
  `OpenVPN/FieldTypes/<Name>.php`: `instance_field.rs`, `open_vpn_server_field.rs`,
  `vpn_id_field.rs`, `remote_host_field.rs`; registered in `fields/mod.rs` for
  `OPNsense\OpenVPN`.
- Create `crates/ferrowall-model/src/openvpn.rs`: `performValidation()` (Review Focus 1, 2),
  wired in `model_rules.rs`, and `getOverwrite()`, `usedVPNIds()`, `isEnabled()`,
  `serverDevices()` and `getInstanceById()`, which Tasks 3–5 use. The CA lookup for a
  certificate goes through the Trust helper's `parse` step.
- Modify `tests/models.rs`: OpenVPN leaves `UNPORTED` (Export already loads), the expected
  count follows, and the README's model count with it (49 of 59).
- Create `tools/goldens/openvpn_seed.sh`. Through the stock GUI's own API on the throwaway:
  - a CA `lab_ovpn_ca`, a server certificate `lab_ovpn_server`, a client certificate
    `lab_ovpn_user` whose common name is a local user `lab_ovpn_user`, and a certificate of
    another CA (`lab_other_ca`, `lab_other_cert`);
  - the server, the client and the disabled tap server of Global Constraints;
  - a static key (`tls-crypt`) used by the server and the client;
  - a client specific override for `lab_ovpn_user`;
  - an export preset for the server;
  then copies their sections into `crates/ferrowall-model/testdata/xml/openvpn_lab.xml`
  (the Trust `<ca>` and `<cert>` items, `<system><user>` for the user, `OPNsense/OpenVPN`)
  with every key block masked for the repository, as Global Constraints say. A `seed`
  mode puts the unmasked sections back on the throwaway from its own config snapshot, for
  the later tasks' recordings.
- Create `tools/goldens/openvpn_rules.php`, as Firewall part 2's `firewall_rules.php`: the
  model's validation over cases (`openvpn_rules.cases.json`) and its helpers'
  answers over the lab, recorded in `crates/ferrowall-model/testdata/goldens/`.
- Re-record `record.sh models` and `record.sh fields` with the lab present.

**Interfaces:**
- Produces: the OpenVPN model loads, validates and saves as PHP does, for Tasks 2–5.
- Produces: `ferrowall_model::openvpn::{instance_by_id(ctx, vpnid) -> Option<Map<String,
  Value>>, used_vpn_ids(ctx) -> Vec<String>, overwrite(ctx, server_uuid, common_name) ->
  Value, server_devices(ctx) -> Vec<(String, String)>, is_enabled(ctx) -> bool}`.

- [ ] **Step 1: Write the failing tests:**
  - `model_matches_php_for_every_loadable_core_model`, with OpenVPN loading;
  - each new field type's cases in `tools/goldens/fields.php`, recorded, with its test in
    `tests/fields.rs`;
  - `openvpn_validation_matches_php` (Review Focus 1): every case's messages, fields and
    order from `openvpn_rules.validate.json`;
  - `a_missing_ca_is_reported_as_php_reports_it` (Review Focus 2);
  - `openvpn_helpers_match_php`: `getInstanceById()` for the server, the client, a legacy
    `openvpn-server` vpnid and an unknown one; `usedVPNIds()`; `serverDevices()`;
    `getOverwrite()` for the override's user and a stranger.
- [ ] **Step 2: Run them.** Expected: fail ("class OPNsense\OpenVPN\FieldTypes\OpenVPNServerField
  missing").
- [ ] **Step 3: Implement** each field from its PHP class, and the model's code from OpenVPN.php.
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Commit.** Message: "OpenVPN: the field types and model, so OpenVPN loads".

### Task 2: Instances and static keys

**Files:**
- Create: `crates/ferrowall-api/src/openvpn/{mod.rs, instances.rs}`, the twin of
  `OpenVPN/Api/InstancesController.php`: `search`, `get`, `add`, `set`, `del`, `toggle`;
  the static keys' `searchStaticKey`, `getStaticKey`, `addStaticKey`, `setStaticKey`,
  `delStaticKey`; `genKey` (the five types, else `unknown key type`; `openvpn genkey
  '<type>'`, its answer trimmed).
- Create: `ui/src/views/openvpn/instances.tsx`: the instances grid and its dialog from
  `forms/dialogInstance.xml` (the role, device type and mode showing their fields as the
  volt's script shows them), the static keys tab and its dialog with Generate, and Apply
  (`service/reconfigure`, Task 4's), registered for `/ui/openvpn/instances`.
- Create: `tools/parity/sets/vpn.json`, which grows with each task.
- Test: `tests/http/openvpn_instances.rs` and the UI tests.

**Interfaces:**
- Consumes: Task 1's model.
- Produces: `openvpn::routes(api: &mut Endpoints)`, called from `lib.rs`'s `endpoints()`,
  which Tasks 3–5 add to.

- [ ] **Step 1: Write the failing tests:**
  - `the_instances_controller_answers_like_php_in_sequence`, replaying the `http.sh
    openvpn_instances_` recordings: search, get (stored, new), add of a server and a
    client, set, toggle, del, each static key action, genKey of each type and of an unknown
    one (answers masked as Global Constraints say);
  - `a_generated_key_is_never_a_configd_argument` (Review Focus 3): what the fake configd
    was sent is `openvpn genkey 'tls-crypt'` alone, and the key is in no log line;
  - in the UI, `the_instance_dialog_shows_the_fields_of_its_role_and_type` and
    `a_static_key_is_generated_into_the_dialog`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Parity:** `/ui/openvpn/instances` and its calls in `sets/vpn.json` with
  `--verify-config`. Expected: match. Then `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "OpenVPN: Instances and static keys".

### Task 3: Client Specific Overrides

**Files:**
- Create: `crates/ferrowall-api/src/openvpn/client_overwrites.rs`, the twin of
  `ClientOverwritesController.php`: `search`, `get`, `add`, `set`, `del`, `toggle`.
- Create: `ui/src/views/openvpn/client_overwrites.tsx` from `cso.volt` and
  `forms/dialogCSO.xml`, registered for `/ui/openvpn/client_overwrites`.
- Test: `tests/http/openvpn_client_overwrites.rs` and the UI test.

- [ ] **Step 1: Write the failing tests:**
  - `the_client_overwrites_controller_answers_like_php_in_sequence`, from the `http.sh
    openvpn_cso_` recordings: search, get, add (with each server, and with none), set,
    toggle, del, and each of the model's messages for an override;
  - in the UI, `the_override_dialog_lists_the_servers_and_saves`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Parity:** `/ui/openvpn/client_overwrites` and its calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "OpenVPN: Client Specific Overrides".

### Task 4: Connection Status and the service

**Files:**
- Create: `crates/ferrowall-api/src/openvpn/service.rs`, the twin of
  `ServiceController.php`: `searchSessions` and `searchRoutes` (`openvpn connections
  client,server`, the `type` filter, the configs' descriptions, a client's sessions as
  rows of their own with `id` `<vpnid>_<real_address>`, the enabled instances that aren't
  running, every record given every key), `killSession` (`openvpn kill`),
  `startService`, `stopService`, `restartService` (`service start|stop|restart openvpn
  '<id>'`), and `reconfigure` (`openvpn configure`, then `interface invoke
  registration`).
- Create: `ui/src/views/openvpn/status.tsx` from `status.volt`: the sessions and routes
  grids, the kill and service buttons, the `#search=` the log links use, registered for
  `/ui/openvpn/status`.
- Modify: `ui/src/pages.ts`'s `SYSTEM_LOGS` with `openvpn`, if the log isn't matched yet.
- Test: `tests/http/openvpn_service.rs` and the UI test.

- [ ] **Step 1: Write the failing tests:**
  - `the_service_controller_answers_like_php_in_sequence`, from the `http.sh openvpn_status_`
    recordings over the running lab (the server with the client's session, a route), with
    the live values (bytes, times, addresses' ports) masked as parity's `API_LIVE` masks
    them;
  - `status_without_running_instances_answers_as_php_does` (Review Focus 5), the fake
    configd answering nothing, `{}`, and a legacy section in the config;
  - `hostile_service_ids_reach_configd_quoted` (Review Focus 4);
  - in the UI, `the_status_page_lists_sessions_and_kills_one`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Parity:** `/ui/openvpn/status`, `/ui/openvpn/status#search`, the OpenVPN log,
  and their calls (a kill, a restart, a reconfigure). Expected: match. Then
  `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "OpenVPN: Connection Status".

### Task 5: Client Export

**Files:**
- Create: `port/files/ferrowall-openvpn.php`, the seventh port helper: `export <input>`
  reads the JSON input file (the server's settings, the client certificate and key, the
  CA chain, the template, the presets, the PKCS#12 password), runs `ExportFactory`'s
  provider as `downloadAction()` does, and prints the file's name, type and base64
  content; its action in `actions_ferrowall.conf`; its checks in `port/test/configure.sh`;
  its section in PORT.md.
- Create: `crates/ferrowall-api/src/openvpn/export.rs`, the twin of `ExportController.php`:
  `providers` (the enabled servers, legacy and MVC, with the configured settings and the
  hostname from the interface's address), `accounts` (the server CA's certificates, the
  users whose name is a certificate's common name), `templates` (the providers' names and
  supported options, as recorded), `validatePresets`, `storePresets`, and `download`
  (the certificates through the Trust helper, the presets stored first, then the export
  helper).
- Create: `ui/src/views/openvpn/export.tsx` from `export.volt` and
  `forms/export_options.xml`: the server picker, the template and its options, the
  accounts with their download buttons, registered for `/ui/openvpn/export` and
  `/ui/openvpn/export?…` (the menu's second entry).
- Test: `tests/http/openvpn_export.rs` and the UI test.

- [ ] **Step 1: Write the failing tests:**
  - `the_export_controller_answers_like_php_in_sequence`, from the `http.sh openvpn_export_`
    recordings: providers, accounts (the server, an unknown vpnid), templates, a preset's
    validation failure and its store, a download of each template with and without a
    certificate (content masked as Global Constraints say);
  - `an_export_without_its_certificate_answers_as_php_does` (Review Focus 2);
  - `an_export_keeps_its_secrets_out_of_configd_and_logs` (Review Focus 3);
  - `hostile_export_requests_answer_as_php_does` (Review Focus 4);
  - in the UI, `the_export_page_offers_the_accounts_of_the_chosen_server`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `sh tools/ci-local.sh`, and `sh port/test/configure.sh` on the throwaway.**
  Expected: every job ok; the helpers' checks pass.
- [ ] **Step 5: Parity:** `/ui/openvpn/export` and its calls. Expected: match. Then
  `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "OpenVPN: Client Export".

### Task 6: The part's parity, and the record

**Files:**
- Modify: `README.md` (Status: VPN part 1 done, and the model count) and PORT.md.

- [ ] **Step 1: Seed a fresh throwaway**: `scratch.sh reset`, `openvpn_seed.sh seed`, the
  helpers installed, OpenVPN reconfigured so the client's session runs, and deploy this
  build.
- [ ] **Step 2: Run `bin/parity.mjs`** over the OpenVPN pages in `pages.json` (the four
  pages, `#search`, the export's second entry, the log), then `--self-check`. Expected:
  match, and every change detected.
- [ ] **Step 3: Run `bin/api.mjs --set sets/vpn.json --verify-config`.** Expected: every call
  matches, and `config.xml` is unchanged.
- [ ] **Step 4: Run `bin/menu.mjs`** as `root`, `limited` and `deutsch`. Expected: 0
  differences.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Parity: VPN part 1" with the run's results. Push, then
  `scratch.sh reset`.
