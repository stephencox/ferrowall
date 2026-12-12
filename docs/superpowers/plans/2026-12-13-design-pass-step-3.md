# Design pass, step 3: custom tables, legacy forms and the last phone pages Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every page ferrowall draws works on a phone with no sideways scroll. The pages that
draw their own `<Table>` move onto one shared list component (a table on a desktop, cards on a
phone). The legacy form pages stack their label above the field below `md`. The two grid
features step 1 left behind (a header that stays in view, sorting on a phone) land. Desktop
parity stays as it is.

**Architecture:**
- **`ListTable`** (`ui/src/table/ListTable.tsx`) takes columns and rows. On a desktop it draws
  the same MUI table markup the pages draw today. Below `sm` it draws step 1's `GridCards`.
- **Stacked rows** (`ui/src/table/stack.ts`) are CSS only. They turn a two-column form row into
  label-above-field below `md` and leave the desktop DOM untouched. The shared `Row`/`Section`
  helpers apply them, so most form pages change by changing those helpers.
- **The parity tool's phone check** is widened first to every page ferrowall draws, so it
  measures this step.

**Already done, so no task here:**
- `TreeGrid`'s rule trees (Firewall Rules, the NAT pages) are cards on a phone since step 1:
  `ModelGrid` draws their buckets as `data-card-group` subheaders.
- The dashboard's widgets are outlined cards and its grid goes to one column on a phone;
  the phone check passes it.

**Tech Stack:** React 19, MUI 7, TypeScript strict, Vitest + Testing Library, Biome;
Playwright 1.65.1 in `tools/parity`.

**Spec:** `docs/superpowers/specs/2026-12-12-design-pass-design.md`. This is step 3 of "Order of
work": "The 42 custom-table pages and `TreeGrid`, page by page, plus the remaining
page-specific polish". Read also the "Lists", "Forms and dialogs" and "Verification" sections.

## Global Constraints

- Same pages, fields, menu structure, wording and actions as stock; only presentation changes.
  Every field stock has stays reachable on a phone (anti-goal).
- UI text is OPNsense's own msgids only, through `useTranslations()`. This plan adds no new
  string. Labels come from the page's existing column headers and buttons. Stock has no "Sort"
  string, so phone sorting uses the column names.
- `tools/parity/src/signature.js` is not changed. Parity runs at 1440×1000, the desktop layout,
  so desktop markup stays what each page draws today: the same cells, in the same order, with
  the same text. The full comparison proves it.
- Breakpoints are MUI's:
  - lists become cards below `sm` (600 px), as `ModelGrid` does;
  - form rows stack label-above-field below `md` (900 px), per the spec's "Forms and dialogs".
- Phone detection is ModelGrid's:
  `!useMediaQuery(theme.breakpoints.up("sm"), { defaultMatches: true, noSsr: true })`.
