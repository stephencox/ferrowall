# ferrowall Services, part 3: NTP, Monit, Intrusion Detection, Captive Portal: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The rest of the Services menu works in ferrowall as in the stock 26.7.10 GUI, with the
same API answers and the same writes to `config.xml`, and the whole Services area passes its
parity run:
- Services › Network Time: General (`/services_ntpd.php`), GPS (`/services_ntpd_gps.php`), PPS
  (`/services_ntpd_pps.php`), Status (`/ui/ntpd/status`), Log File
  (`/ui/diagnostics/log/core/ntpd`);
- Services › Monit: Settings (`/ui/monit`: General, Alert, Service, Service Tests), Status
  (`/ui/monit/status`), Log File (`/ui/diagnostics/log/core/monit`);
- Services › Intrusion Detection: Administration (`/ui/ids`: Settings, Download, Rules, User
  defined, Alerts), Policy (`/ui/ids/policy`, `#rules`), Log File
  (`/ui/diagnostics/log/core/suricata`);
- Services › Captive Portal: Administration (`/ui/captiveportal`: Zones, Templates), Sessions
  (`/ui/captiveportal/session`), Vouchers (`/ui/captiveportal/voucher`), Log File
  (`/ui/diagnostics/log/core/portalauth`).

That is every `pages.json` entry of these areas, and the last two unported models: IDS (the
README's count reaches 59 of 59) and CaptivePortal (which the count never included; it leaves
`UNPORTED`, which is then empty). Monit loads already;
its own `performValidation()` is ported here.

Services comes in three plans: part 1 (Unbound DNS, done 2026-12-05 at rebuild ba67833),
part 2 (DHCP, done 2026-12-05 at rebuild 5b5919f plus its review fixes), **part 3 (this plan)**.

**Architecture:** As Services parts 1 and 2 (their plans and ledgers'
rulings), on 26.7.10:
- **Twins by path.**
  - Legacy pages `www/services_ntpd*.php` → `crates/ferrowall-api/src/www/services_ntpd*.rs`,
    registered in `www/legacy.rs` as `services_opendns.rs` is (`Page { name, get, post,
    prefetch, reads }`).
  - `<Module>/Api/<Name>Controller.php` → `crates/ferrowall-api/src/<module>/<name>.rs` for
    `ntpd` (`service.rs`), `monit` (`settings.rs`, `service.rs`, `status.rs`), `ids`
    (`settings.rs`, `service.rs`) and `captiveportal` (`settings.rs`, `service.rs`,
    `template.rs`, `session.rs`, `voucher.rs`).
  - `<Module>/FieldTypes/*` → `crates/ferrowall-model/src/fields/<module>/`; each model class's
    own code → `crates/ferrowall-model/src/{monit,ids,captiveportal}.rs`.
  - Volt views → `ui/src/views/<module>/<name>.tsx`, registered in `ui/src/pages.ts`; the logs
    by adding `ntpd`, `monit`, `suricata` and `portalauth` to `SYSTEM_LOGS`.
- **What needs a PHP library goes through the port's helpers** (`port/files/ferrowall-*.php`,
  `actions_ferrowall.conf`), never the configd argument for a secret. New here:
  `ferrowall-vouchers.php` (`OPNsense\Auth\AuthenticationFactory` and its Voucher provider:
  list providers, groups and vouchers; generate; drop; expire). The voucher databases
  (`/conf/vouchers_<refid>.db`, SQLite, `$6$` crypt) stay PHP's: the portal itself reads them.
  The helper takes its request from a 0600 input file and writes generated passwords only to
  its answer.
- **Uploads are read in the browser.** NTP's leap-second file and the portal's template zip are
  posted as text (`leapfile`, base64 `content`), as Backups' restore posts `conffile`; the
  multipart parser keeps dropping files.
- **Saves that need page-all.** `Monit/Api/SettingsController` sets
  `$internalSaveRequiresAdmin`: every save (set, add, del, toggle) calls `throwNotFullAdmin()`
  after validation. `ModelController` gains `save_requires_admin: bool`; the base's save
  refuses with "User %s denied for write access due to the sensitive nature of this component
  (requires page-all priv)", title "General access", for a user without `page-all`.
