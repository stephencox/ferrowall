# ferrowall Lobby part 3: the remaining dashboard widgets: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every widget the stock 26.7.10 dashboard offers draws in ferrowall as its
`www/js/widgets/<Name>.js` draws it, so no frame shows "Failed to load widget" any more.
This part adds the last fourteen:
- CARP Status, Firewall States, Thermal Sensors, Monit Status, Certificates;
- IPsec Leases, IPsec Tunnels, WireGuard, OpenVPN Client Connections, OpenVPN Server
  Connections;
- Dnsmasq DHCP, Kea DHCP, Live Log, Health Graph.

The frame gains what they need, and each widget passes its parity run.

Lobby closes with this part: part 1 (2026-12-06, rebuild 4e0d8b0: License, Password, the
frame, seven widgets), part 2 (2026-12-08, d637dd4: the default dashboard's other eight),
**part 3 (this plan)**. After it every area in the menu (System, Interfaces, Firewall, VPN,
Services, Power, Reporting, Lobby) has its plan done.

**Architecture:** Follows Lobby part 2's plan and ledger:
- **No server work.** Every endpoint these widgets read is already ported:
  - `diagnostics/interface/get_vip_status`, `diagnostics/firewall/pf_states`,
    `diagnostics/system/system_temperature`, `monit/status/get/xml`;
  - `trust/{ca,cert}/search`, `ipsec/connections/is_enabled`, `ipsec/leases/pools`,
    `ipsec/sessions/{search_phase1,connect,disconnect}`;
  - `wireguard/general/get`, `wireguard/service/show`,
    `openvpn/service/{search_sessions,kill_session}`;
  - `dnsmasq/settings/get`, `dnsmasq/leases/search`, `kea/dhcpv{4,6}/get`,
    `kea/leases{4,6}/search`;
  - `diagnostics/log/core/<scope>/live`, `diagnostics/systemhealth/{get_rrd_list,
    get_system_health,export_as_csv}`, and `core/menu/search` (Live Log's sources).

  A task that finds one answering unlike stock fixes it there, under a ruling.
- **Twins by path.** `www/js/widgets/<Name>.js` → `ui/src/dashboard/widgets/<Name>.tsx`.
  `opnsense_widgets.js`'s options dialog and `createGridItem()` → `WidgetManager.tsx`.
- **Charts stay ours.**
  - Health Graph draws with the Health page's `healthSeries`/`minRange`
    (`ui/src/views/diagnostics/health.tsx`) and `TimeChart`.
  - Thermal Sensors' bars are plain boxes.
  - Firewall States is `GaugeWidget`, as Mbuf is.

**Tech Stack:** As the earlier area plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 12
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md` (Lobby).

## Global Constraints

- **Lobby parts 1 and 2's Global Constraints apply whole**, and their ledgers' rulings
  stand (`2026-12-06-ferrowall-lobby-1.ledger.md`, `2026-12-08-ferrowall-lobby-2.ledger.md`).
  Among them:
  - no lint bypass of any kind, no `unsafe`, and no `dangerouslySetInnerHTML`;
  - text from the box goes through `decodeEntities` as text;
  - Announcements is never on a layout on the throwaway;
  - 26.7.10 on the throwaway only, reset after each session; tunnels are killed by PID;
  - `sh tools/ci-local.sh` before every push, then `gh run list --branch rebuild` green.
- **The widgets' buttons act on the box.** IPsec Tunnels connects and disconnects a
  phase 1, and OpenVPN Client Connections kills a session. They are tested on stubbed
  answers only; parity loads the dashboard and never clicks them.
- **Every bug found in stock's PHP or widget JS** goes into `docs/upstream-php-bugs.md`.
  Re-read it before writing, since the bug-doc session edits and triages it. Check each on
  the throwaway (the vpn parity state has live tunnels) or by reading:
  - Monit.js runs `$.each` over `status.service`. With one service the XML-to-JSON answer
    makes it an object, so its fields are walked as services;
  - ThermalSensors.js labels the clamped value (`Math.max(1, Math.min(100, t))`), so 105 °C
    reads 100°C. Its "not available" text replaces the canvas, so sensors that appear later
    are never drawn;
  - OpenVPNClients.js and OpenVPNServers.js replace the table's container with their "none"
    message, so connections that appear later aren't shown until a reload;
  - IpsecTunnels.js upserts rows by `ikeid ?? ''`, so defunct tunnels overwrite each other,
    and rows are never removed. CARP's rows are never removed either;
  - KeaLeases.js asks v4 and v6 for `leasesToShow` each, showing up to twice that, and its
    summary's "Active/Inactive/Total" are untranslated;
  - LiveLog.js inserts each log line as HTML (`.html(entry.line)`).

## Review Focus

1. **Nothing, then something.** VPN off, no sensors, no OpenVPN sessions, no leases: the
   widget shows stock's message, and draws rows once there are some. Stock's replaced
   containers never recover; that difference is ledgered. Pinned in Task 2 by "sensors that
   appear later are drawn" and in Task 3 by "connections that appear later are shown".
2. **Actions mid-tick.** IPsec connect and disconnect, and OpenVPN kill:
   - the control spins and the list isn't redrawn by ticks;
   - other controls do nothing, and the list is asked again after;
   - kill retries with the common name when the session id answers `not_found`.

   Pinned in Task 3 by "connect locks the tunnels until it is done" and "a kill not found
   by id is retried by common name".
3. **Markup from the box.** A log line `&lt;b&gt;x&lt;/b&gt;`, a certificate's description,
   a Monit service name and a tunnel's description show as text, never as elements. Pinned in
   Task 4 by "a log line's markup is text" and in Task 2 by "a certificate's description is
   text".
4. **Answers shaped by count.** Monit with one service (an object, not a list), and Health's
   empty RRD list (no categories: stock throws, so "Failed to load widget"). Pinned in Task 2
   by "one Monit service" and in Task 4 by "no health data fails as stock's".
5. **Saved options naming what's gone.**
   - Health Graph's saved category or subject that no longer exists falls back to the first
     (`_normalizeConfig`).
   - Certificates' hidden item that no longer exists is ignored.
   - Live Log's saved source the user can't reach falls back to `system`, else the first;
     none at all shows "No access".

   Pinned in Task 4 by "a saved graph that's gone falls back to the first" and "no log
   source says No access".

---

### Task 1: The frame for the last widgets

**Files:**
- Modify `ui/src/dashboard/Widget.tsx` (+ `Widget.test.tsx`), `ui/src/dashboard/stream.ts`
  (+ `stream.test.tsx`), `ui/src/dashboard/WidgetManager.tsx` (+ `WidgetManager.test.tsx`)
  and `ui/src/test/widget.tsx` (`renderWidget` passes `onTitle`).

**Interfaces:**
- Produces:
  - `export function useWidgetLoad<T>(tick: number, key: string, load: () => Promise<T>):
    T | undefined` (in `Widget.tsx`).
    - `load` runs on each tick and whenever `key` changes, under `useWidgetData`'s rules:
      `begin`/`end`, the 20 s timeout, failure shown, a late answer dropped.
    - `useWidgetData(path, tick)` becomes `useWidgetLoad(tick, path, () => call("GET",
      path))`.
    - Multi-step and POST reads use it (IPsec, WireGuard, OpenVPN, Dnsmasq, Kea,
      Certificates).
  - `useEventStream(path, onMessage: (data: unknown, type: string) => void, options?: {
    events?: string[]; raw?: boolean; onClosed?: () => void })`.
    - `events` are named event types listened to beside `message`.
    - `raw` hands the data string unparsed.
    - `onClosed` runs when the stream is left closed: closed by the server, or out of tries.
    - Part 2's widgets are unchanged (`onMessage(data)` still works).
  - `WidgetOption` gains `dependsOn?: string` and `optionsByValue?: Record<string,
    Array<{ value: string; label: string }>>`. With them, the field's choices are its
    parent's value's, and its value is kept if still a choice, else the first (the dialog's
    `updateOptions`).
  - `WidgetType.optionsFrom` becomes `string | string[]`. For a list, `options` is given
    the list of answers in order.
  - `WidgetType` gains `w?: number`: the width a new one gets (Health Graph's 4).
  - `WidgetProps` gains `onTitle: (title: string | undefined) => void`. The frame shows the
    title given in place of the metadata's, as `callbacks.updateTitle`; `undefined` puts
    the metadata's back.
  - **The saved-height cap.** A type with `maxHeight` is capped at its entry's saved `h`
    when the layout has one, else at `maxHeight`. This is `createGridItem()`'s
    `sizeToContent = persistedGridConfig.h`, which part 2 missed.

- [ ] **Step 1: Write the failing tests:**
  - `Widget.test.tsx`:
    - "a load runs each tick and when its key changes": the second request comes when the
      key changes, without waiting for the tick.
    - "a load that fails or hangs is as a request": a rejected load shows "Failed to load
      widget"; a hung one fails after 20 s, and the next tick loads again.
  - `stream.test.tsx`:
    - "named events are handed with their type": with `events: ["log", "keepalive"]`, a
      `log` event gives `(data, "log")`. With `raw`, the data string comes unparsed, and an
      empty `keepalive` reaches the handler as `""`.
    - "onClosed runs when the stream is left": once after `fail(2)` post-open, and once
      after the third unopened try.
  - `WidgetManager.test.tsx`:
    - "a dependent option follows its parent": a `category` select and a `subject` with
      `dependsOn: "category"`. Changing the category lists its subjects and picks the first;
      a saved subject still listed stays.
    - "options from several answers": `optionsFrom: ["/api/a", "/api/b"]`; `options`
      receives both answers in order.
    - "a widget can retitle its frame": `onTitle("Health Graph: System — cpu")` shows that
      title; `onTitle(undefined)` restores the metadata's.
    - "a capped widget is capped at its saved height": `maxHeight` 650, saved `h` 300,
      measured 900 → placed `h` 300 and the next widget at `y` 310.
    - "a new widget takes its type's width": Add with `w: 4` places it 4 wide.
- [ ] **Step 2: Run them.** Run `cd ui && npx vitest run src/dashboard`. Expected: FAIL.
- [ ] **Step 3: Implement.**
  - The stream's named events are `addEventListener(type, …)` on each source it opens.
  - `onClosed` runs from the same places the stream is left closed now.
- [ ] **Step 4: Run them.** Expected: PASS; part 1 and 2's dashboard tests still pass. Then
  lint and typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Lobby: the dashboard frame's loads, named stream events,
  dependent options and saved-height caps".

### Task 2: CARP, Firewall States, Thermal Sensors, Monit and Certificates

**Files:**
- Create `ui/src/dashboard/widgets/{Carp,FirewallStates,ThermalSensors,Monit,Certificates}.tsx`
  and their tests; register them (`index.ts`, `index.test.ts`).

**Interfaces:**
- Consumes: Task 1's `useWidgetLoad`, `optionsFrom` list; part 2's `GaugeWidget`,
  `TableWidget`, `withDefaults`, `renderWidget`, `recording()`.
- Produces: `Carp`, `FirewallStates`, `ThermalSensors`, `Monit`, `Certificates`, keyed by
  module file.

- [ ] **Step 1: Write the failing tests.** Answers are the recordings `monit_status_get_xml`,
  `trust_ca_search`, `trust_cert_search` (and their `_empty` cases) and golden.json's
  `systemTemperatureAction` (`[]`), or the test's own in stock's shape.
  - **CARP** (`maxHeight` 650):
    - "each VHID with its addresses": rows grouped by `interface` + `vhid`.
      - The `carp` entry is the primary, linked `<interface> @ VHID <vhid>` to
        `/ui/interfaces/vip#search=<interface>` in a new tab.
      - Then a badge of `status_txt` (green for `MASTER`) titled `vhid_txt`, and
        `<subnet> (CARP IP)`.
      - Each alias follows as `<subnet> (IP Alias)`.
      - A group without a carp entry isn't shown.
    - "no VIPs links to their page": `{"rows": []}` shows `No CARP Interfaces configured.
      Click to configure CARP.` linked to `/ui/interfaces/vip`.
    - "a VHID gone leaves the table": stock keeps it; ledger that.
  - **Firewall States** (tick 60 s, `minW` 1): "states in use of the limit": `{current:
    "1200", limit: "100000"}` gives a gauge of Used/Free, `1.20%` and `(1200 / 100000)`.
  - **Thermal Sensors** (`optionsFrom` `/api/diagnostics/system/system_temperature`):
    - "a bar per chosen sensor":
      - each bar is labelled `<type_translated> <device_seq>`, its text `<temperature>°C`;
      - it is green under 70, amber from 70, red from 80, its width the temperature clamped
        to 1–100 %;
      - its title is `<device>: <t>°C / <f>°F`, with `f` to one decimal;
      - the help text `CPU thermal sensors often measure the same temperature for each CPU.`
        sits by the widget's top.
    - "a hot sensor reads its own temperature": 105 → `105°C` on a full bar. Stock prints
      the clamped 100; log the bug and ledger it.
    - "no sensors links to the settings": `[]` shows `Thermal sensors not available or not
      configured.` linked to `/system_advanced_misc.php`.
    - "sensors that appear later are drawn": `[]` then two sensors on the next tick.
    - "the options": every sensor, all by default.
  - **Monit**:
    - "each service with its state and type": the recording's services.
      - Each has a dot (green for status `"0"`, else red) named OK or Failed.
      - Each has its type's name (`@attributes.type` 0–8 → Filesystem … Network).
      - Each name links to `/ui/monit/status`.
    - "one Monit service": `status.service` as an object is one row. Log the stock bug.
    - "Monit off links to its settings": `result` not `ok` shows `Monit is disabled or not
      configured.` linked to `/ui/monit`.
  - **Certificates** (tick 180 s, `maxHeight` 650, `optionsFrom` both searches; fake time
    2026-12-08):
    - "sorted by expiry with their state": CAs and certificates in one list by `valid_to`.
      - An expired one has an unlocked red icon, "Expired", and `Expired on <date>`.
      - One under 14 days is amber; the rest are green.
      - The text is `Expires in <n> days, <date>` (`toLocaleDateString()`).
      - The common name sits under the description.
      - The description links to `/ui/trust/{ca|cert}#edit=<uuid>`, or `#search=<uuid>`
        for a uuid without `-`.
    - "a certificate's description is text": `a&amp;b &lt;i&gt;` shows `a&b <i>`.
    - "hidden ones aren't listed": a saved `hiddenItems` hides those; a hidden uuid that's
      gone changes nothing.
    - "none says so": both empty shows `No certificates to display.` (not a link).
    - "the options": CAs by description, then certificates by common name (else
      description), none hidden by default.
- [ ] **Step 2: Run them.** Expected: FAIL (no modules).
- [ ] **Step 3: Implement** them over the frame.
- [ ] **Step 4: Run them.** Expected: PASS; then lint and typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Lobby: the CARP, Firewall States, Thermal Sensors, Monit
  and Certificates widgets".

### Task 3: IPsec, WireGuard and OpenVPN

**Files:**
- Create `ui/src/dashboard/widgets/{IpsecLeases,IpsecTunnels,Wireguard,OpenVPNClients,OpenVPNServers}.tsx`
  and their tests; register them.

**Interfaces:**
- Consumes: Task 1's `useWidgetLoad`; part 2's `TableWidget`, `formatBytes`, and the
  locked-list pattern of `Services.tsx` (a key frozen while an action runs).
- Produces: `IpsecLeases`, `IpsecTunnels`, `Wireguard`, `OpenVPNClients`, `OpenVPNServers`.

- [ ] **Step 1: Write the failing tests.** Answers are the recordings
  `ipsec_connections_is_enabled_{on,off}`, `ipsec_status_pools`, `ipsec_status_phase1`,
  `wireguard_general_get{,_off}`, `wireguard_show_all`, `openvpn_status_sessions_server` and
  `openvpn_status_sessions_client`, or the test's own. All are capped at 650.
  - **IPsec Leases** (tick 4 s):
    - "users online first":
      - the summary is `Users: <n> | Online: <n> | Offline: <n>`;
      - then each user (online first) with a coloured user icon named Online/Offline;
      - then the user's addresses, one per line.
    - "IPsec off" shows `IPsec is currently disabled. Click to configure IPsec.` linked to
      `/ui/ipsec/connections`, without asking `pools`. "No leases" shows `There are currently
      no leases.`.
  - **IPsec Tunnels**:
    - "tunnels connected first":
      - the summary is `Tunnels: <n> | Online: <n> | Offline: <n>`;
      - each phase 1 shows its description (or `N/A`), and `local | remote` linked to
        `/ui/ipsec/sessions#search=<name>`;
      - then `Install Time: <s>s`, `Phase2 disconnected`, or `Tunnel defunct` (no `ikeid`);
      - then the bytes down and up (`_formatBytes`, `N/A` for 0) when installed;
      - Connect (play) or Disconnect (cross) unless defunct.
    - "two defunct tunnels are both shown": stock overwrites one; log it.
    - "connect locks the tunnels until it is done": Connect POSTs
      `/api/ipsec/sessions/connect/<ikeid>` with `{"ikeid":"<ikeid>"}`. While it is
      unanswered the control spins, ticks don't redraw, and other controls do nothing. Then
      `search_phase1` is asked again. Disconnect does the same on `disconnect`.
  - **WireGuard**:
    - "peers online first":
      - only `type` `peer` rows, sorted online, stale, offline;
      - the summary is `Online: <n> | Stale: <n> | Offline: <n>`;
      - each peer has an icon by `peer-status`, and `<if> | <name>` linked to
        `/ui/wireguard/general#peers&search=<name>` in a new tab;
      - then its allowed IPs (or `N/A`);
      - with a handshake, its `latest-handshake-epoch` and its rx/tx bytes.
    - "WireGuard off" shows `Wireguard is currently disabled. Click to configure
      Wireguard.` linked to `/ui/wireguard/general`; "no peers" shows `No tunnels connected`.
  - **OpenVPN Client Connections** (POST `search_sessions` with `{"type":["server"]}`):
    - "clients by server, busiest first":
      - each server's row is `Server <description>` and `Clients: <n>`;
      - its clients are sorted by bytes in + out;
      - each client shows a dot (red when `failed`, green with a status, else grey), its
        common name linked to `/ui/openvpn/status#search=<cn>`, its addresses joined by
        ` | `, `connected_since`, and its bytes (`_formatBytes(…, 0)`).
    - "a kill not found by id is retried by common name": Kill POSTs `kill_session`
      `{server_id, session_id}` from the id's two halves. On `{"status":"not_found"}` it
      posts again with `session_id` set to the common name, and the list is asked after.
      While that runs the list is locked, as IPsec's is.
    - "connections that appear later are shown": none (`No clients connected` linked to
      `/ui/openvpn/instances`) on one tick, then a client on the next.
  - **OpenVPN Server Connections** (POST `{"type":["client"]}`):
    - "each client instance as stock shows it":
      - a dot by `status` (connected/ok green, failed red, others amber, none grey and
        `Stopped`);
      - its description (or `Client`) linked to `/ui/openvpn/status#search=<description>`,
        then `real_address`;
      - when running, its virtual address, `connected_since`, and its bytes.
    - "none" shows `Not connected to any server` linked to `/ui/openvpn/instances`, and
      recovers on the next answer.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement** them over the frame.
- [ ] **Step 4: Run them.** Expected: PASS; then lint and typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Lobby: the IPsec, WireGuard and OpenVPN widgets".

### Task 4: Dnsmasq DHCP, Kea DHCP, Live Log and Health Graph

**Files:**
- Create `ui/src/dashboard/widgets/{DnsmasqLeases,KeaLeases,LiveLog,HealthGraph}.tsx` and
  their tests; register them. The registry test now names every module in `Core.xml` but
  none of ferrowall's own.

**Interfaces:**
- Consumes: Task 1's `useWidgetLoad`, `useEventStream` options, `dependsOn`, `onTitle`, `w`;
  `healthSeries`, `minRange`, `HealthAnswer` (`views/diagnostics/health.tsx`); `TimeChart`;
  `MenuSearchItem` (`shell/types.ts`).
- Produces: `DnsmasqLeases`, `KeaLeases`, `LiveLog`, `HealthGraph`.

- [ ] **Step 1: Write the failing tests:**
  - **Dnsmasq DHCP** (`maxHeight` 650; the recordings `dnsmasq_settings_get`,
    `dnsmasq_leases_search`):
    - "the newest leases under the pool's use":
      - POST `leases/search` with `{"rowCount": <leasesToShow>, "sort": {"expire":
        "desc"}}`;
      - a bar of `<p>% (<used> / <max> Leases)` (`lease_max` empty → 1000);
      - then each lease's hostname (`*` or none → `N/A`) with the laptop icon titled by its
        MAC, and its address linked to `/ui/dnsmasq/leases#search=<address>`.
    - "Dnsmasq off" links `Dnsmasq is currently disabled.` to
      `/ui/dnsmasq/settings#general`; no leases links `No leases found.` to
      `/ui/dnsmasq/leases`. Options: Leases to show, 2/5/10/20/30/40/50, default 2.
  - **Kea DHCP** (the recordings `kea_v4_get`, `kea_v6_get`, `kea_leases_v4_search`,
    `kea_leases_v6_search`):
    - "v4 and v6 leases together":
      - both families' leases sorted by `expire` (newest first), `leasesToShow` in all;
      - stock shows that many of each, so log it and ledger the difference;
      - the summary `Active: <n> | Inactive: <n> | Total: <n>` adds both families' stats;
      - each address links to `/ui/kea/dhcp/leases4#search=` or `leases6#search=`.
    - Both off links `Kea is currently disabled.` to `/ui/kea/dhcp/v4#settings`.
  - **Live Log** (`maxHeight` 650; sources from `/api/core/menu/search?q=`, the stream
    `FakeEventSource`):
    - "the system log by default":
      - the sources are the menu's `/ui/diagnostics/log/core/<scope>` entries, labelled
        `<first>: <last>` under "Log Files", else `<first>: <second-to-last>`;
      - the default is `system`, else the first;
      - the summary row is `Source: … | Threshold: Notice | Lines: 25`;
      - the stream is `/api/diagnostics/log/core/system/live?offset=25&searchPhrase=&
        severity=Emergency%2CAlert%2CCritical%2CError%2CWarning%2CNotice` (stock's
        `encodeURIComponent`).
    - "entries newest on top, the line count kept":
      - `message` events before the first `log` or `keepalive` are the backlog, then only
        `log` events count;
      - each entry is `<timestamp> · <severity> · <process> · <line>`, empty and `null`
        parts left out;
      - at most `lineCount` rows are kept.
    - "a log line's markup is text": `&lt;b&gt;x&lt;/b&gt;` shows `<b>x</b>` as text. Stock
      inserts it as HTML; log it.
    - "no log source says No access": no menu entry under the prefix, an entry that isn't
      JSON, or a stream closed before any data shows `No access`.
    - "the options": source, threshold (default Notice), lines 5/10/25/50/100 (default 25),
      and the search filter (placeholder `e.g. dhcp error`). Changing them restarts the
      stream with the new query.
  - **Health Graph** (tick 60 s, `minW` 3, `w` 4, `maxHeight` 450, dialog title
    `Health Graph`; the health page's test fixtures):
    - "the chosen graph, retitled":
      - `get_system_health/<subject>-<category>/<granularity>` is asked, and drawn with
        `healthSeries` on a stepped `TimeChart` with zoom;
      - the frame's title is `Health Graph: <Category> — <subject descr or subject>`;
      - Reset zoom clears the range, and Export opens
        `/api/diagnostics/systemhealth/export_as_csv/<system>/<granularity>`;
      - ticks keep the zoom; a changed option resets it.
    - "a saved graph that's gone falls back to the first": the category, then the subject.
    - "no health data fails as stock's": an empty RRD list shows "Failed to load widget".
    - "the options": Category (capitalised) and Subject (`dependsOn: "category"`, labelled
      by interface `descr`), Granularity (the four choices, default `0`), Stacked and
      Logarithmic checkboxes.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement** them over the frame.
- [ ] **Step 4: Run them.** Expected: PASS; then lint and typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Lobby: the Dnsmasq, Kea, Live Log and Health Graph
  widgets".

### Task 5: Parity for Lobby part 3

**Files:**
- Modify `README.md` (Status: Lobby part 3, Lobby whole) and `tools/release/README.md`
  (the layouts in each state).

- [ ] **Step 1: Run the golden state.**
  - Use the scratchpad's `parity_state.sh golden`.
  - `lobby_layouts.php` gives root part 1's and part 2's widgets plus this part's fourteen
    (never Announcements); `readonly` keeps the default less Announcements.
  - Run `bin/parity.mjs` over `/ui/core/dashboard` as root, then `--self-check`.
  - Run the menus as root, `limited` and `deutsch`.
  - Run `lobby.json` and `reads.json` with `--verify-config`.
  - Check configd's log for `Fetching product information feed`.

  Expected:
  - the page matches and every change is detected;
  - menus have 0 differences;
  - sets are 7/7 and 20/20 with `config.xml` unchanged;
  - no feed fetch.

  Read both captures by hand for the fourteen widgets' static texts. Parity doesn't compare
  live text (part 2's ruling).
- [ ] **Step 2: Run the vpn state.** Use `parity_state.sh vpn`, with root's layout holding
  the IPsec, WireGuard and OpenVPN widgets. Compare `/ui/core/dashboard` the same way.
  Expected: match, with the tunnels' and sessions' rows read by hand on both sides; nothing
  clicked.
- [ ] **Step 3: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 4: Commit.** Message: "Parity: Lobby part 3" with both states' results. Push,
  check `gh run list --branch rebuild`, then run `scratch.sh reset`.