- No new npm dependency (downloads need Stephen's permission; never `npm ci`/`npm install`).
- Biome clean, TypeScript strict, no lint exemptions or disable comments; `ui/STYLE.md` rules;
  comments say what stock does where the code mirrors it.
- Commits:
  - use `git -c user.name="Stephen Cox" -c user.email="stephencoxmail@gmail.com" commit`;
  - the message ends `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`;
  - stage explicit paths.
- vitest runs from `ui/` with `--maxWorkers=2`; parity tool tests are `npm test` in
  `tools/parity`.
- **Throwaway VM** only:
  - `sh ~/vm/opn-26.7/scratch.sh start|reset`;
  - deploy: build the UI (`cd ui && npx --no-install vite build`), then
    `sh ~/vm/opn-26.7/deploy-ferrowall.sh`;
  - stock is on `127.0.0.1:10540`, ferrowall on `127.0.0.1:10544`;
  - test login through `PARITY_USER`/`PARITY_PASS`, never written to files;
  - wait for SSH on 10122 after `start` before deploying;
  - never the home gateway; the build VM never runs at the same time.
- Playwright scripts that aren't part of the tool live under `tools/parity/out/tmp/`
  (git-ignored).

## Review Focus

1. **A live list keeps its state.** On the firewall live log, new rows arrive every few seconds.
   An open details dialog stays open and shows the same record, and no card is duplicated as
   rows come in. Test in Task 5.
2. **Controls inside a card cell.** A control in a card works and doesn't also open the card:
   a download button (OpenVPN export), a link (firmware changelog), an install button
   (plugins) or a checkbox. Test in Task 2.
3. **An empty list on a phone** shows the page's own empty text, not a blank area, and a
   footer (totals, buttons) still shows. Test in Task 2.
4. **Long unbroken values in custom lists** wrap inside the card and never widen the page:
   package names, comments, log lines, certificate subjects. Test in Task 2; the phone check
   proves it live.
5. **A stacked form row keeps everything.** It still shows its "full help" text, the
   control's validation message, and any button in the row on a phone. Test in Task 3.

---

### Task 1: The phone check covers every page ferrowall draws

The check skips every `.php` address ("the `.php` pages are the stock GUI's"). That has been
wrong since ferrowall drew the legacy pages. Of 22 legacy pages measured at 390 px on
2026-12-13, 10 scroll sideways: diag_authentication, firewall_schedule_edit,
firewall_scrub(_edit), interfaces_ppps(_edit), services_ntpd, system_advanced_admin,
system_advanced_misc, system_general.

**Files:**
- Modify: `tools/parity/src/phone.js`, `tools/parity/bin/phone.mjs`
- Test: `tools/parity/test/phone.test.js`

**Interfaces:**
- Produces: `collect()` returns null only for a page that shows `main [data-php-gui]` (the
  "opens in the PHP GUI" placeholder), or one that redirects off ferrowall. The summary line
  is `skipped (PHP GUI): <n>`, as the timing script's is.

- [ ] **Step 1: Write the failing test.**
  - `isSpaUrl` is replaced by `isOwnUrl(url)`: true for `/ui/…` and for `/<name>.php…`
    paths.
  - Cases:
    - `isOwnUrl("/system_general.php") === true`;
    - `isOwnUrl("/interfaces.php?if=lan") === true`;
    - `isOwnUrl("/ui/cron") === true`;
    - `isOwnUrl("/api/core/menu/tree") === false`.
- [ ] **Step 2:** `cd tools/parity && npm test`. Expected: FAIL (`isOwnUrl` not exported).
- [ ] **Step 3: Implement.**
  - Switch `collect()` and `bin/phone.mjs` to `isOwnUrl`.
  - After opening a page, return null when `main [data-php-gui]` is present.
  - Print the skip count as above.
- [ ] **Step 4:** `npm test`. Expected: PASS.
- [ ] **Step 5: Baseline** on the throwaway (deploy the current tree first). Run
  `PARITY_USER=root PARITY_PASS=opnsense node bin/phone.mjs --rust http://127.0.0.1:10544 > out/phone-step3-base.log 2>&1`.
  Expected: the 6 known `/ui` failures plus the legacy pages that overflow. Copy the failing
  list into the ledger: it is this step's target list.
- [ ] **Step 6: Commit**: "Parity: the phone check covers the legacy pages".

### Task 2: ListTable, one list for a desktop and a phone

**Files:**
- Create: `ui/src/table/ListTable.tsx`
- Test: `ui/src/table/ListTable.test.tsx`

**Interfaces:**
- Consumes: `GridCards`, `CardItem` and `CardCommand` from `ui/src/grid/GridCards.tsx`
  (step 1).
- Produces:
  ```ts
  export interface ListColumn<T> {
    id: string;
    header: ReactNode;
    cell: (row: T, index: number) => ReactNode;
    /** The desktop cells' props as the page drew them (align, sx, width). */
    cellProps?: TableCellProps;
    headerProps?: TableCellProps;
    /** Its place on a phone's card. Default: the first column is the title, the rest go on
     * line two. "hide" is for a column whose actions `commands` gives. */
    card?: "title" | "status" | "hide";
  }
  export interface ListTableProps<T> {
    columns: ListColumn<T>[];
    rows: T[];
    rowKey: (row: T, index: number) => string;
    /** The card's Actions menu. On a desktop, the page's own column draws them. */
    commands?: (row: T) => CardCommand[];
    /** A tap on the card. */
    open?: (row: T) => void;
    /** A child row: indented on a phone (the desktop draws whatever its cells draw). */
    isChild?: (row: T) => boolean;
    /** What an open row shows under it. Desktop: a full-width row; phone: inside the card. */
    detail?: (row: T) => ReactNode | undefined;
    /** Selection on a phone; on a desktop the page's own checkbox column does it. */
    select?: {
      checked: (row: T) => boolean;
      onChange: (row: T) => void;
      all?: { checked: boolean; indeterminate?: boolean; onChange: () => void; label: string };
    };
    /** Rows above the column headers in the table head (firmware's search heading). */
    head?: ReactNode;
    /** Footer cells. Desktop: one TableFooter row; phone: an outlined box under the cards. */
    footer?: ReactNode[];
    /** Shown instead of rows when there are none (the page's own empty text). */
    empty?: ReactNode;
    size?: "small" | "medium";
    /** What the page's own `<Table>` carried (aria-label, sx), kept on the desktop. */
    tableProps?: TableProps;
  }
  export function ListTable<T>(props: ListTableProps<T>): JSX.Element;
  ```
  - The root element carries `data-grid=""` on both layouts, so the phone check counts its
    tables and cards. Cards carry `data-card`, as `GridCards` already does.

- [ ] **Step 1: Write the failing tests** in `ListTable.test.tsx`. Stub `matchMedia` as
  ModelGrid's tests do.
  - "on a desktop it draws the page's table": with `(min-width:600px)` true, a `table` holds
    one `th` per column in order, then one `tr` per row with the cells' content.
    `cellProps`/`headerProps`/`tableProps` reach the elements (an `aria-label` on the table,
    `align="right"` on a cell).
  - "on a phone each row is a card": no `table`; `[data-card]` count equals the row count.
    The title is the first column's cell, or the column marked `card: "title"`. A
    `card: "status"` column is beside it. `card: "hide"` columns are absent.
  - "the card's Actions menu runs the row's commands": clicking "Actions" lists the
    commands' labels, and clicking one calls its `run`.
  - "a control in a cell is its own" (Review Focus 2): a cell holding
    `<button>Install</button>` and `<a href="/x">link</a>`. Clicking either calls its own
    handler and not `open`. Clicking the card's title calls `open` with the row.
  - "an empty list on a phone shows the empty text and the footer" (Review Focus 3):
    `rows: []`, `empty: "No results found!"`, `footer: ["Total", "3"]`. The text and both
    footer cells are visible.
  - "a long unbroken value wraps" (Review Focus 4): a 200-character token in a rest cell. The
    card text carries GridCards' `overflowWrap: "anywhere"` and `minWidth: 0`, asserted the
    way `ModelGrid.test.tsx` asserts it.
  - "detail shows under an open row": on a desktop, a `td` with `colSpan` equal to the column
    count holds the detail. On a phone the card holds it.
  - "phone selection": `select.all` draws a checkbox labelled `label` above the cards, and
    each card's checkbox calls `onChange` with its row.
- [ ] **Step 2:** `cd ui && npx --no-install vitest run src/table --maxWorkers=2`. Expected:
  FAIL (module missing).
- [ ] **Step 3: Implement `ListTable`.** On a phone, map rows to `CardItem`s as ModelGrid's
  `cardItems()` does:
  - title, status and rest from the columns' `card` marks;
  - `extra` = `detail`;
  - `child` = `isChild`.

  The footer on a phone is an outlined `Paper` with the cells in a `Stack`. The empty text on
  a desktop is one row with a `colSpan` cell.
- [ ] **Step 4:** Run the tests. Expected: PASS. Then `npx --no-install tsc -b` and
  `npx --no-install biome ci src`. Expected: clean.
- [ ] **Step 5: Commit**: "UI: one list that is a table on a desktop and cards on a phone".

### Task 3: Form rows stack on a phone

**Files:**
- Create: `ui/src/table/stack.ts`
- Modify:
  - `ui/src/www/interfaces/common.tsx` (`Section`, `Row`);
  - `ui/src/www/legacy_page.tsx` (`Row`, `FormHead`, `SaveRow`);
  - the local `Row`/`Section` copies in `www/system_advanced_admin.tsx`,
    `www/system_advanced_misc.tsx`, `www/system_general.tsx`,
    `www/system_authservers.tsx`, `www/services_opendns.tsx`,
    `www/diag_authentication.tsx`, `www/interfaces_ppps.tsx`, `www/diag_backup.tsx`;
  - the two-column key/value tables (firmware status and the live log's details are Tasks 4
    and 5): `views/interface/overview.tsx:224`,
    `views/ids/index.tsx:405,481,1001`, `views/unbound/stats.tsx`, `views/routing/groups.tsx`,
    `views/diagnostics/vip.tsx:186`, `views/diagnostics/networkinsight.tsx:720`,
    `www/system_usermanager_passwordmg.tsx`, `views/core/firmware/settings.tsx:223`,
    `views/diagnostics/portprobe.tsx`.
- Test: `ui/src/table/stack.test.ts`; `ui/src/www/interfaces/common.test.tsx` (create if
  missing)

**Interfaces:**
- Produces from `stack.ts`:
  - `export const STACKED_ROW: SxProps<Theme>`: `display` `block` below `md`, `table-row`
    from `md`.
  - `export const STACKED_CELL: SxProps<Theme>`: `display` `block` below `md`, `table-cell`
    from `md`; `width: auto` below `md`. The label cell has no bottom border below `md`, so
    label and field read as one block.
  - `export function stackedLabel(width?: string): SxProps<Theme>`: the label cell's sx,
    keeping the page's desktop width (`"22%"` in the shared `Row`) from `md`.
- Desktop (`md` and up) styles are exactly today's.
- Nested editable sub-lists (`services_ntpd.tsx:293` networks, `system_general.tsx:370` DNS
  servers, `firewall_schedule.tsx:593` time ranges) stay tables inside a
  `Box sx={{ overflowX: "auto" }}`. They scroll inside themselves, never the page. Their
  cells are inputs whose meaning is the header above them; stock's tables scroll the same
  way.
- `firewall_schedule.tsx:483,530` (calendar and time selectors) keep their grid and get the
  same scrolling box.

- [ ] **Step 1: Write the failing tests.**
  - `stack.test.ts`:
    - `STACKED_ROW` has `display: { xs: "block", md: "table-row" }`;
    - `STACKED_CELL` has `display: { xs: "block", md: "table-cell" }`;
    - `stackedLabel("22%")` has `width: { xs: "auto", md: "22%" }`.
  - `common.test.tsx`: `Row` inside `Section` with a help text, a field showing an error and
    a button, with the full help shown. All three are in the document and visible
    (Review Focus 5). The row element's `sx` comes from `STACKED_ROW`: assert the emotion
    class's generated CSS contains `display:block` inside a `max-width` media rule. Read it
    from `document.head` style tags. If emotion doesn't expose it in jsdom, assert on
    `getComputedStyle` with `matchMedia` stubbed, and ledger which way was used.
- [ ] **Step 2:** Run them. Expected: FAIL.
- [ ] **Step 3: Implement** `stack.ts`. Apply it to the shared helpers first, then to each
  local copy and each key/value table listed, then add the scrolling boxes. Change no cell's
  content or order.
- [ ] **Step 4:** Run the UI suite, tsc and biome. Expected: PASS, clean.
- [ ] **Step 5: Live check.**
  1. Deploy to the throwaway.
  2. Run `node bin/phone.mjs --rust http://127.0.0.1:10544 > out/phone-t3.log 2>&1`.
  3. Expected: none of Task 1's legacy failures remain except pages whose overflow is a list
     table (Task 8); ledger any that remain, with the element that overflows.
- [ ] **Step 6: Commit**: "UI: legacy form rows put the label above the field on a phone".

### Task 4: Firmware on a phone, and its package list drawn at once

The status, plugins and packages tabs scroll sideways at 390 px: the tab bar (5 tabs about
92 px each) and the tables (status 475 px, plugins 490 px, packages 1014 px). The packages
tab took 202 ms to lay out on 2026-12-13 (target 200 ms): it draws every installed package
before the frame shows.

**Files:**
- Modify: `ui/src/views/core/firmware/tabs.tsx`, `ui/src/views/core/firmware.tsx` (the tab
  bar)
- Test: `ui/src/views/core/firmware/tabs.test.tsx` (create)

**Interfaces:**
- Consumes: `ListTable` (Task 2) and `STACKED_*` (Task 3), applied here to the status
  table (`tabs.tsx:167`, key/value).

- [ ] **Step 1: Write the failing tests** (phone = `matchMedia` stubbed below `sm`):
  - "the tab bar scrolls on a phone": the `Tabs` has `variant="scrollable"`, asserted
    through its `MuiTabs-scrollableX` class.
  - "updates, plugins, packages and changelog are cards on a phone": with recorded
    answers (`serveRecorded`, as `views/kea/kea.test.tsx` uses it), each tab shows `[data-card]` and no `table`.
    The plugin card's install/remove control is in its Actions menu, with its existing
    label.
  - "the changelog's link stays a link": the card holds the row's existing link (Review
    Focus 2).
  - "the packages tab draws its frame before its rows": with 500 package rows, the first
    render (before effects flush) shows the heading and search box, then the rows appear.
    Use `useDeferredValue(rows, [])`. Assert the frame is present synchronously after
    `render`, and the rows by `findAllByRole("row")`.
