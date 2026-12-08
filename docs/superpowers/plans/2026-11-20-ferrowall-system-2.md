# ferrowall System, part 2: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The System menu's other 16 pages work in ferrowall as in the stock GUI, with the same
API answers and the same writes to `config.xml`, and ferrowall's own login accepts LDAP,
RADIUS and TOTP servers. The pages:
- Access: Users, Groups, Privileges, Servers and Tester;
- Trust: Authorities, Certificates, Revocation and Settings;
- Gateways: Configuration and Group, and Routes: Configuration;
- Configuration: Backups, Defaults, History and Wizard.

One server type is left for later: **Voucher**, the captive portal's, whose store is the
portal's SQLite database. It is done with the Captive Portal (Services) plan. Until then a
Voucher server is listed and saved on the Servers page as the stock page does, but testing it
or signing in through it answers an error, and the Tester says so in PHP's words. That gap is
written in `README.md`'s Status.

**Architecture:** As part 1 (`2026-11-18-ferrowall-system-1.md`, Architecture), which this plan
extends:
- Every API controller has its Rust twin under `crates/ferrowall-api/src/<module>/`, every
  Volt view its twin under `ui/src/views/<module>/`, every legacy page its twin under
  `crates/ferrowall-api/src/www/` and `ui/src/www/`, registered in `ui/src/pages.ts`.
- Legacy pages read and save through `/ferrowall/www/<page>` and `www/legacy.rs` (with its
  `prefetch` for configd reads made before the lock).
- Area field types live in `crates/ferrowall-model/src/fields/<module>/`, as Tunables did.
- **Pure computation is ported to Rust** (spec, "Where the line is"):
  - LDAP and RADIUS clients, TOTP;
  - MS-CHAPv2;
  - the config history's unified diff;
  - the backup file's encryption.
- **Trust's crypto stays OPNsense's.** `OPNsense\Trust\Store` makes keys, signs certificates
  and CRLs and exports PKCS#12 through PHP's openssl extension. A third port helper,
  `ferrowall-trust.php`, calls those `Store` functions through configd (`ferrowall trust
  <operation>`). Its input (subject, keys, PEM, passwords) is a JSON file ferrowall writes
  0600 in a 0700 directory and removes after; nothing secret is ever an argument. `PORT.md`
  lists it with what would retire it.

**Tech Stack:** As part 1, plus these crates:
- downloaded only after Stephen approves each by name, version and size (Task 4):
  - `ldap3` (rustls TLS) with the crates it brings;
  - `md4`;
  - `des`;
- already in the offline cache: `aes`, `cbc`, `hmac`, `pbkdf2`, `sha1`, `sha2`.

No npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 5 of
`docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`, part 2 of 2.

## Global Constraints

- **Everything in part 1's Global Constraints applies:**
  - no `unsafe`, `#[allow]`, `#[expect]`, `eslint-disable` or `ts-ignore`;
  - commit author and trailer, pushes as `stephencox`;
  - the reference VM is not written to, and recordings are made only on the throwaway;
  - the PHP is the authority, never made-up data;
  - each page is compared with the stock GUI before its commit.
- **Downloads need Stephen's yes, each named with its size:** the three crates above (Task 4)
  and the two lab images (Task 4). Nothing else is downloaded.
- **Lab servers.** OpenLDAP and FreeRADIUS run as Docker containers on the host. The
  throwaway reaches them at QEMU's host address (`10.0.2.2`).
  - Their data is seeded by `tools/lab/ldap.ldif` and `tools/lab/radius/users`: test users
    and groups only, no real names or secrets.
  - They are stopped after each recording session.
- **Throwaway only** (spec, Constraints):
  - restoring or reverting a config;
  - a factory reset;
  - the wizard's apply;
  - a reboot;
  - removing a CA in use.
  
  After each, `scratch.sh reset`.
