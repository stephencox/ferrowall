# ferrowall Server Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `ferrowall-api` answers HTTP the way OPNsense 26.7's PHP GUI does at its edges:
- routes, 404s and response encoding;
- logins, sessions, CSRF and API keys;
- the ACL;
- the menu, forms and models, read from the installed `/usr/local/opnsense/mvc/app`;
- configd;
- the generic model controller with its save path.

The area plans add controllers to this without touching the foundation.

**Architecture:**
- **One Rust file per PHP file** it matches, named after it:
  - library twins: `Mvc/Router.php` → `src/mvc/router.rs`, `Core/Backend.php` →
    `src/backend.rs`, `Auth/Local.php` → `src/auth/local.rs`;
  - controller twins at `src/<module>/<name>.rs` (spec, Readability):
    `Core/Api/MenuController.php` → `src/core/menu.rs`;
  - legacy page logic in `src/www/` (`authgui.inc` → `src/www/authgui.rs`).
- **The routing table** lists `(module, controller, action) → handler` in URL form
  (`api.route("core", "menu", "tree", core::menu::tree)`). It resolves names with PHP's own
  rules.
- **Request order** is `api.php`'s:
  1. resolve the route; an unknown one is 404 before any auth;
  2. authenticate and check the ACL (`ApiControllerBase::beforeExecuteRoute`);
  3. run the action;
  4. write the session back;
  5. encode the response, escaped for session clients.
- **Synchronous work runs in `spawn_blocking`:** model loading, `config.xml` and configd.
  The async runtime only does HTTP, TLS and timers.
- **Golden files:** recorders in `tools/goldens/` run OPNsense's own PHP on the throwaway VM.
  Where behaviour is HTTP-level, a new `http.sh` recorder captures the stock GUI's raw answers
  (status, chosen headers, body) with `curl`. The tests replay the same requests through the
  Rust router.

**Tech Stack:** Rust 1.100, edition 2021.
- **From the offline cargo cache:**
  - `axum` 0.8.9, `tokio` 1.54.1, `hyper` 1.12, `hyper-util` 0.1.21, `tower` 0.5.3;
  - `rustls` 0.23 with `ring`, `tokio-rustls` 0.26, `rustls-pki-types` 1 (PEM);
  - `argon2` 0.5.3, `base64` 0.22.1, `rand` 0.9, `subtle` 2.6.1, `jiff` 0.2;
  - dev: `tempfile` 3, `http-body-util` 0.1.5.
- **Downloaded once (approved 2026-11-17):** `bcrypt` and `sha-crypt` (RustCrypto), with
  their dependencies.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 3 of
`docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`.

## Global Constraints

- Everything in the Groundwork and Model core plans' Global Constraints applies:
  - no `unsafe` and no `#[allow]`;
  - the names, the commit author and trailer, pushes as `stephencox`;
  - the reference VM is not written to;
  - golden files are recorded only on the throwaway VM, against `lab.in.xml`, through
    `record.sh`'s `no_keys` guard.
- **Cargo runs `--offline`.** The single exception is the approved fetch in Task 3.
- **The PHP is the authority.** Each task names the PHP files it matches. Read them in the
  26.7 copy (`scratch.sh start`, then `tar` over SSH port 10122, as the Model core plan does).
  Where 26.7 lacks a file (`www/api.php`, `www/index.php`, the php.ini template), read
  upstream `opnsense/core` and say so in a comment.
- **Logs:** every log line PHP writes on these paths is written with the same ident, facility,
  severity and text, through `ferrowall_model::syslog::log`.
- **Never made-up data (spec, anti-goal).** An unknown endpoint is 404, a configd failure is
  an error, and a missing definition file is an empty list, as PHP's glob would give.
- **Stephen reads sessions and auth, and the configd client, before they land** (spec, How the
  rebuild works). Tasks 2, 3 and 7 stop before their commit for him to read the diff.
- **ferrowall runs beside the PHP GUI on the same host** (spec, Packaging: Coexistence).
  Cookies are shared across ports, so nothing ferrowall sets may share a name with the PHP
  GUI's.

## Review Focus

1. **One browser signed in to both GUIs on one host.** Cookies ignore the port. A
   `PHPSESSID` from ferrowall would replace the PHP GUI's session and sign the person out
   there. ferrowall's cookie is `ferrowall_session`, and the PHP GUI's cookie is never read or
   cleared. Pinned in Task 7 (`the_session_cookie_never_touches_phpsessid`) and Task 9 Step 4.
2. **Paths that try to leave their directory.** Examples: `/ui/../../conf/config.xml`, an
   encoded `%2e%2e`, and a session cookie holding `../x`. Static files resolve only inside
   `--ui`. Session ids are checked against their alphabet before they become a file name.
   Pinned in Task 1 (`static_files_stay_inside_the_ui_directory`) and Task 7
   (`a_session_id_outside_its_alphabet_is_no_session`).
3. **A save while the PHP GUI saves.** `setAction` takes `Config::lock()` before it loads the
   model, as PHP does, so neither side loses the other's change. Pinned in Task 8
   (`set_waits_for_a_held_config_lock`).
4. **configd down or hung.** A request waits at most PHP's 10 s to connect and 120 s for a
   reply. Other requests keep being answered meanwhile. Pinned in Task 2
   (`a_hung_configd_does_not_stall_other_requests`).