- [ ] **Step 2:** Run them. Expected: FAIL.
- [ ] **Step 3: Implement.**
  - `Tabs`: `variant="scrollable"` with `allowScrollButtonsMobile`. On a desktop all tabs
    fit, so it looks as it does today.
  - The four lists go onto `ListTable`, keeping their desktop cells. The search heading
    (`SearchHeading`) is `head`. The updates footer buttons are `footer`.
  - Packages rows go through `useDeferredValue`.
- [ ] **Step 4:** Run the firmware tests, the suite, tsc and biome. Expected: PASS, clean.
- [ ] **Step 5: Commit**: "Firmware: the tabs and lists fit a phone, packages draw at once".

### Task 5: The firewall live log on a phone

`views/diagnostics/fw_log.tsx:886` (about 9 columns, 897 px at 390) and its details dialog
(`:283`, key/value).

**Files:**
- Modify: `ui/src/views/diagnostics/fw_log.tsx`
- Test: `ui/src/views/diagnostics/fw_log.test.tsx`

**Interfaces:**
- Consumes: `ListTable`, and `STACKED_*` for the details dialog's key/value table.
- On the card: the title is the time column, the status is the action column (stock's
  pass/block icon), and the rest are interface, protocol, source, destination and label. The
  row's details button becomes the card's tap (`open`), and also stays in the Actions menu
  under its existing label.