- **Validation that writes.** Monit's `performValidation()` sets a linked test's `type` from its
  `condition`. ferrowall keeps validation pure: `ferrowall_model::monit::derive` runs from
  `Model::derive` (as IPsec's key pairs' `keySize` does), and the base's saves call it.
- **The portal's own API (`/api/captiveportal/access/*`) is not served.** The portal's
  listeners reach PHP's `lighttpd-api-dispatcher` on 127.0.0.1:8999, not the GUI; the stock GUI
  port answers it unauthenticated, ferrowall's answers 404. Ledgered as a ruling; the user
  confirms.

**Tech Stack:** As the earlier area plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 9
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md` (Services), part 3 of 3.

## Global Constraints

- **Everything in Services parts 1 and 2's Global Constraints applies.** Their ledgers'
  rulings stand (`2026-12-04-ferrowall-services-1.ledger.md`,
  `2026-12-05-ferrowall-services-2.ledger.md`), among them:
  - OPNsense's php.ini excludes E_WARNING/E_NOTICE/E_DEPRECATED from `error_reporting`: only
    Errors and TypeErrors answer 500; an undefined key reads as null and `foreach` over a
    non-array does nothing (the default deployment; not `system.deployment`);
  - `rerecord.sh` runs `http.sh` once per prefix: `{uuidN}` counts from 0 per prefix, and a
    test replays each prefix on its own lab;
  - a required `$uuid` missing from the path is PHP's 404 (`Reply::not_found()`,
    `router::required()`);
  - filters the parity tool must see are native `<select>`s; a page memoises its
    `requestHandler` and any grid it builds (`ModelGrid` searches again when they change);
  - no lint bypass of any kind; tunnels stopped by PID, never `pkill -f`.
- **26.7.10 is the target**, recorded and compared on the throwaway (`scratch.sh`, SSH 10122)
  from the `golden-2026-12-03` golden, never the reference VM.
- **CI:** every task's last check is `sh tools/ci-local.sh`; a push follows only its pass, and
  `gh run list --branch rebuild` must be green after it.
- **vtnet0 is never touched.** The portal lab's zone is on vtnet1 assigned as `opt1`
  (`LABPORTAL`, `192.0.2.1/24`, static: a DHCP interface is not offered to a zone); IDS
  listens (stopped) on opt1. Each state starts with `interfaces_seed.sh lab`, as the dhcp
  states (part 2's ruling, which the user confirms).
- **Nothing on the throwaway reaches out.**
  - NTP's servers are `192.0.2.123`, `198.51.100.123` and `0.lab.pool.ntp.org` (a pool name,
    so the page's pool handling and status's `__pool` are recorded; it never resolves on the
    isolated box); `ntpd` may run, it gets no answers.
  - Monit's mail server is `192.0.2.25`, recipients `@example.invalid`, host checks against
    `198.51.100.1`, the M/Monit URL `https://192.0.2.50:8443/collector`.
  - IDS never runs `ids update` (`update_rules`, the cron job): it downloads rules. Rule files
    and alerts are seeded locally; suricata stays stopped.
  - The portal's sessions are made with `configctl captiveportal allow` for TEST-NET clients
    on opt1's network, never the management address.
- **Secrets.**
  - Monit's `httpdPassword` and the voucher passwords are lab secrets in
    `~/vm/opn-26.7/services3_lab.secrets` (0600), added to record.sh's `LAB_SECRETS`.
  - Recordings mask them: `http.sh` masks a `generate_vouchers` answer's `password` values
    (`<voucher password>`) and the Monit password as the lab's other secrets.
  - Generated voucher passwords never reach a log, a configd argument or the repo.