5. **Password guessing.** A failed login or API key takes 2 s, as PHP pads it. The padding
   must not hold a worker, so ten parallel failures still finish in about 2 s. Pinned in Task 3
   (`failed_authentication_is_padded_without_blocking`).

---

### Task 1: HTTP, the routing table and PHP's response encoding

**Files:**
- Create: `crates/ferrowall-api/src/lib.rs` (`AppState`, `router`);
  `src/mvc/{mod.rs, router.rs, request.rs, response.rs}`; `src/server.rs` (listen, TLS);
  `src/static_files.rs`
- Modify: `crates/ferrowall-api/src/main.rs`, `Cargo.toml`
- Create: `tools/goldens/http.sh`, `tools/goldens/json.php`, and testdata under
  `crates/ferrowall-api/testdata/{http,goldens}/`
- Test: `crates/ferrowall-api/tests/routing.rs`, `tests/encoding.rs`

**Interfaces:**
- Consumes: `ferrowall_model::{Document, Config}`.
- Produces:
  - `pub struct AppState { pub app_dir: PathBuf, pub config_path: PathBuf, pub ui_dir: Option<PathBuf>, pub tls: bool }`.
    Later tasks add fields.
  - `pub fn router(state: Arc<AppState>, api: Endpoints) -> axum::Router`.
  - `mvc::router::Route { namespace: String, controller: String, action: String, params: Vec<String> }`
    and `Route::parse(prefix: &str, request_uri: &str) -> Option<Route>`. These follow
    `Mvc/Router.php`:
    - the path is taken from the raw URI, with no URL decoding;
    - empty segments are dropped;
    - segment 0 becomes the namespace and segment 1 `<Name>Controller`, each via
      `str_replace('_','',ucwords($s,'_'))`;
    - segment 2 becomes `lcfirst(...)."Action"`; with no segment 2 the action is `index`;
    - the rest are positional parameters.
  - `pub struct Endpoints`, with
    `Endpoints::route(&mut self, module: &str, controller: &str, action: &str, handler: Handler)`.
    The names are given in URL form (`"core"`, `"menu"`, `"search_item"`). Resolution
    matches the namespace case-insensitively, the controller exactly (PHP checks the file on a
    case-sensitive disk), and the action case-insensitively (PHP method names).
  - `pub struct Call { pub route: Route, pub method: Method, pub uri: String, pub query: String, pub post: serde_json::Value }`
    (Task 7 adds `user` and `remote`), `pub type Handler = fn(Call) -> BoxFuture<'static, Reply>`,
    and `pub enum Reply { Json(StatusCode, serde_json::Value), Text(StatusCode, String) }`.
  - `/ui/<module>/<controller>/…` resolves with the same name rules against the installed
    `controllers/<Vendor>/<Module>/<Name>Controller.php` files. ferrowall checks only that the
    file exists, as `Mvc/Router.php` does; it never runs it. A missing one is the 404
    not-found page, and an existing one is served the UI (Task 7 adds the session check).
  - In `mvc::response`:
    - `php_json_encode(value: &Value, unescaped_slashes: bool) -> String` gives
      `json_encode()`'s bytes: `/` as `\/` unless unescaped, non-ASCII as `\uXXXX` with
      surrogate pairs, and PHP's float form;
    - `htmlspecialchars_noquotes(&str) -> String` escapes `&`, `<` and `>` only.
  - `mvc::request::parse_str(body: &str) -> Value` is PHP's `parse_str()` for urlencoded
    bodies:
    - `a[b]=1` nests and `a[]=1` appends;
    - a later key wins;
    - `.` and space in a top-level name become `_`;
    - keys 0..n become a list.
  - `server::serve(state, endpoints, listen: SocketAddr) -> io::Result<()>`.
    - With `tls`, it serves the web GUI's certificate: `system/webgui/ssl-certref` → `cert`
      `crt`/`prv`, base64 PEM, through rustls.
    - Without, plain HTTP. That is for the lab, as the reference build ran.
  - `ferrowall --listen <addr> [--no-tls] [--app <dir>] [--config <path>] [--ui <dir>]`, with
    defaults `0.0.0.0:8443`, `/usr/local/opnsense/mvc/app` and `/conf/config.xml`.

