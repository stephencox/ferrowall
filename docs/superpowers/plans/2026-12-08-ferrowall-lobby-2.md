# ferrowall Lobby part 2: the default dashboard's other widgets: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The stock 26.7.10 default dashboard draws whole in ferrowall: Interfaces,
Interface Statistics, Firewall, Gateways, Services, Traffic Graph, CPU and Announcements
work as their `www/js/widgets/<Name>.js` do. The frame gains what they need: streamed
widgets, ticks that wait for the last answer, recovery after a failed draw, the widget's
width in pixels, options built from an endpoint's answer, and stock's height caps. Each
widget passes its parity run.

Lobby is split as Reporting was: part 1 (done 2026-12-06 at rebuild 4e0d8b0: License,
Password, the dashboard frame, seven widgets); **part 2 (this plan)**; part 3 the rest
(CARP, Thermal Sensors, Firewall States, Monit, Live Log, IPsec leases and tunnels,
WireGuard, OpenVPN clients and servers, Certificates, Dnsmasq and Kea leases, Health
Graph). Until part 3 lands, their frames show "Failed to load widget".

**Architecture:** Follows the Lobby part 1 plan and its ledger's rulings:
- **No server work.** Every endpoint these widgets read is already ported and recorded:
  - `interfaces/overview/interfaces_info`, `diagnostics/traffic/{interface,stream}`;
  - `diagnostics/firewall/stream_log`, `diagnostics/interface/get_interface_names`;
  - `routing/settings/search_gateway`, `core/service/{search,start,stop,restart}`;
  - `diagnostics/cpu_usage/{getcputype,stream}`, `core/dashboard/product_info_feed`.

  A task that finds an endpoint answering unlike stock fixes it there, under a ruling.
- **Twins by path.** `www/js/widgets/<Name>.js` → `ui/src/dashboard/widgets/<Name>.tsx`.
  BaseWidget.js's `openEventSource` → `ui/src/dashboard/stream.ts`. `opnsense_widgets.js`'s
  `WidgetInstance` tick → `WidgetManager.tsx`'s `Ticking`.
- **Charts stay ours.** Chart.js and Smoothie are replaced by the SVG charts already in
  `ui/src/charts`: `TimeChart` with `window` for the realtime and Smoothie lines, `PieChart`
  for the doughnuts. Stock's canvases aren't compared by parity, as in part 1.

**Tech Stack:** As the earlier area plans. No new crates and no npm packages.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 12
of `docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md` (Lobby).

## Global Constraints

- **Lobby part 1's Global Constraints apply whole**, and its ledger's rulings stand
  (`2026-12-06-ferrowall-lobby-1.ledger.md`). Among them:
  - no lint bypass of any kind, and no `unsafe`;
  - helpers aren't copied (`charts/*`, `html.ts`'s `decodeEntities`, `format.ts`,
    `grid/ModelGrid`'s `byteFormat`);
  - tunnels are killed by PID;
  - 26.7.10 on the throwaway only, reset after each session;
  - `sh tools/ci-local.sh` before every push, then `gh run list --branch rebuild` green.
- **Nothing reaches out.** Announcements reads `product_info_feed`, whose configd action
  fetches opnsense.org. It is tested on stubbed answers only. It is never put in a layout on
  the throwaway, and never in a parity set or layout. `parity_state.sh` saves `root` and
  `readonly` layouts without it before anything signs in, as in part 1.
- **Services' buttons start and stop services.** They are tested on stubbed answers only;
  parity loads the page and never clicks them.
