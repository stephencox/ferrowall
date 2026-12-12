# Design pass, step 2: speed phase 1 (browser) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make every page show its frame at once and its data as early as it can. The boot
runs in parallel, page code is prefetched from the menu, and each list's last data is kept
for the session. A timing script proves the gains against the spec's targets. Desktop parity
stays as it is.

**Architecture:** One in-memory store, `ui/src/lastData.ts`, is fed by `call()`/`form()` in
`ui/src/api.ts`. It keeps reads and drops everything on any other POST. `ModelGrid` shows a
kept result at once, marked as refreshing, then replaces it. `ui/src/boot.ts` starts the
shell, menu and translations requests and the current page's code before React renders.
The Shell then mounts the page without waiting for the shell's facts or the menu. Page
entries in `ui/src/pages.ts` gain `preload()`, which the menu calls on hover or focus.
A Playwright timing script beside the parity tool measures time to layout, time to data and
revisits.

**Tech Stack:** React 19, MUI 7, TypeScript strict, Vitest + Testing Library, Biome;
Playwright 1.65.1 and `node:test` in `tools/parity`.

**Spec:** `docs/superpowers/specs/2026-12-12-design-pass-design.md` ("Speed, phase 1
(browser)", step 2 of "Order of work"). Step 1's ledger, with the rulings this step inherits:
`docs/superpowers/plans/2026-12-12-design-pass-step-1.ledger.md`.

## Global Constraints

- **Same as stock:** the same pages, fields, menu structure, wording and actions as stock.
  This step changes when things load, never what a page shows once loaded.
- **UI text:** OPNsense's own msgids only, through `useTranslations()`. The one new text
  this plan uses is "Updating", which is in the 26.7 catalogue. Do not add any other new
  string.
- **Parity:**
  - `tools/parity/src/signature.js` is not changed.
  - Desktop parity stays exactly at step 1's result: 246 pages, the same 12 known
    differences.
  - Parity loads each page fresh, so the kept-data store is empty there, and it captures
    after the network is idle. A refreshing marker must therefore be gone once fresh data is
    in.
- **Anti-goals (spec, verbatim):**
  - "Stale data shown as if current where it matters: a form never lets you edit or save
    values that weren't freshly loaded."
  - "A cache that hides a change: after any save or action, the next read shows its effect."
- **What counts as a read:**
  - A read is a GET, or a POST whose URL's last path segment starts with `search`
    (`…/search_item`, `…/searchItem`, `…/search`).
  - **Any other POST** (through `call()` or `form()`) **drops everything kept**, whether or
    not it succeeds.
- **What uses kept data:** in this step, only `ModelGrid` grids that load through
  `endpoints.search` (not through `source`) show kept data. Forms, edit dialogs and custom
  pages always wait for fresh data.
- **No new registries:** no page declares its requests up front; there is no 151-page
  registry (spec).
- **Targets (spec):**
  - Layout under 200 ms after a click.
  - A revisited page shows its last data in under 100 ms.
- **Code rules:**
  - Biome clean, TypeScript strict, no lint exemptions or disable comments.
  - Follow `STYLE.md`.
  - Comments say what stock does where the code mirrors it.
- **Running things:**
  - Run vitest from `ui/` with `--maxWorkers=2`.
  - No new npm dependency, and never `npm ci` or `npm install`.
- **Commits:** `git -c user.name="Stephen Cox" -c user.email="stephencoxmail@gmail.com"
  commit`, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, staging
  explicit paths. Never push.

## Review Focus

1. **A write anywhere drops every kept read.** This includes a legacy `form()` POST and a
   write that fails with 500. Returning to any list after one shows only fresh data, never
   the pre-write rows. Test in Task 2.
2. **A read in flight when a write is sent must not re-fill the store with pre-write data.**
   Its answer can arrive after the drop. Test in Task 2.
3. **A list that showed kept rows, whose fresh search then fails, must not leave stale rows
   looking current.** It shows the failure with Retry, as a first load would. Test in
   Task 3.
4. **An edit dialog opened from a revisited list loads its record fresh before it can be
   edited.** Kept rows never seed a form. Test in Task 3.
5. **A German user never sees a page drawn in English first.** The page mounts only once
   the catalogue is in (or has failed), even though the page's code may arrive first. Test
   in Task 4.

---

### Task 0: Contrast of the remaining muted icons (step 1's deferred first fix)

**Files:**
- Modify: `ui/src/grid/ModelGrid.tsx` (~line 555-566, the `statusled` cell)
- Modify: `ui/src/views/diagnostics/vip.tsx` (~line 69, BACKUP)
- Modify: `ui/src/shell/SystemStatus.tsx` (~line 206)
- Test: `ui/src/grid/ModelGrid.test.tsx`, `ui/src/views/diagnostics/vip.test.tsx` (create if
  absent)

**Interfaces:** none.

- [ ] **Step 1: Write the failing tests.**
  - "a muted status square reads at 3:1": a grid with a `statusled` column whose value is
    `"grey"` renders a square with `data-value="muted"`. That square does not have the class
    `MuiSvgIcon-colorDisabled`, and its computed `color` equals the theme's
    `text.disabled`.
  - The same check for VIP's BACKUP icon.
- [ ] **Step 2:** `cd ui && npx --no-install vitest run src/grid/ModelGrid.test.tsx src/views/diagnostics --maxWorkers=2`. Expected: FAIL.
- [ ] **Step 3: Implement.**
  - Replace `color="disabled"` with `sx={{ color: "text.disabled" }}` in all three places.
  - Step 1 ruled that `text.disabled` meets 3:1 on `background.paper` in both schemes
    (`theme.test.tsx`), and so did its final fix 4251b06.
  - SystemStatus's circle is decorative next to the "System" heading: give it
    `aria-hidden`.
- [ ] **Step 4:** Run the same command. Expected: PASS.
- [ ] **Step 5: Commit**: "UI: muted status icons read at 3:1".

### Task 1: The timing script (parity tool)

**Files:**
- Create: `tools/parity/src/timing.js`, `tools/parity/bin/timing.mjs`
- Modify: `tools/parity/README.md` (a "Timing" section)
- Modify: `ui/src/shell/Shell.tsx` (the marker below), with a test in `ui/src/shell/Shell.test.tsx`
- Test: `tools/parity/test/timing.test.js`

**Interfaces:**
- Produces:
  - **The UI marker:** the Shell's `<main>` Box carries `data-path={location.path}`, set in
    the first render for that path.
  - `export function summarize(samples)` in `src/timing.js`.
    - Input: `samples` is `[{ url, layout: number|null, data: number|null, revisit: number|null }]`,
      in milliseconds. `null` means not measured: a revisit on a page without a grid, or a
      timeout.
    - Output: `{ pages, layout: { median, p95 }, data: { median, p95 }, revisit: { median, p95, count }, over: [{ url, what: "layout"|"revisit", ms }] }`.
    - Percentiles are nearest-rank over the non-null values.
    - `over` lists every sample with `layout > 200` or `revisit > 100`, which are the spec's
      targets, exported as `LAYOUT_TARGET = 200` and `REVISIT_TARGET = 100`.
  - `bin/timing.mjs --rust <url> --out <file.json> [--only <url> … | --except <url> …]`.
    - Signs in with `login()`, and takes pages from `pages.json` through `selectPages()`,
      keeping only `isSpaUrl()` ones (from `src/phone.js`).
    - Works at 1440×1000, and only reads: it navigates and waits, and never clicks a control.
    - For each page P, it starts from the previous page and navigates inside the SPA with
      `page.evaluate`: `history.pushState(null, "", P)`, then
      `dispatchEvent(new Event("ferrowall:navigate"))`. It measures from just before that
      call, as follows.
    - **layout:** until `main[data-path="<P's path>"]` exists.
    - **data:** until no request to `/api/` or `/ferrowall/` has been in flight for 500 ms
      and `main` holds no `[role=progressbar][aria-label="Loading"]`. The value is the time
      the last such response finished. Cap it at 15 s; a page that hits the cap gets `null`.
    - **revisit:** only if P has a `[data-grid]` with rows (`[data-grid] tbody tr` or
      `[data-card]`) once its data is in. Navigate to the next page, wait for its data, then
      navigate back to P. Measure until P's first `[data-grid]` has rows again.
    - Writes all samples and `summarize()`'s result to `--out`.
    - Prints `timing: <n> pages; layout p95 <x> ms (target 200); data p95 <y> ms; revisit p95 <z> ms (target 100)`.
      Then it prints one line per `over` entry, and exits 0. It is a measurement; Task 6
      judges the numbers.
    - No arguments prints usage and exits 2, as `parity.mjs` does.

- [ ] **Step 1: Write the failing tests.**
  - `timing.test.js` (`node:test`):
    - `summarize` on a crafted set gives the right medians and nearest-rank p95.
    - It ignores nulls.
    - `revisit.count` counts the non-null revisits.
    - `over` lists exactly the samples past 200 (layout) or 100 (revisit).
  - `Shell.test.tsx`: "the main area names the path it shows". After rendering at
    `/ui/cron`, `main` has `data-path="/ui/cron"`. After `navigate("/ui/firewall/alias")`, it
    has `data-path="/ui/firewall/alias"`.
- [ ] **Step 2:** `cd tools/parity && npm test`, then `cd ui && npx --no-install vitest run src/shell/Shell.test.tsx --maxWorkers=2`. Expected: FAIL.
- [ ] **Step 3: Implement** the marker, `src/timing.js`, `bin/timing.mjs` and the README
  section. Keep the browser logic small and the arithmetic in `src/`.
- [ ] **Step 4:** Run both test commands and biome on `tools/parity` and `ui/src`. Also check
  that `node bin/timing.mjs` with no arguments exits 2. Expected: PASS.
- [ ] **Step 5: Commit**: "Parity: a timing script for layout, data and revisits".

### Task 1b: Baseline timing (run by the controller)

- [ ] **Run on the throwaway:**
  - Deploy HEAD with `sh ~/vm/opn-26.7/deploy-ferrowall.sh`.
  - Then run `cd tools/parity && PARITY_USER=root PARITY_PASS=opnsense node bin/timing.mjs --rust http://127.0.0.1:10544 --out out/timing-base.json`.
  - Expected: it runs to the end.
- [ ] **Record** its summary line and the count of `over` entries in the ledger. Every later
  number is compared against this one.
- The spec also wants a read-only run on the gateway. The script only reads, so it can do
  that, but it needs Stephen's sign-in there. That run is step 4's first measurement, not
  this plan's.

### Task 2: The last-data store

**Files:**
- Create: `ui/src/lastData.ts`
- Modify: `ui/src/api.ts` (`call`, `form`)
- Test: `ui/src/lastData.test.ts`, `ui/src/api.test.ts`

**Interfaces:**
- Produces, from `ui/src/lastData.ts`:
  - `export function isRead(method: "GET" | "POST", url: string): boolean`. A GET, or a
    POST whose URL path's last segment, ignoring a query string, starts with `search`.
  - `export function peek<T>(method: "GET" | "POST", url: string, body?: unknown): T | undefined`.
    Returns the last kept answer for exactly this method, URL and JSON body.
  - `export function forgetAll(): void`.
  - `export const KEPT_MAX = 200`. At most this many answers are kept, the oldest dropped
    first. An answer kept again counts as newest.
  - Internally, `begin(method, url, body)` and `finish(...)` are used by `api.ts`. Their
    shape is the implementer's choice, but they must implement the generation rule below.
- **The generation rule:**
  - Every write increments a generation number and calls `forgetAll()` when it is sent.
  - A read records the generation it started in. Its answer is kept only if no write was
    sent since then.
  - A write that ends, whether ok or failed, calls `forgetAll()` again.
- `call()` and `form()` keep a read's answer only when the response is ok. `form()` is a
  read when it has no `fields`, and a write otherwise.

- [ ] **Step 1: Write the failing tests.**
  - `lastData.test.ts`:
    - "a read is kept and found by method, URL and body": a different body or method gives
      `undefined`.
    - "isRead": GET → true; POST `/api/cron/settings/search_jobs` → true; POST
      `/api/firewall/alias/searchItem?x=1` → true; POST `/api/cron/settings/set` → false;
      POST `/api/cron/service/reconfigure` → false.
    - "at most 200 kept, oldest first": keep 201 → the first is gone. Re-keeping the first
      before the 201st keeps it.
  - `api.test.ts`, with `fetch` stubbed:
    - "a search's answer is kept".
    - "a failed read is not kept": a 500 answer is not kept.
    - "any other POST drops everything": keep two reads, `call("POST", "/api/x/set")` →
      both gone. Also when the set answers 500 (Review Focus 1).
    - "a form POST drops everything": the same with `form(url, { a: "1" })`.
    - "a read answered after a write was sent is not kept" (Review Focus 2): start a search
      whose fetch resolves on demand, send a write, then resolve the search → `peek`
      gives `undefined`.
- [ ] **Step 2:** `cd ui && npx --no-install vitest run src/lastData.test.ts src/api.test.ts --maxWorkers=2`. Expected: FAIL.
- [ ] **Step 3: Implement** `lastData.ts` with a `Map` keyed by
  `` `${method} ${url} ${JSON.stringify(body ?? null)}` ``, and wire it into `call` and
  `form`.
- [ ] **Step 4:** Run the same command, then the full suite once. Expected: PASS.
- [ ] **Step 5: Commit**: "UI: reads kept for the session, every write drops them".

### Task 3: ModelGrid shows a list's last data at once

**Files:**
- Modify: `ui/src/grid/ModelGrid.tsx` (the `result` state ~line 279; the search effect ~line
  352-386; the grid root)
- Test: `ui/src/grid/ModelGrid.test.tsx`

**Interfaces:**
- Consumes: `peek` from Task 2.
- Produces:
  - While a kept result is shown and its fresh search is in flight, the grid root carries
    `data-refreshing=""`.
  - It also shows a thin `LinearProgress` at the grid's top with
    `aria-label={t("Updating")}`.
  - Both go away when the fresh answer arrives, or when it fails.

- [ ] **Step 1: Write the failing tests.**
  - "a revisited list shows its last rows at once, then fresh ones":
    - Mount a grid and let its search answer rows A, then unmount it.
    - Make the next search's fetch hang, and mount the same grid again.
    - Rows A are visible right after the first render, before the fetch resolves. The root
      has `data-refreshing`, and the progressbar is named "Updating".
    - Resolve the fetch with rows B: B shows, `data-refreshing` is gone, and the
      progressbar is gone.
  - "kept rows give way to the failure" (Review Focus 3):
    - The same setup, but the fresh search fails.
    - The `Failure` with Retry shows, rows A are gone, and so is `data-refreshing`.
  - "an edit from kept rows loads the record fresh" (Review Focus 4):
    - With rows A shown from the store and the search still hanging, click Edit on a row.
    - The dialog's get URL is fetched.
    - Its fields are not editable (inputs disabled, or the dialog shows `Loading`) until
      that fetch resolves, as for any edit today.
  - "a grid with `source` never shows kept data": it renders `Loading` on its second mount.
- [ ] **Step 2:** `cd ui && npx --no-install vitest run src/grid/ModelGrid.test.tsx --maxWorkers=2`. Expected: FAIL.
- [ ] **Step 3: Implement.**
  - Peek with the same `endpoint` and body the search effect would send for the initial
    query, including `requestHandler`.
  - Seed `result` from it, lazily, in `useState`, and keep a `refreshing` flag until the
    first fresh answer or failure.
  - On failure, clear `result`, so the failure state shows as on a first load.
  - Grids with `source` skip `peek`.
- [ ] **Step 4:** Run the same command, then the full suite once. Expected: PASS.
- [ ] **Step 5: Commit**: "UI: a list shows its last data at once, marked as updating".

### Task 4: Boot in parallel, layout at once

**Files:**
- Create: `ui/src/boot.ts`
- Modify: `ui/src/pages.ts` (`page()`, the `Pages` type, a new `preloadPage`)
- Modify: `ui/src/main.tsx`
- Modify: `ui/src/shell/Shell.tsx`
- Modify: `ui/src/i18n.tsx`
- Test: `ui/src/boot.test.ts`, `ui/src/pages.test.ts`, `ui/src/shell/Shell.test.tsx`,
  `ui/src/i18n.test.tsx`

**Interfaces:**
- Produces:
  - `pages.ts`:
    - `page()` returns `LazyExoticComponent<Page> & { preload: () => Promise<void> }`.
      `preload` starts the import once and returns that same promise afterwards; it never
      throws. The lazy component uses the same promise.
    - `Pages` becomes `ReadonlyMap<string, LazyExoticComponent<Page> & { preload?: () => Promise<void> }>`.
      `preload` is optional, so tests' plain `lazy()` maps still type-check.
    - `export function preloadPage(pathname: string, registry: Pages = pages): void` calls
      `pageFor(pathname, registry)?.preload?.()`.
  - `boot.ts`: `export type Boot = { shell: Promise<ShellFacts>; menu: Promise<MenuEntry[]>; translations: Promise<Record<string, string>> }`.
  - `boot.ts`: `export function startBoot(pathname: string, registry?: Pages): Boot` starts
    the three `call("GET", …)`s for `/ferrowall/shell`, `/ferrowall/menu` and
    `/ferrowall/translations`, and `preloadPage(pathname, registry)`, all in the same tick.
  - `Shell` takes an optional `boot?: Boot` prop and uses its promises instead of fetching.
    Without it, it fetches as today, so existing tests are unchanged.
  - `TranslationsProvider` takes an optional `boot?: Promise<Record<string, string>>`.
  - `export function useTranslationsReady(): boolean` in `i18n.tsx` is true once the
    catalogue is set or its request failed.
  - `main.tsx` calls `startBoot(window.location.pathname)` before `createRoot`, and passes
    `boot` and `boot.translations` down.
- **Shell rendering:**
  - The main area and the breadcrumb row render at once. Until the menu is in, the
    breadcrumb row shows a `Skeleton` the height of the `h5` title.
  - A ferrowall page's `PageView` mounts as soon as `useTranslationsReady()` is true,
    without waiting for the shell's facts or the menu.
  - `PhpGuiPage` and `GuardBanner` still wait for the facts.
  - `StatusBanner` is unchanged.

- [ ] **Step 1: Write the failing tests.**
  - `pages.test.ts`: "preload starts the page's import once". Using a registry built with
    `page()`, `preload()` twice calls the loader once, and rendering the component after
    that doesn't load again. Also: "preloadPage ignores an unknown path".
  - `boot.test.ts`: "the shell, menu, translations and the page's code start together".
    With `fetch` stubbed to hang and a spy loader, all three URLs are requested and the
    loader has been called before any promise settles.
  - `Shell.test.tsx`:
    - "a page mounts before the shell's facts arrive". `/ferrowall/shell` and
      `/ferrowall/menu` hang and translations answer; a test page that renders "page body"
      shows it.
    - "the breadcrumb row holds a placeholder until the menu is in".
    - "a PHP GUI page waits for the facts".
  - `i18n.test.tsx` and `Shell.test.tsx` (Review Focus 5): "a page waits for the catalogue".
    Translations hang and the page's code is ready: the page body is not rendered. Resolve
    translations with `{ "Search": "Suchen" }`: the page renders, showing "Suchen" from its
    first render. "A failed catalogue lets the page mount in English."
- [ ] **Step 2:** `cd ui && npx --no-install vitest run src/boot.test.ts src/pages.test.ts src/shell src/i18n.test.tsx --maxWorkers=2`. Expected: FAIL.
- [ ] **Step 3: Implement** as in Interfaces.
- [ ] **Step 4:** Run the same command, then the full suite, `tsc` and `biome ci src`.
  Expected: PASS.
- [ ] **Step 5: Commit**: "UI: the boot starts at once, a page mounts without waiting for the shell".

### Task 5: Prefetch page code from the menu

**Files:**
- Modify: `ui/src/shell/Menu.tsx` (the menu link component, ~line 200-256)
- Test: `ui/src/shell/Menu.test.tsx`

**Interfaces:**
- Consumes: the `preload` added to page entries in Task 4. Call it as
  `pageFor(target.path, pages)?.preload?.()`, or through `preloadPage`.
- Produces: a ferrowall page's menu link starts loading its code in two cases. One is when
  the pointer has rested on it for **100 ms**: `onMouseEnter` starts a timer and
  `onMouseLeave` clears it. The other is when the link gets focus, which starts it at once.
  PHP GUI and external links do nothing.

- [ ] **Step 1: Write the failing tests** (`vi.useFakeTimers()`):
  - "resting on a menu item loads its page": hover a page link, advance 100 ms → its loader
    has been called once.
  - "passing over it doesn't": hover, then unhover at 50 ms, then advance 100 ms → not
    called.
  - "focus loads at once".
  - "a PHP GUI link loads nothing".
- [ ] **Step 2:** `cd ui && npx --no-install vitest run src/shell/Menu.test.tsx --maxWorkers=2`. Expected: FAIL.
- [ ] **Step 3: Implement.** Clear the timer on unmount too.
- [ ] **Step 4:** Run the same command. Expected: PASS.
- [ ] **Step 5: Commit**: "UI: the menu fetches a page's code before it is clicked".

### Task 6: Verify on the throwaway (run by the controller)

**Files:** fixes only, wherever the checks point.

- [ ] **Step 1:** `cd ui && npx --no-install vitest run --maxWorkers=2 && npx --no-install tsc --noEmit -p . && npx --no-install biome ci src`, and `cd tools/parity && npm test`. Expected: all pass.
- [ ] **Step 2:** `sh ~/vm/opn-26.7/deploy-ferrowall.sh`. Expected: both sides answer 200.
- [ ] **Step 3: Desktop parity.**
  - Run `PARITY_USER=root PARITY_PASS=opnsense node bin/parity.mjs --php http://127.0.0.1:10540 --rust http://127.0.0.1:10544 --out out/speed-1`.
  - Expected: 246 pages, and the same 12 differences as step 1's `design-3` run.
  - Any new difference is fixed in the UI, never in `signature.js`, and the run repeated.
- [ ] **Step 4: Phone check.**
  - Run `node bin/phone.mjs --rust http://127.0.0.1:10544`.
  - Expected: the same 6 step-3 pages as step 1's `phone-3.log`, and no others.
- [ ] **Step 5: Timing.**
  - Run `node bin/timing.mjs --rust http://127.0.0.1:10544 --out out/timing-1.json`.
  - Expected:
    - Layout p95 is under 200 ms.
    - Revisit p95 is under 100 ms.
    - Data p95 is no worse than Task 1b's baseline.
  - Record both summaries in the ledger.
  - **When a target is missed:**
    - A page over a target is investigated: what does the browser wait on?
    - Fix it in the UI with a test.
    - A miss whose cause is the server (a slow call) is ledgered for step 4, the
      server-side phase.
- [ ] **Step 6:** Commit any fixes, each with its test. Then `sh ~/vm/opn-26.7/scratch.sh reset`.