- **The labs** (one seed script per area, each with the modes `seed`, `record`, `lab`, `start`
  as `dhcp_seed.sh`; their sections recorded under `crates/ferrowall-model/testdata/xml/`):
  - `ntp_seed.sh` (`ntp_lab.xml`): `system/timeservers` and `<ntpd>` with every General field
    set (the inverted `kod`/`limited`/`nomodify`/`nopeer`/`notrap`, `noquery`, an interface
    list, a leapsec, orphan 12, maxclock 10), a GPS section (type U-Blox, initcmd) and a PPS
    section; a non-admin user with `page-services-ntpd` (`limitedntp`) and one with only
    `page-status-ntp` (`statusntp`).
  - `monit_seed.sh` (`monit_lab.xml`): the migrated defaults (snapshotted, uuids kept), plus a
    network service with a link-up and a link-down test, a process service with neither
    pidfile nor match refused (recorded, not saved), an alert with `noton` and no events
    refused; httpd on with a user and the lab password; a non-admin user with
    `page-services-monit` (`limitedmonit`).
  - `ids_seed.sh` (`ids_lab.xml` and files): rule files under `/usr/local/etc/suricata/rules/`
    (`lab.rules` with five rules over two classtypes, one disabled with `#`, references `url`
    and `cve`; `emerging-scan.rules` so a metadata ruleset shows `modified_local`), a user
    defined rule, two policies (one with content), two rule adjustments, the Download tab's
    `abuse_ch.token` property; `/var/log/suricata/eve.json` with four alerts and one rotation
    `eve.json.1`. IDS enabled in pcap mode on opt1, suricata stopped.
  - `portal_seed.sh` (`portal_lab.xml`): opt1 as above; a voucher server `labvouchers` (System ›
    Access › Servers); a zone on opt1 with that server, `corsPolicy` `listed` and two origins,
    an allowed address and MAC; a template uploaded (a lab zip with `index.html`); a voucher
    group `labgroup` of three vouchers (one expired by `expire_voucher`); the service started
    once (it creates the session database) and two sessions (`configctl captiveportal allow 0
    labuser 192.0.2.50 manual`, one more for `192.0.2.51`).