- [ ] **Step 1: Record the golden files.**
  - **`http.sh`** sends each request in `testdata/http/cases.json` with `curl` to the stock
    GUI on the throwaway. The PHP GUI on guest port 8441 is reached through an SSH tunnel on
    10122.
    - It records the status, `Content-Type`, `Location`, `Set-Cookie` names and the body
      bytes into `testdata/http/<name>.json`.
    - Requests that need a session first sign in the way `tools/parity/src/session.js` does
      and carry its `PHPSESSID` and CSRF token. Recorded session ids and tokens become
      `<session>` and `<token>`.
  - **`json.php`** records `json_encode()` (flags 0, and `JSON_UNESCAPED_SLASHES`) and
    `htmlspecialchars(…, ENT_NOQUOTES)` for the values in `goldens/json.cases.json`:
    - `/`, `&<>"'`, an ASCII string;
    - `é`, `€` and U+1F600;
    - an integer, `0.1`, `1e100`, `-0.0`, `true` and `null`;
    - `[]`, `{}`, a list, an ordered map with keys `"1"` then `"0"`, and a nested empty
      object.

    It also records `parse_str()` for the bodies in `goldens/parse_str.cases.json`.
  - **Cases in `http/cases.json`:**
    - the four calls of `tools/parity/sets/unknown-routes.json`, signed in and signed out;
    - `/api//core///menu/tree` (empty segments);
    - `/api/Core/menu/tree` (the namespace's case doesn't matter);
    - `/api/core/Menu/tree` and `/api/core/MENU/tree` (the controller's does);
    - `/api/core/menu/TREE` (the action's doesn't);
    - `/api/core/menu/tree?x=%3Cb%3E`;
    - `/ui/nosuchmodule`.
- [ ] **Step 2: Write the failing tests.**
  - In `encoding.rs`:
    - `json_encode_matches_php`;
    - `htmlspecialchars_matches_php`;
    - `parse_str_matches_php` (each over its golden file).
  - In `routing.rs`, through `router(…)` and `tower::ServiceExt::oneshot`, with a test-only
    `Endpoints` holding `core/menu/tree` as an echo handler:
    - `unknown_endpoints_answer_like_api_php`: 404, `{"errorMessage":"Endpoint not found"}`,
      `Content-Type: application/json;charset=utf-8`, against the signed-out recordings. Task 7
      replays the signed-in ones;
    - `route_names_resolve_like_php`: each casing case reaches the handler or is 404,
      exactly as recorded;
    - `empty_segments_are_dropped`;
    - `params_reach_the_handler_undecoded`;
    - `an_unknown_ui_route_is_not_found`: against a temp `controllers/` tree, `/ui/nosuchmodule`
      is 404 and `/ui/core/firmware` reaches the UI;
    - `static_files_stay_inside_the_ui_directory`: `/ui/../../x`, `%2e%2e%2f` and an
      absolute path give 404, never a file outside `--ui`;
    - `tls_serves_the_webgui_certificate`: a test cert made with `openssl req` in a temp dir
      is put in a temp `config.xml` as the webgui cert. A rustls client sees that cert.
- [ ] **Step 3: Run them.** Expected: fail to compile.
- [ ] **Step 4: Implement.** `api.php`'s other errors are mapped too:
  - any panic or error in a handler is 500
    `{"errorMessage":"Unexpected error, check log for details"}`;
  - error bodies use `JSON_UNESCAPED_SLASHES`, then `htmlspecialchars(ENT_NOQUOTES)`;
  - array replies use `Content-Type: application/json; charset=UTF-8`. Whether they are
    escaped is decided by Task 7: escaped for session clients, raw for API-key clients.
- [ ] **Step 5: Run `cargo test --offline --workspace`, clippy and fmt.** Expected: all pass,
  clean.
- [ ] **Step 6: Commit.** Message: "API: routing table, api.php errors and PHP's JSON
  encoding, checked against the stock GUI's answers".

### Task 2: The configd client

**Files:**
- Create: `crates/ferrowall-api/src/backend.rs` (`Core/Backend.php`)
- Test: `crates/ferrowall-api/tests/backend.rs`

**Interfaces:**
- Consumes: `ferrowall_model::Backend` (`configd_run(&self, action: &str) -> Result<String, Error>`).
- Produces:
  - `pub struct Configd { socket: PathBuf }`, which implements `Backend`. Its default socket
    is `/var/run/configd.socket`.
  - `Configd::run_detached(&self, action: &str) -> Result<String, Error>` returns the job
    uuid (`configdRun(…, true)`).
  - `pub fn configdp(action: &str, params: &[&str]) -> String` (`configdpRun`: each parameter
    appended as `' ' . escapeshellarg($p)`).
  - `pub struct PerRequest<'a> { configd: &'a dyn Backend, answers: Mutex<HashMap<String, String>> }`
    implements `Backend` and asks configd at most once per action per request. It replaces
    the per-load calls the Model core plan ruled on (Task 6 there).

- [ ] **Step 1: Write the failing tests** against a fake configd: a `UnixListener` in a temp
  dir, answering like `processhandler.py`.
  - `a_reply_is_read_up_to_the_end_marker`: the request is the raw action with no newline.
    The reply `<result>\n\n\0\0\0` gives `<result>\n\n`.
  - `detached_actions_return_the_job_id`: the request is `&<action>`, and the reply is the
    uuid line.
  - `execute_error_is_an_error`: a reply starting `Execute error` is an `Err`.
  - `a_disconnect_before_the_marker_is_an_error`, and it logs
    `Configd disconnected while executing : <event>` (ident `configd.py`, LOG_LOCAL2, error).
  - `connecting_retries_for_ten_seconds`: the socket appears after 3 s and the call
    succeeds. With no socket at all, the call fails after 10 s, logging
    `failed waiting for configd (doesn't seem to be running)`.
  - `a_reply_slower_than_120_seconds_times_out`: tested with the timeout as a constructor
    argument, set to 1 s; it logs `Timeout (120) executing : <event>` with the real value.
  - `configdp_quotes_like_escapeshellarg`: `a'b` becomes `'a'\''b'`, and empty becomes `''`.
  - `per_request_asks_once`.
  - `a_hung_configd_does_not_stall_other_requests`: with the fake configd never answering,
    an HTTP request through a handler that calls configd is in flight while another request
    is answered in under 100 ms.
- [ ] **Step 2: Run them.** Expected: fail to compile.
- [ ] **Step 3: Implement**, with blocking std I/O called from `spawn_blocking`:
  - connect retries once per second, up to 10 s;
  - a 2 s socket timeout per read, inside a 120 s overall limit;
  - log texts exactly as in `Backend.php`.
- [ ] **Step 4: Run the tests.** Expected: pass.
- [ ] **Step 5: Live check on the throwaway.** An example
  `crates/ferrowall-api/examples/configd.rs <action>`, built for FreeBSD, prints
  `Configd::configd_run`. For every action in `crates/ferrowall-model/testdata/configd/`, its
  output equals `configctl -- <action>` on the same VM.
- [ ] **Step 6: Stop for Stephen's review** of `backend.rs`. Then commit: "API: configd client,
  as Core\Backend talks to configd.socket". The body lists the live check.

### Task 3: Passwords and the authenticators

**Files:**
- Create: `crates/ferrowall-api/src/auth/{mod.rs, password.rs, local.rs, api.rs, authentication_factory.rs}`
  (`library/OPNsense/Auth/`)
- Create: `tools/goldens/auth.php` and `crates/ferrowall-api/testdata/goldens/auth.*.json`
- Test: `crates/ferrowall-api/tests/auth.rs`

**Interfaces:**
- Consumes: `ferrowall_model::Document`.
- Produces:
  - `password::verify(password: &str, hash: &str) -> bool`, like PHP's `password_verify()`.
    It handles `$2y$`/`$2a$`/`$2b$` (bcrypt), `$6$` (SHA-512 crypt, the empty salt
    included), `$5$` and `$argon2id$`/`$argon2i$`. Any other format is `false`, with a log
    line.
  - `password::hash(password: &str, compliance: bool) -> String` (`User::generatePasswordHash`):
    bcrypt cost 11, or SHA-512 crypt with a random 16-character salt when both
    `enable_password_policy_constraints` and `password_policy_compliance` are set.
  - `pub struct User { pub name: String, pub uid: String, pub groups: Vec<String>, pub privileges: Vec<String>, pub disabled: bool, pub expires: Option<jiff::civil::Date>, pub landing_page: Option<String>, pub should_change_password: bool }`
    and `User::find(doc: &Document, name: &str) -> Option<User>`.
  - `local::authenticate(doc: &Document, user: &str, password: &str) -> Option<User>`
    (`Auth/Local.php`):
    - a disabled user fails;
    - so does one whose `expires` (`mm/dd/yyyy`) is before yesterday;
    - then the password is checked;
    - in compliance mode, a hash that isn't `$6$` sets `should_change_password`.
  - `api::authenticate(doc: &Document, key: &str, secret: &str) -> Option<User>`
    (`Auth/API.php`, `Auth/FieldTypes/ApiKeyField.php`):
    - keys come from each user's `<apikeys>`, as `key|crypt` lines, or the legacy
      `<item><key/><secret/></item>` form;
    - the same user checks apply, then `verify(secret, crypt)`.
  - `authentication_factory::authenticate(doc, service: Service::WebGui, user, password) -> Option<User>`.
    - It tries the servers in `system/webgui/authmode` (default `Local Database`) in order.
    - It logs `user %s authenticated successfully for %s [using %s + %s]` (ident `audit`,
      LOG_AUTH, notice) or `user %s could not authenticate for %s. [using %s + %s]`
      (warning).
    - LDAP, RADIUS and the other server types are logged as not available and skipped.
      The System › Access plan ports them.
  - `pub async fn padded<T>(started: Instant, outcome: Option<T>) -> Option<T>`: a failure
    returns no earlier than 2 s after `started` (`Auth/Base.php`), via `tokio::time::sleep`.

- [ ] **Step 1: Fetch the two crates (approved).** Run
  `cargo add -p ferrowall-api bcrypt sha-crypt`, then `cargo fetch`, online once. Record the
  versions that arrived. From then on, `--offline` again.
- [ ] **Step 2: Record the golden files.** `auth.php` runs on the throwaway against
  `lab.in.xml`:
  - `password_verify()` for each pair in `auth.cases.json`:
    - bcrypt at costs 10 and 11, with each prefix;
    - `crypt(x,'$6$')` (empty salt), a salted `$6$`, `$5$` and argon2id;
    - wrong passwords, a truncated hash and an empty hash;
  - `Local::authenticate()` for a user that is enabled, disabled, expired yesterday, expired
    the day before, and has no `expires`. Each user is put in the config in memory;
  - `API::authenticate()` for a key in each storage form;
  - the hashes `password_hash(PASSWORD_BCRYPT, ['cost'=>11])` and `crypt($s,'$6$')` produce.
    The tests verify them; they are never matched byte for byte.
- [ ] **Step 3: Write the failing tests:**
  - `verify_matches_php_for_<format>` (one each for bcrypt, sha512, sha256, argon2 and
    malformed);
  - `local_authentication_matches_php`;
  - `api_keys_authenticate_in_both_storage_forms`;
  - `new_hashes_verify_and_use_cost_11`;
  - `compliance_mode_hashes_with_sha512_crypt`;
  - `authmode_tries_servers_in_order_and_logs_like_php`;
  - `failed_authentication_is_padded_without_blocking`: ten parallel failures on a
    two-worker runtime finish in under 2.5 s, and none sooner than 2 s.
- [ ] **Step 4: Run them.** Expected: fail.
- [ ] **Step 5: Implement**, comparing secrets with `subtle`'s constant-time equality where
  the crates don't already.
- [ ] **Step 6: Run the tests, clippy and fmt.** Expected: pass, clean.
- [ ] **Step 7: Stop for Stephen's review** of `auth/`. Then commit: "Auth: password verify and
  hash, the Local and API authenticators, checked against password_verify() and
  Auth\Local".

### Task 4: The ACL

**Files:**
- Create: `crates/ferrowall-api/src/acl.rs` (`models/OPNsense/Core/ACL.php`)
- Create: `tools/goldens/acl.php`, `testdata/goldens/acl.*.json`, and
  `testdata/app/models/**/ACL/ACL.xml` copied from the throwaway (26.7, OPNsense vendor)
- Test: `crates/ferrowall-api/tests/acl.rs`

**Interfaces:**
- Consumes: `auth::User` (Task 3), `ferrowall_model::Document`.
- Produces:
  - `pub struct Acl { pages: Vec<(String, Page)> }`, with `Acl::load(app_dir: &Path) -> Acl`.
    - It globs `models/*/*/ACL/ACL.xml` in PHP's glob order. A later module's same id
      replaces the earlier one. `page-all` is the pattern `*`.
    - `AppState` holds it and reloads it when it is older than 3600 s, PHP's cache lifetime.
  - `Acl::is_page_accessible(&self, doc: &Document, user: &str, remote: IpAddr, uri: &str) -> bool`
    (`isPageAccessible`):
    - the masks are the user's privileges, plus those of each group listing the user's uid
      whose `source_networks` holds `remote`;
    - `index.php?logout` and `api/core/menu/*` are always allowed;
    - with `should_change_password`, only `system_usermanager_passwordmg.php*`,
      `ui/user_portal` and `api/user_portal/user/*` are allowed;
    - matching uses `urlMatch()` against the full URI with its query, `#…` removed.
  - `Acl::has_privilege(&self, doc, user, privilege: &str) -> bool` (`hasPrivilege`, which
    ignores networks).
  - `Acl::landing_page(&self, doc, user, remote) -> Option<String>` (`getLandingPage`). It
    copies the reversed `str_starts_with('api', $pattern)` test as PHP has it, with a comment
    saying so.
  - `pub fn url_match(mask: &str, uri: &str) -> bool`.

- [ ] **Step 1: Record the golden files.** `acl.php` loads OPNsense's ACL with `lab.in.xml`
  plus test users and groups in memory:
  - a `page-all` user;
  - a user with two privileges;
  - a group member reached through `source_networks`, inside and outside the network;
  - a `user-config-readonly` user;
  - a user who must change their password;
  - a user with a `landing_page`.

  For each user it records `isPageAccessible` over `acl.cases.json`. That file holds:
  - every pattern in the copied ACL files, as a URI and with a query appended;
  - `#fragment`s, `?`/`&` endings, `.` in a pattern, and doubled slashes.

  It also records `hasPrivilege` for `page-all` and `user-config-readonly`, and
  `getLandingPage`.
- [ ] **Step 2: Write the failing tests:**
  - `url_match_matches_php`;
  - `page_access_matches_php_for_<user>`;
  - `privileges_and_landing_pages_match_php`;
  - `a_later_module_replaces_an_acl_id`.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run the tests, clippy and fmt.** Expected: pass, clean.
- [ ] **Step 6: Commit.** Message: "ACL: privileges from the installed ACL.xml files, checked
  against Core\ACL::isPageAccessible()".

### Task 5: The menu, from the installed Menu.xml

**Files:**
- Create: `crates/ferrowall-api/src/menu/{mod.rs, menu_system.rs, menu_item.rs, interfaces.rs, firewall.rs}`
  (`models/OPNsense/Base/Menu/`, and the two `Menu/Menu.php` collectors)
- Create: `crates/ferrowall-api/src/core/menu.rs` (`Core/Api/MenuController.php`: `tree`,
  `search`)
- Create: `tools/goldens/menu.php`, `testdata/goldens/menu.*.json`, and
  `testdata/app/models/**/Menu/Menu.xml` from the throwaway
- Test: `crates/ferrowall-api/tests/menu.rs`

**Interfaces:**
- Consumes: `Acl` (Task 4), `Endpoints` and `Call` (Task 1), `ferrowall_model::Document`.
- Produces:
  - `MenuSystem::load(app_dir: &Path, doc: &Document) -> MenuSystem`. It merges every
    `models/*/*/Menu/Menu.xml` in glob order:
    - setters case-insensitive;
    - sort keys `%05d_<id>` from PHP's `(int)` order;
    - the Interfaces and Firewall collectors add what their `Menu.php` adds from the config:
      assigned interfaces, groups and per-interface rule pages.

    A vendor's `Menu.php` other than those two is logged as not ported and skipped.
  - `MenuSystem::tree(&self, selected_uri: Option<&str>) -> Vec<MenuItem>` and
    `MenuSystem::apply_acl(…)`. A parent stays when any child does.
  - `core::menu::tree(menu: &MenuSystem, acl: &Acl, doc: &Document, user: &str, remote: IpAddr, query: &str) -> Value`
    and `core::menu::search(…same…) -> Value` produce `MenuController::treeAction()` and
    `searchAction()` output byte for byte. Task 7 routes them, once a call has a user:
    - `?uri=` selects;
    - `?q=` searches with breadcrumbs, `strip_tags` applied;
    - `"0"` counts as a query and `""` doesn't.

- [ ] **Step 1: Record the golden files.** `menu.php` records `treeAction` and `searchAction`
  for:
  - the lab's `root`;
  - the two-privilege user from Task 4;
  - `?uri=/ui/firewall/alias`;
  - `?q=rule` and `?q=0`.

  It records them twice: on the lab config, and on a config with an extra interface group
  and an extra assigned interface (the collectors).
- [ ] **Step 2: Write the failing tests:**
  - `menu_tree_matches_php_for_<case>`;
  - `menu_search_matches_php_for_<case>`;
  - `the_collectors_follow_the_config`;
  - `an_unknown_menu_php_is_skipped_and_logged`.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run the tests, clippy and fmt.** Expected: pass, clean.
- [ ] **Step 6: Commit.** Message: "Menu: MenuSystem from the installed Menu.xml, with the
  Interfaces and Firewall collectors, checked against core/menu tree and search".

### Task 6: Forms, from the installed controllers

**Files:**
- Create: `crates/ferrowall-api/src/forms.rs` (`Base/ControllerBase.php`: `getForm`,
  `parseFormNode`, `getFormGrid`)
- Create: `tools/goldens/forms.php` and `testdata/goldens/forms.php.json`
- Test: `crates/ferrowall-api/tests/forms.rs`

**Interfaces:**
- Consumes: `ferrowall_model::Document` (the XML parser).
- Produces:
  - `forms::form(app_dir: &Path, controller_dir: &str, name: &str) -> Result<Value, Error>`.
    It reads `controllers/<Vendor>/<Module>/forms/<name>.xml` and returns what
    `parseFormNode()` builds:
    - at the top, `sections`, `advanced`, `help` and `tabs`;
    - each field's children as strings, with the `false` defaults;
    - a `header` field starts a section;
    - `label`, `help` and `hint` are English msgids. Translation is the UI shell plan's.
  - `forms::form_grid(app_dir, controller_dir, name, id: &str) -> Result<Value, Error>`
    (`getFormGrid`): `edit_dialog_id`, `table_id`, and `fields` with a `uuid` column first.
  - The endpoint that hands these to the UI belongs to the UI shell plan. This task provides
    the functions.

- [ ] **Step 1: Record the golden file.** `forms.php` calls `getForm` and `getFormGrid`, via a
  test subclass of `ControllerBase`, for every `forms/*.xml` in the throwaway's
  `controllers/` tree. It records both outputs for each file that has a grid.
- [ ] **Step 2: Write the failing tests:** `every_installed_form_matches_php` (each file is a
  case; the failure names it) and `form_grids_match_php`.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run the tests, clippy and fmt.** Expected: pass, clean.
- [ ] **Step 6: Commit.** Message: "Forms: getForm() and getFormGrid() from the installed form
  XML, checked against every 26.7 form".

### Task 7: Sessions, CSRF, logins and API authentication

**Files:**
- Create: `crates/ferrowall-api/src/mvc/{session.rs, security.rs}` (`Mvc/Session.php`,
  `Mvc/Security.php`)
- Create: `crates/ferrowall-api/src/www/{mod.rs, authgui.rs, csrf.rs}` (`www/authgui.inc`,
  `www/csrf.inc`)
- Create: `crates/ferrowall-api/src/base/api_controller_base.rs`
  (`ApiControllerBase::beforeExecuteRoute`, `doAuth`, `afterExecuteRoute`)
- Modify: `src/lib.rs` (the request order in Architecture), `src/mvc/response.rs`
- Modify: `crates/ferrowall-model/src/config.rs`. `Revision` gains
  `api_token: Option<String>`, written between `username` and `description`, where
  `setRevisionContext(['username', 'user_apitoken'])` puts it.
- Extend: `testdata/http/cases.json` and its recordings
- Test: `crates/ferrowall-api/tests/{session.rs, login.rs, api_auth.rs}`,
  `crates/ferrowall-model/tests/config.rs`

**Interfaces:**
- Consumes: Tasks 1, 3 and 4.
- Produces:
  - **Session storage.**
    - `pub struct SessionStore { dir: PathBuf }`, default `/var/db/ferrowall/sessions`.
      The directory is 0700, and each session is a 0600 JSON file named by its id.
    - Ids are 32 random bytes, base64url. Anything outside that alphabet and length is no
      session.
    - A session holds `Username`, `last_access`, `protocol`, `user_shouldChangePassword`,
      and the CSRF key and token.
    - Files idle longer than the timeout are removed at start and every 10 minutes
      (`session.gc_maxlifetime`). Wiping the directory at boot is the rc script's job
      (Packaging plan).
  - **The cookie:** `ferrowall_session=<id>; Path=/; HttpOnly; SameSite=Lax`, plus `Secure`
    when serving TLS.
  - **Session timeout:** `system/webgui/session_timeout` minutes, default 240.
    `last_access` is checked and rewritten on every authenticated request.
  - **CSRF** (`Security.php`): the token and the field name are each
    `base64url(random_bytes(16))` without padding, and are made when a session starts.
  - **The login page.** `GET /`, `/index.php` and any legacy `*.php` without a session serve
    a minimal server-rendered login page: `#usernamefld`, `#passwordfld`,
    `button[name=login]`, and the hidden CSRF field. The UI shell plan may restyle it but
    keeps those names.
  - **Login** (`POST` to those paths):
    1. `csrf.inc`'s check: the field, or `X-CSRFToken`. On failure: 403 with
       `CSRF check failed. Your form session may have expired, or you may not have cookies enabled.`
    2. The DNS-rebind and `HTTP_REFERER` checks of `authgui.inc`, with their config
       switches and texts.
    3. `authentication_factory::authenticate`, padded.
    4. On success:
       - a new session id; the old file is removed;
       - the keys are set;
       - log `Successful login for user '%s' from: %s`, unless `quietlogin`;
       - redirect to a sanitised `?url=` (`SanitizeFilter::filter_local_uri`), else
         `/ui/user_portal`, else `/<landing page>`.
    5. On failure: log `Web GUI authentication error for '%s' from %s` (`auth_log`), and
       answer 200 with the page and `Wrong username or password.`
  - **Logout:** `GET …?logout` logs `User logged out for user '%s' from: %s`, removes the
    session, expires the cookie, and sends `Location: /`.
  - **`/ui/*` and legacy pages with a session** serve `--ui`'s `index.html`, with its
    `<meta name="csrf-token">` filled. Without a session they get 302
    `Location: /?url=<raw uri>`. Without ACL access, 302 `Location: /`.
  - **API with a session** (`ApiControllerBase`):
    - no `Username` gives 401; ACL denied gives 403. Both have an empty body and still carry
      PHP's `Location`;
    - POST, PUT and DELETE need `X-CSRFToken`. A mismatch is 403 with an empty body and the
      log `no matching csrf found for request` (ident `api`, LOG_LOCAL4, error);
    - array replies are escaped with `htmlspecialchars_noquotes`.
  - **API with an `Authorization` header:**
    - the scheme word is ignored; the token after the space is base64 of `key:secret`;
    - `api::authenticate`, padded;
    - failure is 401 `{"status":401,"message":"Authentication Failed"}`, logged as
      `uri <uri> authentication failed for api key <key>`;
    - ACL denied is 403 `{"status":403,"message":"Forbidden"}`;
    - no CSRF check, and replies are raw.
  - **Request bodies:** with a JSON content type, an empty body is 400
    `{"status":400,"message":"Invalid JSON syntax"}`. Invalid non-empty JSON becomes `{}`;
    urlencoded bodies go through `parse_str`.
  - `Call` gains `pub user: Option<auth::User>` and `pub remote: IpAddr`, and
    `Call::revision(&self, description: Option<String>) -> Revision`
    (`getRevisionContext`): `username@remote`, the request URI, and `api_token` for key
    clients.
  - `core/menu/tree` and `core/menu/search` are routed to Task 5's functions with the
    signed-in user. These are the first real endpoints.

- [ ] **Step 1: Record the HTTP golden files** (`http.sh`, new cases). The answers to:
  - each auth failure above;
  - a CSRF mismatch on POST, and a PATCH without a token (passes);
  - a valid session's GET and POST;
  - a key client's GET of the same endpoint, raw where the session's answer is escaped;
  - an empty JSON body;
  - login with a wrong password, then a right one;
  - `?url=` with an external host;
  - logout.

  The test users and API key are added on the throwaway through the PHP GUI's own API
  before recording. They exist only on that VM, which `scratch.sh reset` restores.
- [ ] **Step 2: Write the failing tests:**
  - `<case>_answers_like_php` for each recording, comparing status, `Content-Type`,
    `Location`, the cookie names and the body;
  - `the_session_cookie_never_touches_phpsessid`: no answer sets, reads or expires
    `PHPSESSID`, and a request carrying only `PHPSESSID` has no session;
  - `a_session_id_outside_its_alphabet_is_no_session`: `../x`, an empty id and a 2 KB id;
  - `sessions_survive_a_restart` (a new `SessionStore` on the same directory);
  - `session_files_are_private` (0700 and 0600);
  - `an_idle_session_times_out`;
  - `login_replaces_the_session_id`;
  - `revisions_carry_the_api_token_where_php_puts_it`, in the model's `config.rs` tests.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run the tests, clippy and fmt.** Expected: pass, clean.
- [ ] **Step 6: Stop for Stephen's review** of `mvc/session.rs`, `mvc/security.rs`, `www/` and
  `base/api_controller_base.rs`. Then commit: "API: sessions, CSRF, logins and API keys, as
  authgui.inc, csrf.inc and ApiControllerBase do them". The body lists the recorded cases
  and the cookie-name ruling.

### Task 8: The model controller and its save path

**Files:**
- Create: `crates/ferrowall-api/src/base/{api_mutable_model_controller_base.rs, ui_model_grid.rs}`
  (`ApiMutableModelControllerBase.php`, `UIModelGrid.php`)
- Modify: `crates/ferrowall-model/src/model.rs`. `serialize_to_config` logs each validation
  failure as PHP does: `Syslog('config', LOG_PID, LOG_LOCAL2)`, error,
  `[<class>:<path>] <message>{<value>}`. It does this only when validation is not disabled.
  (Model core's final review, deferred minor.)
- Create: `tools/goldens/controller.php` and `crates/ferrowall-api/testdata/goldens/controller.*.json`
- Test: `crates/ferrowall-api/tests/controller.rs`

**Interfaces:**
- Consumes: `Call`, `Reply` and `Endpoints` (Task 1); `Acl::has_privilege` (Task 4);
  `Call::revision` (Task 7); `ferrowall_model::{Config, Model, ModelDefinition}`.
- Produces `pub struct ModelController { class: &'static str, name: &'static str }`, the
  twin of a controller's `$internalModelClass` and `$internalModelName`. Its methods each
  return a `Reply`:
  - `get(&self, call)` (`getAction`): `{<name>: getNodes()}` on GET, `[]` otherwise;
  - `set(&self, call)` (`setAction`). It is POST only, else `{"result":"failed"}`. Then:
    1. `Config::lock()` before loading;
    2. `setNodes(post[name])`, then `validate()`;
    3. on failure: `{"result":"failed","validations":{…}}`, with messages for one field
       joined into a list as PHP does;
    4. on success: `save()`.
  - `search_base(&self, call, path, fields, filter)` (`searchBase`, `UIModelGrid::fetch`):
    - `searchPhrase` is escaped with `htmlspecialchars(ENT_QUOTES|ENT_HTML401)` first, as
      PHP does;
    - then `sort`, `current` and `rowCount`;
    - the reply is `{"rows","rowCount","total","current"}`.
  - `get_base`, `add_base`, `set_base`, `del_base` and `toggle_base`, with PHP's result
    bodies (`{"result":"saved","uuid":…}`, `"deleted"`/`"not found"`,
    `{"result":"Enabled"|"Disabled","changed":…}`).
  - `save(&self, call, model, audit: Option<String>)` (`save()`):
    - the `user-config-readonly` refusal,
      `User <name> denied for write access (user-config-readonly set)`;
    - then `serialize_to_config`, then `Config::save(&call.revision(audit))`.

  Area plans declare a `ModelController` per PHP controller and route its actions.

- [ ] **Step 1: Record the golden files.** `controller.php` runs a one-off
  `ApiMutableModelControllerBase` subclass over a one-off model, as `fields.php` does. Each
  case in `controller.cases.json` gives the model `<items>`, the stored section, the request
  method and the POST data. The cases:
  - `get`, and `set` with valid and invalid data;
  - `searchBase` with a phrase holding `&`, with sort, and with paging;
  - `addBase`, `setBase`, `delBase` (found and not found), `toggleBase`;
  - a `user-config-readonly` user's `set`.

  The recorder writes each reply and the saved section.
- [ ] **Step 2: Write the failing tests:**
  - `<action>_matches_php_for_<case>`;
  - `set_waits_for_a_held_config_lock`: another handle holds `flock(LOCK_EX)`, and `set`
    answers only after it is released, with the other writer's change kept;
  - `failed_validation_on_save_is_logged_like_php`;
  - `saves_carry_the_audit_description`.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run `cargo test --offline --workspace`, clippy and fmt.** Expected: all pass,
  including every ferrowall-model golden, and clean.
- [ ] **Step 6: Commit.** Message: "API: the model controller, get, set, search and the save
  path, checked against ApiMutableModelControllerBase".

### Task 9: On the throwaway VM, and the parity tool's sign-in

**Files:**
- Modify: `tools/parity/src/api.js`. ferrowall is signed in like the stock GUI: the login
  form in a browser, then its cookie and the CSRF token from the page's
  `<meta name="csrf-token">`. The reference build's Bearer login and its mask in
  `src/masks.js` go.
- Modify: `tools/parity/src/api.js` and `bin/api.mjs`. A set entry may carry
  `{"client":"anonymous"|"apikey"}`, and `--api-key-file <file>` supplies `key:secret`.
  Both GUIs read the same `config.xml`, so one key serves both.
- Create: `tools/parity/sets/foundation.json`: the four unknown routes, the four
  `core/menu` calls of `menu.json`, and anonymous and API-key copies of a menu call.
- Modify: `tools/parity/test/` (the new client modes), `README.md` (Status),
  `tools/parity/README.md`

- [ ] **Step 1: Write the parity tool's failing tests**, in its own test style:
  `an_apikey_call_sends_basic_auth`, `an_anonymous_call_sends_no_cookie`, and
  `ferrowall_is_signed_in_through_its_login_form`. Run `npm test`. Expected: fail.
- [ ] **Step 2: Implement them.** Run `npm test` and `npm run lint`. Expected: pass.
- [ ] **Step 3: Deploy on the throwaway.**
  1. Build `ferrowall` for `x86_64-unknown-freebsd` with `~/vm/bin/freebsd-cc`.
  2. Stop the reference build on guest port 443.
  3. Start `ferrowall --listen 0.0.0.0:443 --no-tls --ui <placeholder dir>`, with an
     `index.html` holding only the meta tag.
  4. Check it once more with TLS on port 8443: `curl -kv` shows the web GUI certificate.
- [ ] **Step 4: Run the comparison.**
  - `node bin/api.mjs --set sets/foundation.json --api-key-file … --out out/foundation`,
    against `127.0.0.1:10540` (the tunnel to 8441) and `127.0.0.1:10543`. Expected: every
    call matches.
  - Then sign in to both GUIs in one browser and reload each. Expected: both stay signed in
    (Review Focus 1).
- [ ] **Step 5: Update README Status.** One line: the server answers routing, sign-in, the ACL
  and the menu as the stock GUI does, and the areas come next.
- [ ] **Step 6: Commit and push.** Message: "Parity: sign in to ferrowall like the stock GUI;
  foundation set". The body gives the run's summary. Push `rebuild` and confirm CI's three
  jobs pass. `scratch.sh reset` afterwards.