- **Secrets never reach configd's arguments, logs or the repository.**
  - Passwords, private keys and PKCS#12 passphrases go to the Trust helper only in its input
    file.
  - LDAP bind passwords and RADIUS secrets stay in ferrowall's memory.
  - The recorders' guard (PRIVATE KEY, `$6$$`, `$2y$`) also refuses `BEGIN ENCRYPTED`,
    `---- BEGIN config.xml ----` with a real VM config, and the lab's RADIUS secret.
- **Login stays PHP's order.** `AuthenticationFactory` tries the configured servers in
  `authmode` order, then the local database for local users. A server that fails or times
  out is an error logged as PHP logs it, never a hang past its configured timeout.

## Review Focus

1. **A dead or slow LDAP or RADIUS server at login.** The attempt ends within the server's
   own timeout, the next server and the local database are still tried, and the audit log
   says what PHP's says. Pinned in Task 4:
   `an_unreachable_server_fails_within_its_timeout_and_local_still_signs_in`.
2. **Secrets in the Trust helper's path.** A private key, CSR passphrase or PKCS#12 password
   never appears in configd's command line, configd's log or ferrowall's log, and the input
   file is gone after the call even when the helper fails. Pinned in Task 7:
   `trust_input_never_reaches_configd_and_is_removed`.