- [ ] **Step 1: Write the failing tests:**
  - "on a phone each log line is a card".
  - "new lines arrive without closing the open details" (Review Focus 1):
    1. open a line's details;
    2. advance the poll so two new lines are prepended;
    3. the dialog is still open, showing the same record;
    4. the card count is the previous plus 2, with no duplicate keys (React warns on
       duplicates: fail on `console.error`).
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement.** The row key is the line's stable identity, the one the page
  already uses. Never use the index.
- [ ] **Step 4:** Run the file, the suite, tsc and biome. Expected: PASS, clean.
- [ ] **Step 5: Commit**: "Firewall: the live log reads as cards on a phone".

### Task 6: Shaper statistics and the system health legend

**Files:**
- Modify:
  - `ui/src/views/trafficshaper/statistics.tsx`: the tree list at `:292` with its footer,
    and the nested activity table at `:216`;
  - `ui/src/charts/TimeChart.tsx` (its legend `Stack`), and any other chart legend drawn
    the same way;
  - `ui/src/views/diagnostics/health.tsx` if it wraps the legend itself.
- Test: `ui/src/views/trafficshaper/statistics.test.tsx` (create);
  `ui/src/charts/TimeChart.test.tsx`

**Interfaces:**
- Statistics: the pipes and their queues go onto `ListTable`.
  - A queue is a child row (`isChild`).
  - The nested activity table is the row's `detail`.
  - On a phone, the detail shows each of the activity row's values as "header: value" lines
    (the header text is the nested table's own).
- TimeChart's legend wraps (`flexWrap: "wrap"`) instead of running past the chart. The
  systemhealth legend overflowed at 390 px (`inblock6`, `outblock6` past 468 px and 577 px).

- [ ] **Step 1: Write the failing tests:**
  - statistics: on a phone, the pipes are cards, the queues are indented cards
    (`child`), and an expanded pipe's card shows its activity values;
  - the footer total shows (Review Focus 3);
  - TimeChart: the legend container has `flexWrap: "wrap"`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the files, the suite, tsc and biome. Expected: PASS, clean.
- [ ] **Step 5: Commit**: "Shaper statistics and chart legends fit a phone".

### Task 7: The read-only lists onto ListTable

**Files** (each `Modify`; tests beside them where they exist, or create one test per file
that has none):
- `views/core/backup_history.tsx:287`
- `views/diagnostics/dns_diagnostics.tsx:52`
- `views/diagnostics/fw_stats.tsx:173`
- `views/diagnostics/packetcapture.tsx:112`
- `views/diagnostics/traceroute.tsx:36`
- `views/diagnostics/networkinsight.tsx:647` (with its footer)
- `views/unbound/dnsbl.tsx:118`
- `views/unbound/overview.tsx:269` (dialog; its per-row button goes to `commands`)
- `www/status_wireless.tsx:58` (with its footer)
- `views/interface/overview_cells.tsx:157`
- `tree/TreeView.tsx:181`
- `views/openvpn/export.tsx:291` (download button stays in its cell; Review Focus 2)
- `views/firewall/alias.tsx:692` (import errors, with its footer)

These stay as they are:
- `views/diagnostics/traffic.tsx:562`: nine columns of colour swatches and selection, already
  in its own scrolling `Paper`, so it never scrolls the page.
- The small number grids, which fit 390 px today: `hasync_status`, `netflow`,
  `networkinsight:520`.
- The alias country picker (`alias.tsx:349`): a checkbox list that already fits.

- [ ] **Step 1: Write the failing tests:** per file, "on a phone the list is cards": no
  `table` in the list's `[data-grid]`, and one `[data-card]` per row. Data-driven tables
  (`dnsbl`, `status_wireless`, `overview_cells`, `TreeView`) map their column arrays to
  `ListColumn`s.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement** file by file, keeping each desktop table's cells as they are.
- [ ] **Step 4:** Run the touched tests, the suite, tsc and biome. Expected: PASS, clean.
- [ ] **Step 5: Commit** in two commits:
  - "UI: diagnostics lists read as cards on a phone" (the `views/diagnostics` and
    `views/core` files);
  - "UI: the other read-only lists read as cards on a phone" (the rest).

### Task 8: The legacy lists with actions onto ListTable

**Files:**
- Modify (tests beside each exist):
  - `www/firewall_schedule.tsx:116` (schedules; the nested time-range table at `:150` is
    its card's `detail`);
  - `www/firewall_scrub.tsx:279` (rules: selection, select-all, move, edit and delete;
    footer);
  - `www/interfaces_ppps.tsx:99`;
  - `www/system_authservers.tsx:513` (its header Add button stays in the head).

**Interfaces:**
- Consumes: `ListTable` with `commands`, `select` (scrub) and `footer`.
- On a phone, the row's edit link is the card's tap. Delete, move and the other actions are
  in the Actions menu under their existing labels. Scrub's select-all is `select.all`, with
  the label its desktop header checkbox already has.

- [ ] **Step 1: Write the failing tests:** per page, the rows are cards on a phone, the
  card's tap opens the row's edit page (the same URL as the desktop's edit link), and
  Delete in the Actions menu asks the same confirmation as on a desktop.
  - Scrub: with two rows selected through card checkboxes, the bulk delete posts both ids.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the four test files, the suite, tsc and biome. Expected: PASS, clean.
- [ ] **Step 5: Commit**: "Legacy lists with actions read as cards on a phone".

### Task 9: ModelGrid: the header stays in view, and a phone can sort

Step 1 deferred both here (step 1 ledger: "sticky table header deferred to step 3"; "phone
sorting is step 3").

**Files:**
- Modify: `ui/src/grid/ModelGrid.tsx`, `ui/src/grid/GridCards.tsx`
- Test: `ui/src/grid/ModelGrid.test.tsx`

**Interfaces:**
- **Desktop.** The table's scroll box gets `overflowX: "auto"` only while the table is wider
  than the box. A `ResizeObserver` compares `scrollWidth` with `clientWidth`. Otherwise the
  box is `overflowX: "visible"`, and the header cells are
  `position: "sticky", top: <the app bar's height>` (read from the theme's toolbar mixin, the
  same value the shell uses).
  - A grid that scrolls sideways keeps today's non-sticky header. That is the one case where
    sticky can't work.
- **Phone.** Above the cards, a horizontally scrolling row of the sortable columns' names as
  `Chip`s (`data-sort-chip`):
  - a tap sorts by that column;
  - a second tap reverses it;
  - the active chip is filled, with an arrow icon, and `aria-pressed="true"`.

  It uses the same `sort` state and request the desktop header uses. No new text.

- [ ] **Step 1: Write the failing tests:**
  - "on a phone the sortable columns are chips": tapping "Description" sends the search with
    `sort: { description: "asc" }`; tapping again sends `"desc"`; non-sortable columns have
    no chip.
  - "the header stays in view when the grid fits": with `scrollWidth` equal to
    `clientWidth` (stubbed), the `th` style has `position: sticky`.
  - "a grid wider than its box scrolls and its header doesn't stick": with `scrollWidth`
    greater than `clientWidth`, the box has `overflow-x: auto` and the `th` is not sticky.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the grid tests, the suite, tsc and biome. Expected: PASS, clean.
- [ ] **Step 5: Commit**: "UI: grid headers stay in view, and a phone can sort".

### Task 10: Verify on the throwaway, and the spec

**Files:**
- Modify: `docs/superpowers/specs/2026-12-12-design-pass-design.md`, "Last data per page": the
  sentence "row actions (toggle, delete, selection and what acts on it) wait for fresh data"
  becomes "the grid's own row actions (…) wait for fresh data; a page's own row commands (an
  alias table entry's delete, a state's kill, IPsec connect/disconnect) act on the item they
  name and stay" (step 2 ledger, parked finding).

- [ ] **Step 1:** Reset the throwaway, start it, wait for SSH, then build and deploy HEAD.
  Expected: `stock 10540: 200`, `ferrowall 10544: 200`.
- [ ] **Step 2: Phone check.** Run
  `PARITY_USER=root PARITY_PASS=opnsense node bin/phone.mjs --rust http://127.0.0.1:10544 > out/phone-step3.log 2>&1`.
  Expected: `phone: ok`. Every page that still fails gets a ledger ruling naming the element.
- [ ] **Step 3: Desktop parity.** Run
  `node bin/parity.mjs --php http://127.0.0.1:10540 --rust http://127.0.0.1:10544 --out out/step3`.
  Expected: 246 pages, the same 12 differences, with detail lines identical to
  `out/speed-3.log`'s.
- [ ] **Step 4: Timing.** Run
  `node bin/timing.mjs --rust http://127.0.0.1:10544 --out out/timing-step3.json`.
  Expected:
  - layout p95 under 200 ms;
  - revisit p95 under 100 ms;
  - `/ui/core/firmware#packages` layout under 200 ms;
  - no page's layout more than 50 ms over its `out/timing-3.json` figure. Rule on any page
    that is.
- [ ] **Step 5: Screenshots.** Run `node bin/shots.mjs --out out/shots-3` for these pages at
  1440 and 390, light and dark:
  - firmware #packages;
  - firewall live log;
  - shaper statistics;
  - system_general.php;
  - firewall_scrub.php;
  - systemhealth;
  - OpenVPN export.

  Record the directory in the ledger for Stephen's review.
- [ ] **Step 6:** Apply the spec wording change. Then reset the throwaway.
- [ ] **Step 7: Commit**: "Spec: a page's own row commands on kept rows".