- **Recipe states** `ntp`, `monit`, `ids`, `portal` (golden, `interfaces_seed.sh lab`, the
  seed's `lab` and `start`); the golden state records each area's `*_none_` cases (nothing
  configured).
- **After a session that started a service, run `scratch.sh reset`.**
- **Every PHP bug found** goes into `docs/upstream-php-bugs.md` (re-read the file before
  writing: another session edits it). Check these on the throwaway first:
  - `api/ntpd/service/meta` and `gps` are in no ACL: a Status-only user gets 403 on meta and
    no grid;
  - `services_ntpd.php` joins a blank host row into a double space (`server  maxpoll 9`);
  - GPS and PPS accept stratum 17 (`>17`) though the message says 0..16; GPS re-decodes the
    user's raw `initcmd` on a validation error;
  - Monit's `getTestType()` lists `'failed uid'` for GID; `httpdPort`'s message says 0..65535
    for a minimum of 1; `bashColorToCSS()` has a duplicate key; a `custom` service's path is
    never required;
  - IDS: `setRule` with `enabled=0` enables (`0 == null`); a descending installed-rules sort
    never sorts descending (trailing space); two values of one rule property match nothing;
    `queryAlertLog.py` repeats the last row of a page; `getAlertInfo` matches `filepos` by
    prefix;
  - Captive portal: `save_template` with content that isn't a zip answers
    `{"name":…,"error":null}`, which the page takes as success; `session/search` with a scalar
    `selected_zones` is a TypeError; the page downloads a CSV of `undefined` when
    `generate_vouchers` fails.

## Review Focus

1. **NTP's General page round trip.** Five checkboxes are stored inverted ("1" when unticked),
   `noquery` is stored as `query`, the server rows become four space-joined lists with pool
   hosts forced into `ispool`, and an empty server list removes `system/timeservers` (NTP off).
   A save of the unchanged page must write back the same config. Pinned in Task 1 by
   `ntpd_general_unchanged_save_writes_nothing_new` and the legacy cases' config diffs.
2. **Monit's derived test type.** Any save of any Monit item re-derives every unlinked test's
   `type` from its `condition` (the base's full validation), and refuses a linked test's type
   change. Pinned in Task 2 by `monit_rules.cases.json` cases over a linked and an unlinked test
   and `set_service_rederives_test_types` (the config after one unrelated set).
3. **IDS installed-rule search.** Extra POST keys become filters, the sort string keeps PHP's
   trailing space, and each row's `enabled`/`action` is overlaid from the config's adjustments
   (`"1"` from the model against `1` from sqlite). Pinned in Task 5 by the `ids_settings_rules_`
   recordings (a classtype filter, a sort, an adjusted rule).
4. **Template upload.** The zip's shallowest `index.html` folder becomes the root, defaults and
   junk are dropped, 50 MB and 1000 files are the limits, and content that isn't a zip answers
   PHP's `{"error":null}`. Pinned in Task 7 by the `portal_template_` recordings (a zip with a
   subfolder, one too many files, plain text).
5. **Voucher secrecy.** Generated passwords appear only in the `generate_vouchers` answer and the
   page's CSV download: never in a log line, a configd argument, a recording or the repo.
   Pinned in Task 8 by `vouchers_never_reach_configd_or_logs` (the fake configd and syslog see
   none of the answer's passwords) and `no_keys` over every recording.

---

### Task 1: Network Time

**Files:**
- Create `tools/goldens/ntp_seed.sh` and `crates/ferrowall-model/testdata/xml/ntp_lab.xml`; the
  recipe state `ntp` in `rerecord.sh`, `recipes.txt`, `test_recipes.sh`.
- Create `crates/ferrowall-api/src/www/services_ntpd.rs`, `services_ntpd_gps.rs`,
  `services_ntpd_pps.rs` (pages, as `services_opendns.rs`), and `crates/ferrowall-api/src/ntpd/
  {mod.rs, service.rs}` (`meta`, `gps`, `status`).
- Create `ui/src/views/ntpd/status.tsx`; the legacy pages' React views
  `ui/src/views/legacy/services_ntpd*.tsx` as part 1's OpenDNS view; add `ntpd` to
  `SYSTEM_LOGS`.
- Test: legacy cases `ntpd_*` in `tools/goldens/legacy.cases.json` (replayed by
  `tests/http/legacy_ntpd.rs`); http cases `ntpd_` on `ntp` and `ntp_none_` on golden
  (`tests/http/ntpd.rs`); `ui/src/views/ntpd/*.test.tsx`.

**Interfaces:**
- Produces: `www::legacy_util::serial_ports(system: &SystemFiles) -> Vec<String>` (`glob
  /dev/cua?[0-9]{,.[0-9]}` with the `/dev/` cut, PHP's order), used by GPS and PPS.

- [ ] **Step 1: Seed the lab** on the throwaway (`ntp_seed.sh seed`, `record`), and record
  `ls /dev/cua*` there (the GPS and PPS pages draw the serial row only when ports exist; rule
  in the ledger which the lab has).
- [ ] **Step 2: Record and write the failing tests:**
  - legacy cases for each page: the GET; each validation message (orphan 16, maxclock 1, a
    non-admin changing custom options, stratum 18 on GPS and PPS); an unchanged save
    (`ntpd_general_unchanged_save_writes_nothing_new`: the config diff is empty); a save
    unticking `kod` (stored `1`); a blank server row between two; no server rows at all (NTP
    off); a leap-second file posted as `leapfile`; a POST without `timeservers_host` (PHP's
    TypeError, a 500);
  - http cases: `ntpd/service/meta`, `status` (with `when`/`poll`/`reach`/`offset` masked as
    live), `gps`; `statusntp` asking `meta` (403);
  - UI: the status grid from `status` with the meta's tooltips; the GPS panel hidden without
    `gps.ok`.
- [ ] **Step 3: Run them.** Expected: fail (404, no such page).
- [ ] **Step 4: Implement** them from the pages and `ServiceController.php`.
- [ ] **Step 5: Parity:** `/services_ntpd.php`, `_gps.php`, `_pps.php`, `/ui/ntpd/status`,
  `/ui/diagnostics/log/core/ntpd`, then `--self-check`. Expected: match.
- [ ] **Step 6: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 7: Commit.** Message: "Network Time: the pages, status and log".

### Task 2: The Monit model and API

**Files:**
- Create `tools/goldens/monit_seed.sh`, `testdata/xml/monit_lab.xml`, the recipe state `monit`.
- Create `crates/ferrowall-model/src/monit.rs` (`pub const CLASS`; `pub fn validation(root,
  ctx, full) -> Vec<Message>`; `pub fn derive(root: &mut Field)`; `fn test_type(condition: &str)
  -> &'static str` from `getTestType()`, its bugs kept), wired in `model_rules.rs`.
- Modify `crates/ferrowall-api/src/base/api_mutable_model_controller_base.rs`: the
  `save_requires_admin` flag and `throwNotFullAdmin()`'s refusal.
- Create `crates/ferrowall-api/src/monit/{mod.rs, settings.rs, service.rs, status.rs}`.
- Test: `tools/goldens/monit_rules.php` + `testdata/goldens/monit_rules.cases.json`
  (`record.sh monit`), `tests/monit.rs`; http cases `monit_settings_`, `monit_service_`,
  `monit_status_` on `monit`, `monit_none_` on golden (`tests/http/monit.rs`).

**Interfaces:**
- Produces: `ferrowall_model::monit::{CLASS, validation, derive}`;
  `ModelController { class, name, save_requires_admin }` (every existing controller `false`).

- [ ] **Step 1: Seed and record** (`monit_seed.sh seed`, `record`, `start` with monit running).
- [ ] **Step 2: Write the failing tests:**
  - `monit_validation_matches_php`, each message PHP gives: an alert's inverted selection
    without events (on `noton` and `events`); a linked test's type change and condition change;
    a link up and down test on one network service (both messages); a test not allowed for the
    service type; a process service without pidfile or match; a host without address; a
    network service without address or interface; a file service without path;
  - `set_service_rederives_test_types` (an unrelated `set_service` rewrites an unlinked test's
    type from its condition, as PHP saves it);
  - http: every settings action (`get_general` answers `{"monit":{…flat general…},"result":"ok"}`);
    `limitedmonit`'s set refused after validation passes ("…requires page-all priv"); deleting a
    test a service uses ("in use by"); `service/reconfigure` (no forced restart: `'monit'
    reload` while running); `status/get/xml`, `get/html`, `get/json` (unsupported), and with
    monit stopped (the curl error recorded) and with a wrong httpd password (code 401).
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement** them.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Monit: the model's rules and the API".

### Task 3: The Monit pages

**Files:**
- Create `ui/src/views/monit/{settings.tsx, status.tsx}`; add `monit` to `SYSTEM_LOGS`.
- Test: `ui/src/views/monit/*.test.tsx`.

- [ ] **Step 1: Write the failing UI tests:**
  - Apply saving the General form (`settings/set`) before `service/reconfigure`, and not
    reconfiguring when the save is refused;
  - the service dialog's rows by type (process: pidfile and match; host: address; network:
    address and interface; system: no start, stop, depends; others: path and timeout);
  - the status page writing `status/get/html`'s `status` into the message region.
- [ ] **Step 2: Run them.** Expected: fail (no such page).
- [ ] **Step 3: Implement** them from `index.volt` and `status.volt` (the `MonitOverrideStatus`
  banner comes from the shell's status messages already: check it shows).
- [ ] **Step 4: Parity:** `/ui/monit`, `/ui/monit/status`, `/ui/diagnostics/log/core/monit`,
  then `--self-check`. Expected: match.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Monit: the pages".

### Task 4: The IDS model

**Files:**
- Create `tools/goldens/ids_seed.sh`, `testdata/xml/ids_lab.xml`, the lab's rule files and
  `eve.json` under `tools/goldens/ids_lab/`; the recipe state `ids`.
- Create in `crates/ferrowall-model/src/fields/ids/`:
  - `policy_rules_field.rs` (`PolicyRulesField`: an ArrayField; with `query_rule_info` set, each
    item's volatile `msg`/`source` from `ids list rules`, `''` for a sid not installed);
  - `policy_content_field.rs` (`PolicyContentField`: options `"<prop>.<value>"` labelled
    `<value>` from `ids list rulemetadata`, none without rules; "Policy rule not found.").
- Create `crates/ferrowall-model/src/ids.rs`: `pub const CLASS`; the rule overrides
  (`rule_status(root, sid, default) -> Value`, `rule_action(root, sid, default, plain) ->
  Value`, `enable_rule`, `disable_rule`, `set_action`, `file_node(root, filename) -> &mut
  Field`, each as `IDS.php`'s).
- Modify `tests/models.rs` (IDS leaves `UNPORTED`) and the README's count (59 of 59; the count
  has never included CaptivePortal).
- Test: `fields.php` cases for both fields; `tools/goldens/ids_rules.php` +
  `ids_rules.cases.json` (`record.sh ids`: the overrides' answers per sid, `getFileNode` for a
  known and a new file); `tests/ids.rs`.

**Interfaces:**
- Produces: `ferrowall_model::ids::{CLASS, rule_status, rule_action, enable_rule,
  disable_rule, set_action, file_node}` and `Model::query_rule_info(&mut self)` (sets the
  flag and reloads, as `queryRuleInfo(); invalidateModel()`).

- [ ] **Step 1: Seed and record** (`ids_seed.sh seed`, `record`; `start` runs `ids install
  rules` so `rules.sqlite` and `OPNsense.rules` exist, and leaves suricata stopped).
- [ ] **Step 2: Write the failing tests:** `field_matches_php_for_policy_rules_field` (with and
  without rule info), `field_matches_php_for_policy_content_field` (with rules, without:
  every content refused); `ids_overrides_match_php` (an adjusted sid, an unknown sid with each
  default, plain and not).
- [ ] **Step 3: Run them.** Expected: fail ("class OPNsense\IDS\FieldTypes\PolicyRulesField
  missing").
- [ ] **Step 4: Implement** them.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "IDS: the field types and model".

### Task 5: The IDS API

**Files:**
- Create `crates/ferrowall-api/src/ids/{mod.rs, settings.rs, service.rs}`.
- Test: http cases `ids_settings_`, `ids_service_` on `ids`, `ids_none_` on golden
  (`tests/http/ids_settings.rs`, `ids_service.rs`); fake-configd tests for what the box can't
  answer.

- [ ] **Step 1: Record and write the failing tests:**
  - installed rules (`ids_settings_rules_`): a plain search, a classtype filter, a search
    phrase, a descending sort (ascending, as PHP's trailing space makes it), a page, an
    adjusted rule's overlay, a nested-array POST (PHP's TypeError, 500); `get_rule_info` with
    references (the `reference_html` links) and an unknown sid; `list_rule_metadata`
    (`matched_policy` from the policies) and on golden (`[]`);
  - rulesets: `list_rulesets`, `get_ruleset`, `set_ruleset` (a known file, an unknown one),
    `toggle_ruleset` (two files, one unknown: "error" and the known one saved),
    `get_rulesetproperties`, `set_rulesetproperties`;
  - rules: `toggle_rule` (toggle, `1`, `alert`, `drop`, unknown), `set_rule` with `enabled`
    `0` (PHP enables it: `0 == null`) and with an action only;
  - user rules, policies and policy rules: every action (`search_policy_rule` with rule
    info), refused saves (a fingerprint of 58 characters, a policy content not in the list);
  - `check_policy_rule` (under 100, and a fake config with 101 adjustments for the warning,
    raw `json_encode` unescaped);
  - service: `status`, `reconfigure` (the first one adds the disabled update cron job and
    `UpdateCron`; IDS enabled with suricata stopped), `reload_rules` (`"Error (1)\n\n"`,
    untrimmed), `query_alerts` (a page, a search phrase, a rotated file by `fileid`, rowCount
    `-1`), `get_alert_info` (a row, a `filepos` prefix match), `get_alert_logs`,
    `drop_alert_log` (`eve.json.1` dropped; a GET);
  - `update_rules` only on the fake configd (`ids update` reaches out): its untrimmed answer
    and the detached uuid.
- [ ] **Step 2: Run them.** Expected: fail (404).
- [ ] **Step 3: Implement** them.
- [ ] **Step 4: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 5: Commit.** Message: "IDS: the API".

### Task 6: The IDS pages

**Files:**
- Create `ui/src/views/ids/{index.tsx, policy.tsx}`; add `suricata` to `SYSTEM_LOGS`.
- Test: `ui/src/views/ids/*.test.tsx`.

- [ ] **Step 1: Write the failing UI tests:**
  - the Rules tab's metadata filter posting `classtype` (values joined by `,`), and the footer
    Alert/Drop posting `toggle_rule/<sids>/alert`;
  - the Alerts tab: choosing a rotated log posts its `fileid`; the info dialog asks
    `get_alert_info/<filepos>/<fileid>` then `get_rule_info/<sid>`, and changing its action
    posts `set_rule/<sid>`;
  - the Download tab's "Download & Update Rules" posting `update_rules`, and the property Save
    posting `set_rulesetproperties`;
  - the policy dialog's content as one multiple select per property prefix, posting the
    comma-joined keys;
  - Settings' Apply posting `settings/set` then `service/reconfigure`.
- [ ] **Step 2: Run them.** Expected: fail (no such page).
- [ ] **Step 3: Implement** them from `index.volt` and `policy.volt` (tabs by hash, `#rules` on
  the policy page; the `check_policy_rule` warning above the tabs).
- [ ] **Step 4: Parity:** `/ui/ids` and its tabs, `/ui/ids/policy`, `/ui/ids/policy#rules`,
  `/ui/diagnostics/log/core/suricata`, then `--self-check`. Expected: match.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "IDS: the pages".

### Task 7: The Captive Portal model, zones and templates

**Files:**
- Create `tools/goldens/portal_seed.sh`, `testdata/xml/portal_lab.xml`, the lab template zip
  under `tools/goldens/portal_lab/`; the recipe state `portal`.
- Create `crates/ferrowall-model/src/fields/captiveportal/origin_field.rs` (`OriginField`: a
  CSV list; each item normalised to `scheme://host[:port]` (lower case, port dropped when
  default, http/https only, no path, query, fragment or user) or kept for validation; `"%s" is
  invalid. %s` with "Enter an HTTP origin using scheme, hostname and optional port without a
  path.").
- Modify the model loader so a `ModelRelationField`'s source model resolves without regard to
  case (the zone's `template` names `OPNsense.Captiveportal.Captiveportal`), as PHP's
  `class_exists` and `strcasecmp` do.
- Create `crates/ferrowall-model/src/captiveportal.rs` (`pub const CLASS`; `template_by_name
  (root, name) -> &mut Field`, adding one with a `uniqid()` fileid).
- Create `crates/ferrowall-api/src/captiveportal/{mod.rs, settings.rs, service.rs,
  template.rs}`.
- Modify `tests/models.rs` (CaptivePortal leaves `UNPORTED`, which empties the list) and the
  README (every core model loads, CaptivePortal included).
- Test: `fields.php` cases (`OriginField`: upper case, default ports, a path, `null`, IPv6, an
  empty list); http cases `portal_zone_`, `portal_template_`, `portal_service_` on `portal`,
  `portal_none_` on golden (`tests/http/captiveportal.rs`).

**Interfaces:**
- Produces: `ferrowall_model::captiveportal::{CLASS, template_by_name}`.

- [ ] **Step 1: Seed and record** (`portal_seed.sh seed`, `record`, `start`).
- [ ] **Step 2: Write the failing tests:**
  - `field_matches_php_for_origin_field`;
  - zones: every action, refused saves (no interface, timeout 10081, zone number 20, a bad
    origin with `listed`), a zone on a DHCP interface not offered;
  - templates: `search_templates`; `get_template/<fileid>` and `get_template` (the default zip,
    compared by its file list, not bytes); `save_template` with a zip under a subfolder, an
    upsert by name, a uuid not found, content that isn't a zip (`{"error":null}`), 1001 files
    ("Too many files"); `del_template` of a template a zone uses ("in use by");
  - service: `reconfigure` (`template reload OPNsense/IPFW`, `ipfw reload`, the base with the
    firewall reload), and with `ipfw reload` failing on the fake configd.
- [ ] **Step 3: Run them.** Expected: fail ("class OPNsense\CaptivePortal\FieldTypes\OriginField
  missing", 404).
- [ ] **Step 4: Implement** them (`strip_template` takes its zip from a 0600 file under
  `/var/lib/php/tmp`, as PHP writes it).
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Captive Portal: the model, zones and templates".

### Task 8: Captive Portal sessions, vouchers and the pages

**Files:**
- Create `port/files/ferrowall-vouchers.php` and its `[vouchers]` action in
  `actions_ferrowall.conf`; `crates/ferrowall-api/src/captiveportal/{session.rs, voucher.rs}`.
- Create `ui/src/views/captiveportal/{index.tsx, sessions.tsx, vouchers.tsx}`; add
  `portalauth` to `SYSTEM_LOGS`.
- Test: http cases `portal_session_`, `portal_voucher_` on `portal`
  (`tests/http/captiveportal_session.rs`, `captiveportal_voucher.rs`);
  `ui/src/views/captiveportal/*.test.tsx`.

**Interfaces:**
- Consumes: Task 7's routes and model.

- [ ] **Step 1: Record and write the failing tests:**
  - sessions: `search` (all zones, `selected_zones` `[0]`, a scalar `selected_zones`: PHP's
    TypeError), `list/0`, `list/7` (`[]`), `zones` (a list for zone 0 only), `disconnect`
    (one lab session; an unknown id: `{"terminateCause":"UNKNOWN"}`; a GET), `connect` (the
    raw configd string);
  - vouchers: `list_providers`, `list_voucher_groups/labvouchers`, `list_vouchers` (an unused
    voucher's `starttime` masked as live), `generate_vouchers` (count 2; passwords masked),
    `expire_voucher`, `drop_expired_vouchers`, `drop_voucher_group`, an unknown provider;
  - `vouchers_never_reach_configd_or_logs`;
  - UI: Templates' upload posting the file as base64 `content`; Sessions' zone filter posting
    `selected_zones` and Disconnect posting `sessionId`; Vouchers' generate dialog downloading
    `username,password,vouchergroup,expirytime,validity` rows; the CORS origins field shown
    only in advanced mode with `listed`.
- [ ] **Step 2: Run them.** Expected: fail (404, no such page).
- [ ] **Step 3: Implement** them (the helper answers on stdout, its request in a 0600 file).
- [ ] **Step 4: Parity:** `/ui/captiveportal`, `/ui/captiveportal/session`,
  `/ui/captiveportal/voucher`, `/ui/diagnostics/log/core/portalauth`, then `--self-check`.
  Expected: match.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Captive Portal: sessions, vouchers and the pages".

### Task 9: Parity for Services, and the record

**Files:**
- Create `tools/parity/sets/ntp.json`, `monit.json`, `ids.json`, `portal.json` (every read and
  refused save of Tasks 1–8; no succeeding save, delete, reconfigure, `update_rules`,
  `drop_alert_log`, voucher generation or disconnect). Masks in `tools/parity/src/masks.js`
  only for values that move between two stock reads (NTP's `when`/`poll`/`reach`/`offset`,
  a voucher's `starttime`).
- Modify `README.md` (Status: Services part 3, 59 of 59 models), `tools/release/README.md` (the
  four states and their sets).
- Modify `crates/ferrowall-api/src/unbound/settings.rs`: Unbound's set, delete and toggle
  actions without a required uuid answer 404 (part 2's ledger left it for here), with
  recorded cases `unbound_settings_*_no_uuid` on `unbound`.

- [ ] **Step 1: The Unbound uuid gap:** record the cases, watch them fail, fix with
  `router::required()`, watch them pass.
- [ ] **Step 2: Each state** (`ntp`, `monit`, `ids`, `portal`), from a reset: the helpers
  (`port/test/configure.sh`), the wizard trigger cleared, this build deployed; `bin/parity.mjs`
  over its pages and `--self-check`; `bin/api.mjs --set sets/<state>.json --verify-config`.
  Expected: match, every change detected, `config.xml` unchanged.
- [ ] **Step 3: The whole area:** every Services page of parts 1–3 in its own state again
  (`unbound`, `dhcp`, `dnsmasq` and the four above). Expected: match.
- [ ] **Step 4: Run `bin/menu.mjs`** as `root`, `limited` and `deutsch`. Expected: 0
  differences.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Parity: Services" with the run's results. Push, check `gh
  run list --branch rebuild`, then run `scratch.sh reset`.