- **Text from the box is text.** Session clients get entity-escaped strings from stock's
  streams and feed (part 1's ruling). Each value is shown through `decodeEntities` as text.
  Rule labels, interface names, descriptions and the feed's markup are never inserted as
  HTML (no `dangerouslySetInnerHTML`).
- **Every bug found in stock's PHP or widget JS** goes into `docs/upstream-php-bugs.md`.
  Re-read it before writing, since stephen-7a edits it. Check on the throwaway or by reading:
  - Firewall.js's `actIcons` has no `binat`, so a binat event's action cell prints
    `undefined`;
  - Firewall.js's tooltip callback is named `labels`, not `label`, so it never runs;
  - InterfaceStatistics.js upserts rows by interface and never removes one that has gone;
  - Traffic.js's first point is `bytes / 0` (elapsed time 0): `Infinity` or `NaN`.

## Review Focus

1. **A stream that won't open or drops.** stock gives each stream 5 s to open, tries 3
   times and then stops. It closes the stream when the page is hidden and reopens it when
   the page is shown, and leaving the dashboard closes it. Pinned in Task 1 by:
   - "a stream that never opens is tried three times, then left";
   - "a hidden page closes the stream and showing it reopens";
   - "leaving closes the stream and drops its messages".
2. **A slow endpoint.** The next tick waits for the last answer (part 1's deferred minor).
   A widget whose drawing threw draws again on its next good answer. Pinned in Task 1 by
   "a slow answer holds the next tick" and "a widget that failed to draw recovers on its
   next answer".
3. **Markup from the box.** A rule label `a&amp;b &lt;x&gt;` from the stream shows as
   `a&b <x>`, and a feed description `&lt;p&gt;Hi &lt;b&gt;there&lt;/b&gt;&lt;/p&gt;` shows
   as `Hi there`, never as elements. Pinned in Task 3 by "a rule's label is text" and in
   Task 2 by "a description's markup shows as its text".
4. **Interfaces and gateways that come and go.**
   - Gateways' default is every gateway the box has now, re-read on each answer.
   - Traffic's default is `lan` and `wan`, of those present.
   - Interface Statistics follows each answer, where stock keeps a gone interface's row.
     That deviation is ledgered as a ruling.

   Pinned in Task 2 by "a gateway added later is shown by default" and in Task 3 by "an
   interface gone from the answer leaves the table".
5. **Services clicked twice or mid-tick.** While an action runs, its icon spins. Ticks
   don't redraw the list, and the other buttons do nothing. Afterwards the list is asked
   again. Pinned in Task 2 by "a service action locks the list until it is done".

---

### Task 1: The frame for streamed and slow widgets

**Files:**
- Create `ui/src/dashboard/stream.ts` (+ `stream.test.tsx`), and `ui/src/test/eventSource.ts`
  (a fake `EventSource` for every test).
- Modify `ui/src/dashboard/Widget.tsx` (+ create `Widget.test.tsx`),
  `ui/src/dashboard/WidgetManager.tsx`, `WidgetManager.test.tsx`, and
  `ui/src/test/widget.tsx` (`renderWidget` passes `width: 1000` and `columns: 12` unless it
  is given others).

**Interfaces:**
- Produces:
  - `export function useEventStream(path: string | null, onMessage: (data: unknown) =>
    void): void` (in `stream.ts`). `null` keeps the stream closed. Each message's `data` is
    JSON-parsed, and a message that doesn't parse is dropped.
  - `WidgetProps` gains `width: number` (the item's width in px: the grid's width × `w` /
    `columns`) and `columns: number` (the grid's, 1, 3 or 12).
  - `WidgetType` gains `maxHeight?: number`. In px, it is stock's numeric `sizeToContent`;
    the item is placed at most this tall and its content scrolls.
  - `WidgetType` gains `optionsFrom?: string`: the path whose answer `options` is built
    from. `options` becomes `(translations: Record<string, string>, answer?: unknown) =>
    Record<string, WidgetOption>`. For a type with `optionsFrom`:
    - the options dialog GETs that path when it opens;
    - the manager passes the saved config as it is;
    - the widget applies `withDefaults(config, options(translations, itsAnswer))` itself.
  - `FakeEventSource` (in `test/eventSource.ts`) has these members:
    - static `instances`;
    - `url`, `readyState`, `closed`;
    - `open()`, `message(data: unknown)`, `fail(readyState: 0 | 2)`.

    `installEventSource()` stubs the global through `vi.stubGlobal`, with `CONNECTING`,
    `OPEN` and `CLOSED`.

- [ ] **Step 1: Write the failing tests:**
  - `stream.test.tsx`:
    - "a stream opens on its path and hands each message's JSON": `/api/x`. Messages
      `{"a":1}` and `not json` give one call with `{a: 1}`.
    - "a stream that never opens is tried three times, then left": fake timers. There are
      three instances 5000 ms apart, each closed before the next. At 20 s there are still
      three.
    - "an open resets the tries": open, then `fail(0)`. The browser reconnects with no new
      instance, then a fresh timeout cycle allows three more.
    - "a closed stream isn't reopened": `fail(2)` closes it and makes no new instance.
    - "a hidden page closes the stream and showing it reopens": `document.hidden` stubbed,
      `visibilitychange` dispatched.
    - "leaving closes the stream and drops its messages": unmount, then `message()` → no call.
  - `Widget.test.tsx`:
    - "a slow answer holds the next tick": `tickTimeout` 10 and a GET answering after
      15 s. The second GET goes at 25 s, not before (at 24.9 s there is still one).
    - "a widget that failed to draw recovers on its next answer": its component throws on
      `{}` and draws `ok` on `{"v":1}`. The first answer `{}` shows `Failed to load widget`;
      the next tick's `{"v":1}` shows `ok`.
    - "a widget without requests still ticks": `tick` reaches 2 after `2 × tickTimeout`.
  - `WidgetManager.test.tsx`:
    - "a capped widget is placed at its cap": a type with `maxHeight: 650` measuring 900
      is placed with `h` 650, and the next widget below it starts at `y` 650.
    - "options built from an answer": a type with `optionsFrom: "/api/o"`. Opening its
      options GETs `/api/o` and lists the choices built from the answer.
    - "a widget is told its width": grid width 1200, `w` 4 → `width` 400, `columns` 12.
- [ ] **Step 2: Run them.** Run `cd ui && npx vitest run src/dashboard`. Expected: FAIL
  (no `stream.ts`; the timing, recovery, cap, options and width tests fail on assertions).
- [ ] **Step 3: Implement.**
  - **`useEventStream`.** It follows BaseWidget.js's `openEventSource`/`closeEventSource`
    and `onVisibilityChanged`, with `timeoutPeriod` 5000 and `retryLimit` 3. The retry count
    lives across reopenings, so exhausted means exhausted until the widget is drawn again.
  - **The tick.** It re-arms as `_runTick` does: the next tick is `tickTimeout` after the
    last of this tick's requests settles. `WidgetStatus` gains `begin(): () => void`, which
    `useWidgetData` calls per request. `Ticking`'s effect on `[tick]` runs after its
    children's effects, so it sees every request begun.
  - **Recovery.** `Guard` resets when `tick` changes.
- [ ] **Step 4: Run them.** Expected: PASS. Then `npm run lint`, `npm run typecheck`, and
  the whole `npx vitest run` (part 1's widget and manager tests still pass).
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Lobby: the dashboard frame's streams, ticks after the
  answer, recovery and width".

### Task 2: Interfaces, Gateways, Services and Announcements

**Files:**
- Create `ui/src/dashboard/widgets/{Interfaces,Gateways,Services,Announcements}.tsx` and
  their tests. Register them in `widgets/index.ts` and extend `index.test.ts`.

**Interfaces:**
- Consumes: Task 1's `WidgetProps.width`, `maxHeight`, `optionsFrom`, `withDefaults`;
  part 1's `TableWidget`, `useWidgetData`, `renderWidget`, and `recording()`
  (`ui/src/test/recorded.ts`).
- Produces: `Interfaces`, `Gateways`, `Services`, `Announcements` (`WidgetType`s), keyed
  `Interfaces.js`, `Gateways.js`, `Services.js`, `Announcements.js`.

- [ ] **Step 1: Write the failing tests.** Each widget is drawn as its `.js` draws it. The
  answers are the recordings `interfaces_overview_info` and `routing_search_two`, or the
  test's own in stock's shape.
  - **Interfaces** (`maxHeight` 650, tick 10 s):
    - "only enabled, configured, non-virtual interfaces are listed": the recording gives one
      row, `LAN`, with status `up` (a success-coloured plug named "up"). Its name links to
      `/interfaces.php?if=lan`. The media reads `10Gbase-T <full-duplex>` and the addresses
      `10.0.2.15/24`. Loopback (`virtual` 1) and the unassigned rows are absent.
    - "the media column hides at 450 px or narrower": `width` 450 hides it, 451 shows it.
    - "cell_mode stands in for media": a row without `media` shows its `cell_mode`.
  - **Gateways** (`maxHeight` 650, `optionsFrom` `/api/routing/settings/search_gateway`):
    - "each gateway as stock shows it":
      - `LAN_GW (active)` links to `/ui/routing/configuration#edit=%3Cuuid%3E` in a new tab,
        with address `10.0.2.2` and an "Online" success dot. Rows are keyed by position (the recording repeats `<uuid>`).
      - `OFFNET_GW` has a warning dot named `Misconfigured Gateway IP`.
      - Neither shows RTT, RTTd or Loss (`~`).
      - Separately, a row with `delay` `1.2 ms`, `stddev` `0.3 ms` and `loss` `0.0 %` shows
        `RTT: 1.2 ms`, `RTTd: 0.3 ms` and `Loss: 0.0 %`. An `Offline` status is a danger
        dot.
    - "no gateways links to their page": `{"rows": []}` shows `No Gateways configured.
      Click to configure gateways.` linked to `/ui/routing/configuration`.
    - "the chosen gateways only": the recording masks both uuids as `<uuid>`, so this
      test and the next use the test's own rows with distinct uuids. Config
      `{gateways: ["u2"]}` over rows `u1`, `u2` shows only `u2`.
    - "a gateway added later is shown by default": with no saved choice, a second tick's
      answer with a third gateway shows all three.
  - **Services** (`maxHeight` 650):
    - "services sorted with their controls": rows given in the order `b`, `a`, `c` show
      `a`, `b`, `c` by description (`localeCompare`).
      - A running service has Stop and Restart.
      - A stopped one has Start.
      - A locked one has Restart only.
      - Each is titled `<description> (running|stopped)`.
    - "a service action locks the list until it is done": click Stop on `a` → POST
      `/api/core/service/stop/a`. While it is unanswered:
      - its icon spins;
      - a tick doesn't re-ask search;
      - another button does nothing.

      After the answer, search is asked again.
    - "no services links to the services page": `{"rows": []}` shows `No services found`
      linked to `/ui/core/service`.
  - **Announcements** (`maxHeight` 350, tick 3600 s):
    - "each item as stock shows it": the title, then `pubDate` linked to `link` in a new
      tab, then the description.
    - "a description's markup shows as its text": the description
      `&lt;p&gt;Hi &lt;b&gt;there&lt;/b&gt;&lt;/p&gt;` shows `Hi there`, with no `p` or `b`
      element.
    - "no items says the feed is unreachable": `{"items": []}` shows
      `Unable to contact information feed.`.
- [ ] **Step 2: Run them.** Run `cd ui && npx vitest run src/dashboard/widgets`.
  Expected: FAIL (no modules).
- [ ] **Step 3: Implement** them over the frame.
  - Services' actions POST through `call()` with an empty body, as stock's `ajaxCall`
    does.
  - Announcements' description is the stripped text of the decoded string: stock parses it
    twice and so renders the feed's HTML. Ledger that as a ruling.
- [ ] **Step 4: Run them.** Expected: PASS; then lint and typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Lobby: the Interfaces, Gateways, Services and
  Announcements widgets".

### Task 3: Interface Statistics and Firewall

**Files:**
- Create `ui/src/dashboard/widgets/{InterfaceStatistics,Firewall}.tsx` and their tests;
  register them.
- Modify `ui/src/charts/PieChart.tsx` (+ test). Add `legendLimit?: number` (the legend
  names only the `n` largest slices) and `percentages?: boolean` (default `true`; Chart.js
  doughnuts draw none, so these two pass `false`).

**Interfaces:**
- Consumes: Task 1's `useEventStream`, `WidgetProps.width`, `FakeEventSource`;
  `PieChart`, `CLASSIC_TEN`, `formatBytes`, `parseInteger`, `decodeEntities`; and the
  recordings `diagnostics_traffic_interface` and `diagnostics_neighbors_names`
  (`get_interface_names`: `{"vtnet0":"LAN","lo0":"Loopback"}`).
- Produces: `InterfaceStatistics`, `Firewall`, keyed `InterfaceStatistics.js` and
  `Firewall.js`. Also `export function ruleColor(scheme: "contrast" | "semantic", action:
  string, rid: string, index: number): string` (`_getColor` with `_shadeColor`).

- [ ] **Step 1: Write the failing tests:**
  - `PieChart.test.tsx`:
    - "the legend can be limited": 12 slices with `legendLimit` 10 name the 10 largest.
    - "percentages can be left off": no percentage text on the ring.
  - **Interface Statistics** (tick 10 s):
    - "at 700 px or wider, a table": headers Interface, Bytes In, Bytes Out, Packets In,
      Packets Out, Errors In, Errors Out, Collisions. The recording's row is `LAN` (linked
      to `/interfaces.php?if=lan`), `121.41 KB` (`_formatBytes`, by 1000), then the counts as `toLocaleString()`
      gives them.
    - "narrower, a doughnut": `width` 699 draws the PieChart. Each slice is an
      interface's packets in + out (LAN: 1165), with no legend at 450 or narrower and a
      legend wider than that.
    - "an interface gone from the answer leaves the table": a second tick without an
      interface drops its row. Stock keeps it; ledger this as a ruling.
  - **Firewall** (`FakeEventSource`, the interface names stubbed):
    - "the live log, newest first, five rows": from 700 px. Seven events show the last
      five, newest on top.
      - Columns: the action icon (pass, block, rdr/nat, each named by its action), the
        time as `Intl.DateTimeFormat(undefined, {hour: "numeric", minute: "numeric"})` of
        `__timestamp__`, the interface by name (`vtnet0` → `LAN`, an unknown one as
        sent), source, destination and `dstport` (or nothing).
      - The icon links to `/ui/diagnostics/firewall/log#field=rid&operator=%3D&value=<rid>`
        in a new tab, titled `@<rulenr> Label: <label>` with
        `Click to track this rule in Live View`.
    - "the events table keeps the five busiest rules": events for six rules with counters
      9, 1, 7, 3, 5, 2. The table lists the labels with counts 9, 7, 5, 3, 2, and a later
      event for a rule updates its count in place.
    - "a rule's label is text": the label `a&amp;b &lt;x&gt;` shows `a&b <x>`.
    - "narrower, a doughnut of the rules": `width` 699.
      - Each rule is a slice of its counter, labelled `<label> (<interface>)`.
      - The legend is limited to 10.
      - No event yet shows `Waiting for data...`.
      - A slice clicked opens the rule's log link (`window.open` stubbed).
    - "the colour schemes": `ruleColor("contrast", "block", rid, 3)` is `#d62728`.
      `ruleColor("semantic", "block", "01234567…", 0)` is `#b42122`, and
      `ruleColor("semantic", "pass", "fedcba98…", 0)` is `#217a21`. The options dialog
      offers High contrast / Semantic groups (default `contrast`).
    - "a binat event": shows the nat icon. Stock prints `undefined`: log the JS bug row
      and ledger a ruling.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.** Firewall opens `/api/diagnostics/firewall/stream_log` once the
  interface names have answered, as `onMarkupRendered` does. Its counters and rows live
  in state for the widget's life; nothing is kept after leaving.
- [ ] **Step 4: Run them.** Expected: PASS; then lint and typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Lobby: the Interface Statistics and Firewall widgets".

### Task 4: Traffic Graph and CPU

**Files:**
- Create `ui/src/dashboard/widgets/{Traffic,Cpu}.tsx` and their tests; register them. The
  registry test now names every default-dashboard module.

**Interfaces:**
- Consumes: Task 1's `useEventStream`, `optionsFrom`, `withDefaults`; `TimeChart`,
  `CLASSIC_TEN`.
- Produces: `Traffic`, `Cpu`, keyed `Traffic.js` and `Cpu.js`.

- [ ] **Step 1: Write the failing tests:**
  - **Traffic** (`optionsFrom` `/api/diagnostics/traffic/interface`, the stream
    `/api/diagnostics/traffic/stream/1`):
    - "in and out, per chosen interface": two Traffic In and Traffic Out charts (TimeChart,
      `window` 20000).
      - Each point is `round(bytes / elapsed × 8)` bits per second, with `elapsed` the
        change in the message's `time` since the interface's last message.
      - A first message (elapsed 0) draws no point. Stock pushes `Infinity`; ledger this.
      - Each interface is coloured from `CLASSIC_TEN` by its place in the message.
    - "lan and wan by default": no saved choice and interfaces `lan`, `wan`, `opt1` draw
      `lan` and `wan`. The options dialog lists all three by name.
    - "a changed choice applies to the next message": a saved `["opt1"]` draws `opt1` only.
  - **CPU** (the type from `/api/diagnostics/cpu_usage/getcputype`, the stream
    `/api/diagnostics/cpu_usage/stream`):
    - "the CPU type and the chosen graphs": the type's answer `["QEMU Virtual CPU (2 cores,
      2 threads)"]` shows as that text.
      - The default shows the Total graph only. A saved `["total","sys"]` shows Total and
        System, in stock's order (total, intr, user, sys).
      - Each message adds a point to every graph from its field. The line is `#d94f00` and
        the `window` 20000.
    - "graphs side by side when wide": `w × 2 > columns` lays them in a row, else a column
      (stock compares the item with half the page).
    - "the options": Graphs is a multiple choice of Total, Interrupt, User and System,
      defaulting to Total.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement** both over Task 1's stream.
- [ ] **Step 4: Run them.** Expected: PASS; then lint and typecheck.
- [ ] **Step 5: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 6: Commit.** Message: "Lobby: the Traffic Graph and CPU widgets".

### Task 5: Parity for Lobby part 2

**Files:**
- Modify `tools/parity/masks.js`, only if a value moves between the two sides' loads.
  Each mask is named in a ruling.
- Modify `README.md` (Status: Lobby part 2) and `tools/release/README.md` (the part-2
  layout).

- [ ] **Step 1: Set up the golden state.**
  1. Start from a reset with the build deployed. `parity_state.sh` saves the layouts
     without Announcements first, as in part 1.
  2. Save root a layout of part 1's seven widgets and part 2's seven others (no
     Announcements) through `lobby_layouts.php`'s path.
  3. Sign in to the stock GUI once, then check configd's log has no `Fetching product
     information feed`.
- [ ] **Step 2: Run the comparisons:**
  - `bin/parity.mjs` over `/ui/core/dashboard` as `root`, then `--self-check`;
  - the menus as `root`, `limited` and `deutsch`;
  - `reads.json` with `--verify-config`.

  Expected:
  - everything matches and every change is detected;
  - `config.xml` is unchanged and reads are 20/20;
  - menus have 0 differences;
  - configd's log still has no feed fetch.

  The live values (the firewall log's rows and counts, interface counters, the charts) are
  masked by widget, and only those.
- [ ] **Step 3: Run `sh tools/ci-local.sh`.** Expected: every job ok.
- [ ] **Step 4: Commit.** Message: "Parity: Lobby part 2" with the run's results. Push,
  check `gh run list --branch rebuild`, then run `scratch.sh reset`.