3. **A user name with LDAP filter characters** (`*`, `(`, `)`, `\`, NUL). It is escaped as
   `ldap_escape(..., LDAP_ESCAPE_FILTER)` does, so `*` can never match every user. Pinned in
   Task 4: `a_username_is_escaped_in_the_ldap_filter`.
4. **A backup restore or a history revert while another writer saves.** It takes
   `Config::lock()`, and the other side's save is neither lost nor half-applied. Pinned in
   Task 12 (`a_revert_takes_the_config_lock`) and Task 13 (`a_restore_takes_the_config_lock`).
5. **Encrypted backups in both directions.** A file the stock GUI encrypted decrypts in
   ferrowall, and the other way round. That includes a pre-21.7 file (MD5 key derivation,
   no PBKDF2), and a wrong password fails with PHP's message. Pinned in Task 13:
   `backups_decrypt_what_php_encrypted`.

---

### Task 1: Auth field types and models

**Files:**
- Create in `crates/ferrowall-model/src/fields/auth/`, each the twin of
  `Auth/FieldTypes/<Name>.php`:
  - `uid_field.rs`, `gid_field.rs`;
  - `username_field.rs`, `priv_field.rs`, `member_field.rs`;
  - `group_membership_field.rs`, `expires_field.rs`;
  - `api_key_field.rs`, `store_b64_field.rs`.
- Modify: `crates/ferrowall-model/src/fields/mod.rs` (the `.\` names resolve for
  `OPNsense\Auth`), `crates/ferrowall-model/tests/models.rs` (`Auth\Group`, `Auth\Priv`,
  `Auth\User` leave `UNPORTED`).
- Re-record: `record.sh models` on the throwaway, with users, groups and API keys added by
  `tools/goldens/http_setup.php`.

**Interfaces:**
- Produces: `OPNsense\Auth\User`, `Group` and `Priv` load, validate and save as PHP does,
  for Tasks 2 and 3.
- Produces: `fields::auth::ApiKeyField::new_key() -> (String, String)`, which makes a key and
  secret as `ApiKeyField::add()` does and stores the secret hashed with sha512-crypt.

- [ ] **Step 1: Write the failing tests:**
  - `model_matches_php_for_every_loadable_core_model`, which now expects
    `59 - UNPORTED.len()` with the three Auth models loading;
  - `a_new_uid_and_gid_are_the_next_free_from_2000`;
  - `an_api_secret_is_stored_as_sha512_crypt_and_verifies`.
- [ ] **Step 2: Run them.** Expected: fail ("class OPNsense\Auth\FieldTypes\UidField
  missing").
- [ ] **Step 3: Implement** each field from its PHP class.
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Commit.** Message: "Auth: the field types, so User, Group and Priv load".

### Task 2: Access: Users

**Files:**
- Create: `crates/ferrowall-api/src/auth/{mod.rs, user.rs}` (`Auth/Api/UserController.php`):
  - `search`, `get`, `add`, `set`, `del`, each `add`/`set`/`del` followed by
    `auth sync user <name>`;
  - `newOtpSeed` (20 random bytes, Base32);
  - `download` and `upload`, the CSV PHP writes and reads;
  - `searchApiKey`, `addApiKey`, `delApiKey`.
  - Passwords are hashed as PHP's `local_user_set_password()` does, through plan 3's
    `password` module.
- Create: `ui/src/views/auth/user.tsx` (`views/OPNsense/Auth/user.volt`, with its API key
  grid and the OTP QR code), registered for `/ui/auth/user`.
- Create: `ui/src/qr.ts`, the stock page's QR encoder (`jquery.qrcode`'s `qrcode.js`,
  Kazuhiko Arase, MIT) ported to TypeScript with its notice kept, since no npm package may
  be added. It is pinned by `qr.test.ts`: the module matrix for an `otpauth://` URI equals
  the stock script's, recorded by running it under node on the guest's copy.
- Test: `tests/http/auth_user.rs`, `ui/src/views/auth/user.test.tsx`

- [ ] **Step 1: Write the failing tests:**
  - `the_user_controller_answers_like_php_in_sequence`, replaying `http.sh auth_user_`
    recordings: add, set, search, an API key added and deleted, del;
  - `each_change_syncs_the_user_through_configd`;
  - `a_new_password_is_stored_as_php_stores_it_and_signs_in`;
  - `the_csv_download_and_upload_round_trip_as_php_does`;
  - in the UI, `the_users_page_lists_edits_and_adds_an_api_key`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/auth/user` and its calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Access: Users, as UserController and user.volt".

### Task 3: Access: Groups and Privileges

**Files:**
- Create: `crates/ferrowall-api/src/auth/group.rs` (`Auth/Api/GroupController.php`, `auth sync
  group` after each change), `crates/ferrowall-api/src/auth/priv.rs`
  (`Auth/Api/PrivController.php`: `search` over the ACL's privileges with their users and
  groups, `getItem`, `setItem`).
- Create: `ui/src/views/auth/{group,priv}.tsx`, registered for `/ui/auth/group` and
  `/ui/auth/priv`.
- Test: `tests/http/auth_group.rs`, `tests/http/auth_priv.rs` and the UI tests

- [ ] **Step 1: Write the failing tests:**
  - `the_group_controller_answers_like_php_in_sequence`;
  - `the_priv_search_lists_each_privilege_with_its_users_and_groups`;
  - `setting_a_privilege_changes_the_users_and_groups_php_changes`;
  - `a_privilege_granted_here_opens_the_page_for_that_user`, through plan 3's ACL;
  - in the UI, `the_groups_and_privileges_pages_load_and_save`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/auth/group` and `/ui/auth/priv`, and their calls. Expected:
  match.
- [ ] **Step 6: Commit.** Message: "Access: Groups and Privileges".

### Task 4: LDAP, RADIUS and TOTP authenticators

**Files:**
- Modify: `crates/ferrowall-api/Cargo.toml`, adding:
  - `ldap3` (rustls), `md4`, `des`, once approved;
  - `hmac`, `sha1` from the cache.
- Create: `crates/ferrowall-api/src/auth/ldap.rs` (`OPNsense\Auth\LDAP`):
  - connect by URL type (`TCP - Standard`, `StartTLS`, `SSL`) with the configured CA (or
    none) and timeout;
  - bind, user search by naming attribute with `ldap_escape` filter escaping, extended
    query, and group membership (`memberOf`, or the group's `member`/`memberUid`);
  - `listContainers()` for Task 5's picker;
  - properties as `getLastAuthProperties()` gives them.
- Create: `crates/ferrowall-api/src/auth/radius.rs` (`OPNsense\Auth\Radius`):
  - PAP and MS-CHAPv2, with the shared secret and timeout;
  - NAS identifier and port type as PHP sends them;
  - Class and Filter-Id to groups;
  - accounting is out (the captive portal's, in Services).
- Create: `crates/ferrowall-api/src/auth/mschap.rs` (RFC 2759 over `md4`, `des` and `sha1`)
  and `crates/ferrowall-api/src/auth/totp.rs` (`OPNsense\Auth\TOTP`: the time window,
  reverse token order, and the Local+TOTP and LDAP+TOTP connectors).
- Modify: `crates/ferrowall-api/src/auth/authentication_factory.rs`: each server type now
  authenticates. Remove the "type ferrowall can't use yet" refusal.
- Create: `tools/lab/{ldap.ldif, radius/users, radius/clients.conf, lab.sh}`.
  - `sh tools/lab/lab.sh start|stop` runs `osixia/openldap` and
    `freeradius/freeradius-server` on the host, after Stephen approves the pull.
  - The step that asks names each image's tag and size.
- Test:
  - `tests/http/authenticators.rs`, against a scripted LDAP and RADIUS server in the test
    (the exchanges recorded from the lab servers): part of the default suite;
  - `tests/lab/main.rs`, a separate test target run explicitly with `cargo test --test lab`
    against the live lab servers. It fails, never skips, when they are not running;
  - `src/auth/mschap.rs` unit tests with RFC 2759's section 9 vectors, and
    `src/auth/totp.rs` with RFC 6238's.

**Interfaces:**
- Produces: `trait Authenticator { fn authenticate(&mut self, user: &str, password: &str) ->
  bool; fn last_properties(&self) -> Map<String, Value>; fn last_errors(&self) ->
  Map<String, Value>; }`, implemented by Local, LocalTOTP, LDAP, LDAPTOTP and Radius, and
  `AuthenticationFactory::get(name) -> Option<Box<dyn Authenticator>>` for Task 6.
- Produces: `ldap::Ldap::list_containers(&mut self) -> Result<Vec<String>, String>` for
  Task 5.

- [ ] **Step 1: Ask Stephen for the downloads**, one message:
  - `ldap3`, `md4` and `des`, with each version and its `.crate` size from crates.io, and
    the further crates `cargo fetch` reports;
  - the two Docker images, each tag and its compressed size.
  
  Wait for the yes.
- [ ] **Step 2: Write the failing tests:**
  - `ms_chap_v2_matches_rfc_2759`;
  - `totp_matches_rfc_6238_and_phps_window`;
  - `a_username_is_escaped_in_the_ldap_filter` (Review Focus 3): `*)(uid=*` sent as
    `\2a\29\28uid=\2a`;
  - `ldap_users_sign_in_with_their_groups`;
  - `radius_pap_and_mschapv2_users_sign_in`;
  - `a_wrong_password_is_refused_with_phps_audit_line`;
  - `an_unreachable_server_fails_within_its_timeout_and_local_still_signs_in` (Review
    Focus 1): a server at a closed port with a 2 s timeout gives up within 3 s, and root
    still signs in.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run every suite, then the lab tests:** `sh tools/lab/lab.sh start`, then
  `cargo test --offline --test lab`. Expected: pass and clean.
- [ ] **Step 6: On the throwaway**, with the lab servers configured in both GUIs: sign in to
  each GUI as an LDAP user, a RADIUS user and a TOTP user. Expected: both admit and refuse
  the same users; the audit log lines match.
- [ ] **Step 7: Commit.** Message: "Access: LDAP, RADIUS and TOTP authenticators for the
  login".

### Task 5: Access: Servers

**Files:**
- Create: `crates/ferrowall-api/src/www/system_authservers.rs` (`www/system_authservers.php`):
  - the server list;
  - new, edit and delete for each type's options from `getConfigurationOptions()`, validated
    as the page validates them;
  - `write_config()` with the page's descriptions.
- Create: `crates/ferrowall-api/src/www/system_usermanager_settings_ldapacpicker.rs`, the
  picker's container list through Task 4's `list_containers`.
- Create: `ui/src/www/system_authservers.tsx` (list, edit with the type's fields, the picker
  dialog), registered for `/system_authservers.php`.
- Test: `tests/http/system_authservers.rs`, the UI test

- [ ] **Step 1: Record** with `legacy.sh authservers_`: an LDAP, a RADIUS and a TOTP server
  added, edited and deleted, and invalid saves.
- [ ] **Step 2: Write the failing tests:**
  - `authserver_saves_write_what_php_writes`;
  - `authserver_messages_are_phps_in_order`;
  - `the_picker_lists_the_lab_directorys_containers`;
  - in the UI, `the_servers_page_edits_each_type`.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run every suite.** Expected: pass and clean.
- [ ] **Step 6: Parity:** `/system_authservers.php` (the list and an edit) and
  `legacy_compare.sh authservers_`. Expected: match.
- [ ] **Step 7: Commit.** Message: "Access: Servers, as system_authservers.php".

### Task 6: Access: Tester

**Files:**
- Create: `crates/ferrowall-api/src/www/diag_authentication.rs` (`www/diag_authentication.php`:
  the server list, then authenticate through Task 4's factory and show the user's groups
  and properties, or PHP's errors).
- Create: `ui/src/www/diag_authentication.tsx`, registered for `/diag_authentication.php`.
- Test: `tests/http/diag_authentication.rs`, the UI test

- [ ] **Step 1: Write the failing tests:**
  - `the_tester_answers_like_the_page_for_each_server_type`, against recordings of the stock
    page with the lab servers;
  - `an_unknown_server_and_empty_fields_give_phps_errors`;
  - in the UI, `the_tester_shows_groups_and_properties`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/diag_authentication.php` before and after a test with each
  server. Expected: match.
- [ ] **Step 6: Commit.** Message: "Access: Tester, as diag_authentication.php".

### Task 7: Trust helper, field types and Authorities

**Files:**
- Create: `port/files/ferrowall-trust.php`. Steps: `create`, `sign`, `reissue`, `verify`,
  `parse`, `dump`, `pkcs12`, `crl`, `ocsp`.
  - Each reads its input JSON from the path in its one argument.
  - Each calls the `OPNsense\Trust\Store` function of the same purpose.
  - Each prints the result as JSON.
- Add a `[trust]` section to `port/files/actions_ferrowall.conf`.
- Modify: `port/test/configure.sh`, which checks every step with the lab CA.
- Create: `crates/ferrowall-api/src/trust/helper.rs`:
  - `fn trust(state: &AppState, step: &str, input: &Value) -> Result<Value, Error>`;
  - the input file is 0600 in a 0700 directory under `AppState.trust_dir`, removed on every
    path.
- Create: `crates/ferrowall-model/src/fields/trust/{cas_field.rs, certificates_field.rs}`, so
  `Trust\Ca` and `Trust\Cert` load (`models.rs` UNPORTED).
- Create: `crates/ferrowall-api/src/trust/ca.rs` (`Trust/Api/CaController.php`, its
  `setBaseHook` through the helper, then `system trust configure`), `ui/src/views/trust/ca.tsx`
  (`/ui/trust/ca`).
- Modify: `PORT.md` (the helper, its steps, what would retire it).
- Test: `tests/http/trust_ca.rs`, `ui/src/views/trust/ca.test.tsx`

**Interfaces:**
- Produces: `trust::helper::trust(state, step, input)` for Tasks 8 and 9.

- [ ] **Step 1: Write the failing tests:**
  - `trust_input_never_reaches_configd_and_is_removed` (Review Focus 2): the fake configd's
    sent line is `ferrowall trust '<step>' '<path>'` only, the file holds the key, and it is
    gone afterwards, also when configd answers Execute error;
  - `the_ca_controller_answers_like_php_in_sequence` (internal, imported and intermediate
    CAs; keys are random, so certificates compare by subject, issuer, validity and
    extensions);
  - `a_ca_in_use_cannot_be_deleted`;
  - in the UI, `the_authorities_page_creates_and_imports`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite**, and `port/test/configure.sh` on the throwaway. Expected:
  pass and clean, `trust helper: ok`.
- [ ] **Step 5: Parity:** `/ui/trust/ca` and its calls, with the live-key fields masked as
  shapes. Expected: match.
- [ ] **Step 6: Commit.** Message: "Trust: the helper, the field types and Authorities".

### Task 8: Trust: Certificates

**Files:**
- Create: `crates/ferrowall-api/src/trust/cert.rs` (`Trust/Api/CertController.php`: every
  action):
  - `setBaseHook`'s internal, import, CSR, sign and reissue paths through the helper;
  - `generateFile` (crt, prv, PKCS#12 with its passphrase in the helper's input).
- Create: `ui/src/views/trust/cert.tsx` (`/ui/trust/cert`).
- Test: `tests/http/trust_cert.rs`, the UI test

- [ ] **Step 1: Write the failing tests:**
  - `the_cert_controller_answers_like_php_in_sequence`;
  - `a_pkcs12_export_opens_with_its_passphrase`;
  - `a_csr_signed_later_keeps_its_key`;
  - in the UI, `the_certificates_page_creates_signs_and_downloads`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/trust/cert` and its calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Trust: Certificates".

### Task 9: Trust: Revocation and Settings

**Files:**
- Create: `crates/ferrowall-api/src/trust/crl.rs` (`Trust/Api/CrlController.php`: the CRL per
  CA through the helper's `crl` and `ocsp` steps, then `system trust crl`),
  `crates/ferrowall-api/src/trust/settings.rs` (`Trust/Api/SettingsController.php` and the
  `Trust\General` model).
- Create: `ui/src/views/trust/{crl,settings}.tsx` (`/ui/trust/crl`, `/ui/trust/settings`).
- Test: `tests/http/trust_crl.rs`, `tests/http/trust_settings.rs` and the UI tests

- [ ] **Step 1: Write the failing tests:**
  - `the_crl_controller_answers_like_php_in_sequence`;
  - `a_revoked_certificate_appears_in_the_ca_crl`;
  - `trust_settings_reconfigure_sends_phps_actions`;
  - in the UI, `the_revocation_and_settings_pages_load_and_save`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** both pages and their calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Trust: Revocation and Settings".

### Task 10: Gateways: Configuration and Group

**Files:**
- Create: `crates/ferrowall-model/src/fields/routing/{gateway_field.rs,
  gateway_group_item_field.rs}`, so `Routing\Gateways` and `Routing\GatewayGroups` load.
- Create: `crates/ferrowall-model/src/routing.rs`: `gateways_indexed_by_name(doc, runtime) ->
  Map<String, Value>`, the twin of `Gateways::gatewaysIndexedByName()`, including dynamic
  gateways from the interfaces' configuration and the `/tmp/<if>_router[v6]` files
  (`AppState.tmp_dir`).
- Create: `crates/ferrowall-api/src/routing/{mod.rs, settings.rs, group_settings.rs}`
  (`Routing/Api/SettingsController.php`, `GroupSettingsController.php`: the gateway status
  from `interface gateways status`, then `interface routes configure` on reconfigure).
- Modify: `crates/ferrowall-api/src/www/system_general.rs`. The DNS gateways now come from
  `gateways_indexed_by_name`, as the stock page reads them. This retires part 1's finding
  that a gateway made within configd's 20 s cache was refused. `interface gateways list`
  leaves General's `prefetch`.
- Create: `ui/src/views/routing/{configuration,groups}.tsx` (`/ui/routing/configuration`,
  `/ui/routing/gateway_groups`).
- Test: `crates/ferrowall-model/tests/models.rs`, `tests/http/routing.rs`,
  `tests/http/system_general.rs`, the UI tests

- [ ] **Step 1: Write the failing tests:**
  - `routing_models_match_php`;
  - `gateways_indexed_by_name_matches_php_with_a_dhcp_interface`, a golden from PHP's own
    function on the throwaway with a DHCP WAN;
  - `the_gateway_controllers_answer_like_php_in_sequence`;
  - `a_gateway_added_just_now_is_accepted_as_a_dns_gateway`;
  - in the UI, `the_gateway_pages_list_status_and_edit`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** both pages and their calls. Then `legacy_compare.sh general_` as a
  batch. Expected: match, `general_dns_gateway` included.
- [ ] **Step 6: Commit.** Message: "Gateways: Configuration and Group, and General's gateways
  as PHP reads them".

### Task 11: Routes: Configuration

**Files:**
- Create: `crates/ferrowall-api/src/routes/{mod.rs, routes.rs, gateway.rs}`
  (`Routes/Api/RoutesController.php`, `GatewayController.php`), and
  `ui/src/views/routes/index.tsx` (`/ui/routes`).
- Test: `tests/http/routes.rs`, the UI test

- [ ] **Step 1: Write the failing tests:**
  - `the_routes_controller_answers_like_php_in_sequence`;
  - `reconfigure_sends_interface_routes_configure`;
  - in the UI, `the_routes_page_lists_adds_and_toggles`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: Parity:** `/ui/routes` and its calls. Expected: match.
- [ ] **Step 6: Commit.** Message: "Routes: Configuration".

### Task 12: Configuration: History and Defaults

**Files:**
- Create: `crates/ferrowall-api/src/core/backup.rs` (`Core/Api/BackupController.php`):
  - `providers`, `backups`, `diff`, `deleteBackup`, `revertBackup` (under
    `Config::lock()`), `download`.
- Create: `crates/ferrowall-api/src/core/diff.rs`: `fn unified(old: &str, new: &str) ->
  Vec<String>`, a port of FreeBSD's `diffreg.c` (the algorithm `/usr/bin/diff -u` runs), not
  a generic diff. Only the same algorithm gives the same hunks.
- Create: `crates/ferrowall-api/src/core/defaults.rs` (`Core/Api/DefaultsController.php`:
  `get`, `getInstalledSections`, `reset`, `factoryDefaults` detached), and
  `ui/src/views/core/{backup_history,defaults}.tsx` (`/ui/core/backup/history/this`,
  `/ui/core/defaults`).
- Test: `tests/http/backup.rs`, `tests/http/defaults.rs`, `src/core/diff.rs` unit tests, the UI
  tests

- [ ] **Step 1: Record** with `record.sh configd`: twenty pairs of the throwaway's own
  backups (each after one real save), and five built to stress the algorithm (moved
  blocks, repeated lines, empty files), each with the guest's `diff -u` output.
- [ ] **Step 2: Write the failing tests:**
  - `unified_diff_matches_freebsd_diff_for_every_recorded_pair`;
  - `the_backup_controller_answers_like_php_in_sequence`;
  - `a_revert_takes_the_config_lock` (Review Focus 4);
  - `defaults_reset_writes_what_php_writes_for_each_section`;
  - in the UI, `the_history_and_defaults_pages_load`.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run every suite.** Expected: pass and clean.
- [ ] **Step 6: On the throwaway:** parity for both pages and their calls; a revert and a
  section reset from ferrowall against the same from the stock GUI on a reset VM, comparing
  `config.xml`; the factory reset from ferrowall followed to its reboot. Then `scratch.sh
  reset`.
- [ ] **Step 7: Commit.** Message: "Configuration: History and Defaults".

### Task 13: Configuration: Backups

**Files:**
- Create: `crates/ferrowall-api/src/backup/crypt.rs`. It is the twin of
  `OPNsense\Backup\Base::encrypt()` and `decrypt()`, which run `openssl enc`:
  - AES-256-CBC with PBKDF2-SHA512 (100000 iterations) and the `Salted__` header;
  - the pre-21.7 MD5 key derivation on decrypt;
  - the `---- BEGIN config.xml ----` armour with its headers.
- Create: `crates/ferrowall-api/src/www/diag_backup.rs` (`www/diag_backup.php`):
  - download (all, or without RRD, encrypted or not);
  - restore of all or one area (`restore_config_section()`), under `Config::lock()`, with
    the reboot as configd's `system reboot` when asked;
  - the configured backup providers' settings;
  - the space used, read from `/conf/backup` directly (as `du`).
- Create: `ui/src/www/diag_backup.tsx` (`/diag_backup.php`).
- Test: `tests/http/diag_backup.rs`, `src/backup/crypt.rs` unit tests, the UI test

- [ ] **Step 1: Record** on the throwaway: the stock page's encrypted downloads with a known
  password, and a pre-21.7 file made with `openssl enc -md md5` there.
- [ ] **Step 2: Write the failing tests:**
  - `backups_decrypt_what_php_encrypted` (Review Focus 5), including the pre-21.7 file and a
    wrong password's message;
  - `ferrowall_encrypts_what_php_decrypts`, through `record.sh` on the guest;
  - `a_restore_takes_the_config_lock` (Review Focus 4);
  - `restoring_one_area_writes_what_php_writes`;
  - in the UI, `the_backups_page_downloads_and_restores`.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run every suite.** Expected: pass and clean.
- [ ] **Step 6: On the throwaway:** parity for `/diag_backup.php`; a full restore from
  ferrowall with reboot, followed until the GUI answers, against the same from the stock GUI
  on a reset VM. Then `scratch.sh reset`.
- [ ] **Step 7: Commit.** Message: "Configuration: Backups, as diag_backup.php".

### Task 14: Configuration: Wizard

**Files:**
- Create: `crates/ferrowall-api/src/core/initial_setup.rs` (`Core/Api/InitialSetupController.php`
  and the `Core\InitialSetup` model's `get`/`set`, `configure`, `abort`, then `service
  reload delay` detached), and `ui/src/views/core/initial_setup.tsx` (`/ui/core/initial_setup`).
- Test: `tests/http/initial_setup.rs`, the UI test

- [ ] **Step 1: Write the failing tests:**
  - `the_wizard_validates_like_php`;
  - `configure_writes_what_php_writes`, against a golden of PHP's `configure` on the
    throwaway, from the same answers;
  - `abort_leaves_the_config_as_it_was`;
  - in the UI, `the_wizard_steps_through_and_applies`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run every suite.** Expected: pass and clean.
- [ ] **Step 5: On the throwaway:** parity for `/ui/core/initial_setup`; the wizard applied
  from ferrowall against the same from the stock GUI on a reset VM, comparing
  `config.xml`. Then `scratch.sh reset`.
- [ ] **Step 6: Commit.** Message: "Configuration: Wizard".

### Task 15: The area's parity, and the record

**Files:**
- Modify: `tools/parity/sets/system.json` (every call of this plan's pages), `README.md`
  (Status), `PORT.md`.

- [ ] **Step 1: Run on a fresh throwaway, with the lab servers configured:**
  - `bin/parity.mjs`, each of System's 44 pages with `--only`;
  - `bin/api.mjs --set sets/system.json --verify-config <verified copy>`;
  - `bin/menu.mjs` as root, a limited user and the German user;
  - `bin/parity.mjs --self-check` over the run.

  Expected: every page and call matches, the config check passes, and the self-check catches
  every change it makes.
- [ ] **Step 2: Update README Status.** System's 44 pages match the stock GUI. Login takes
  every 26.7 server type but Voucher, which comes with the Captive Portal. Interfaces comes
  next.
- [ ] **Step 3: Commit and push.** Message: "Parity: System, every page and call matched on
  26.7". The body gives each run's summary. Confirm CI's four jobs pass, then `scratch.sh
  reset` and `sh tools/lab/lab.sh stop`.
