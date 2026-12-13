# Design pass and speed: design

Date: 2026-12-12. Maintainer: Stephen Cox.

## Intent

The OPNsense GUI is open source and its look has been neglected. ferrowall already answers every
page of it with the same settings and behaviour (proven by the parity checks). This work makes
ferrowall look and feel like a finished, modern product, work on a phone, and respond as fast as
possible. The ultimate goal, unchanged from the upstream-submission design
(`2026-11-16-upstream-submission-design.md`), is to offer it back to OPNsense once polished and
fully tested, so it must stay recognisably OPNsense: a user following OPNsense's docs or forum
advice lands on the same page and finds the same field.

## Goals

- **A real visual system**, applied everywhere: today's theme is MUI's default (`ui/src/theme.tsx`
  sets only light and dark). Chosen style: "polished console" (option A below).
- **Mobile works** on every page: phone-width menu, lists, forms and dialogs, with no sideways
  page scroll.
- **Pages respond fast.** A page's layout appears at once and its data fills in; coming back to
  a page shows what it showed last while fresh data loads. Then the slowest server calls are made
  fast (phase 2).
- **Parity stays proven**: every desktop comparison that matches today still matches.

## Non-goals

- Changing what a page offers: the same pages, fields, menu structure, wording and actions as
  stock (the upstream design's non-goal "new features beyond what the PHP GUI offers" stands).
- Regrouping or merging pages, wizards, hiding fields behind "Advanced" (Stephen chose
  "evolved", not "rethought"). A later, separate proposal per page is possible.
- Server-rendered pages (approach 3 under speed, dropped).
- Plugin pages that open in the PHP GUI: they keep the stock look.

## Anti-goals (failure even if it works)

- A phone view that drops a setting: every field stock has stays reachable on a phone.
- Stale data shown as if current where it matters: a form never lets you edit or save values
  that weren't freshly loaded.
- A cache that hides a change: after any save or action, the next read shows its effect.
- Looking like a different product, or like an official OPNsense one: no OPNsense logo or
  wordmark (the upstream design keeps the trademark out of the product).
- Lint bypasses, `unsafe`, or a drop in test coverage to make it land.

## Constraints

- Rust backend plus React/MUI UI; no new UI framework. New npm dependencies need Stephen's
  permission (downloads); the system font stack avoids needing a font package (my call).
- The parity tool reads each page's DOM (fields, values, table cells, the hidden native selects
  inside dropdowns). **The UI fits the tool; the tool is not changed to fit the UI** (my call:
  changing it would look like moving the goalposts). `signature.js` reads a `<select>` only when
  it or its closest `.bootstrap-select` wrapper is visible, so a select replaced by a styled
  control stays measurable (visually hidden but laid out, or inside a `.bootstrap-select`-style
  wrapper the tool already reads). Row toggles keep the `button[title=…]` / `[role=switch]`
  elements the tool counts. The tool only gains the new mobile and timing checks.
- **UI text is OPNsense's own strings only** (Stephen): every on-screen text is an existing
  msgid through `useTranslations()`, so a German user never sees half-translated pages. New
  states use stock wording, for example bootgrid's "No results found!" for an empty list.
- Biome, TypeScript strict, `#![forbid(unsafe_code)]`, no lint exemptions; `STYLE.md` rules.
- The throwaway VM is where changes are seen and parity is run; the home gateway is read-only.
- Each phase ends releasable: tests and parity green, so it can ship as a 0.x release.

## Approaches considered (all decided by Stephen)

**How far from stock**
1. Evolved: same pages and fields, modern visual system (**chosen**: users and docs carry over,
   parity stays meaningful, easiest for upstream).
2. Rethought flows: merged pages, wizards, advanced toggles. Rejected: most parity comparisons
   become intended differences; docs stop matching.
3. Evolved now, rethink a few pages later. Not chosen now; still possible later.

**Visual style** (mockups in `.superpowers/brainstorm/`, the same Firewall ▸ Rules page each way)
- A · Polished console: dark sidebar, light content, medium density, coloured action chips,
  page title with a help line, one primary button (**chosen**).
- B · Calm and spacious (SaaS-like, larger type, fewer rows on screen).
- C · Dense operator (dark-first, monospace, zebra rows, quick-jump).

**Lists on a phone**
1. Rows become cards: description and status on top, key columns in one line, tap to edit
   (**chosen**).
2. The table scrolls sideways with the first column pinned.

**Speed**
1. Browser side only: start everything at once, prefetch page code, show the layout at once,
   keep the last data per page.
2. Browser and server: 1, plus server-side parallel configd calls and short-lived caches for
   slow read-only status.
3. Server-rendered first view. Dropped: rebuilds all 151 pages for less gain than 2.

Chosen: **1 everywhere, then 2 only for calls still slow when measured.**

## The design

### Visual system (theme)

`ui/src/theme.tsx` becomes the single source of design tokens; components read them, never
hard-code colours or sizes.

- **Colour.** One accent: OPNsense orange (`#E97105`-ish, tuned so text on it and it on white
  meet WCAG AA; a darker shade for text/links if needed). Neutral greys for surfaces and
  borders. Semantic colours for status: pass/ok green, block/error red, warning amber, info
  blue, disabled grey. The sidebar is dark in both modes; content is light in light mode and
  dark in dark mode (following the browser, as today).
- **Type.** System font stack; a clear scale (page title, section title, body, small, caption);
  a monospace face for addresses, ports, MACs, keys and log lines.
- **Spacing and density.** A 4 px/8 px scale. Medium density: table rows about 36 px on desktop;
  touch targets at least 44 px on phones.
- **Shape.** Small radius (6 px) on inputs, buttons, cards and tables; subtle 1 px borders over
  heavy shadows.
- **Components themed once**: buttons (one primary per view, secondary outlined, destructive
  red), chips for status/action values, inputs, selects, checkboxes, tabs (accent underline),
  dialogs, tooltips, alerts, tables, scrollbars.
- **Accessibility.** AA contrast in both modes, visible focus rings, full keyboard use, ARIA
  kept as the parity tool and tests already rely on.

### Shell

- **Desktop (≥ md, 900 px):** dark sidebar with the existing menu (sections with icons, items,
  the active item marked with the accent bar), top bar with breadcrumbs, menu search, the
  favourite star, user menu and system status. The top-left shows the box's hostname with a
  small "ferrowall" mark, never an OPNsense logo.
- **Below md:** the sidebar becomes the slide-out drawer it already is (`Shell.tsx`), restyled;
  the top bar keeps ☰, the page title and the status indicator.

### Page anatomy

Every page renders the same frame: title (the stock page name), one help line where stock shows
help text, tabs if the page has them, a toolbar (search, filters, actions, one primary button)
and the content. A shared `PageHeader`/`Toolbar` pair provides it, so pages don't style
themselves.

### Lists

- **`ModelGrid`** (used by about 80 pages) gets the new table style: sticky header, coloured
  status/action chips for boolean and enum columns, the row's commands as icon buttons with
  tooltips, an empty state (stock's "No results found!" with the Add button), and a loading state that keeps
  the header and shows placeholder rows.
- **Below sm (600 px)** each row renders as a card: the row's description (or first text column)
  and its status chip on line one, the remaining visible columns joined on line two in
  monospace, its commands in a menu; tap opens the same edit dialog. Add becomes a floating
  button. Which column is the title and which is the status is derived from the grid's column
  definitions; a page can override it.
- **The 42 pages with their own `<Table>`** move onto one shared responsive table component with
  the same desktop and card behaviour, page by page, each keeping its parity match. `TreeGrid`
  (2 pages) gets the same card treatment for its leaf rows.
- Desktop DOM keeps what the parity tool reads; the card view is phone-only.

### Forms and dialogs

- **Desktop:** label column and field column as today, tidied (aligned labels, help text under
  the field, grouped sections with titles).
- **Below md:** one column, labels above fields, full-screen dialogs, and a sticky bottom bar
  with Cancel and Save always in reach.
- **Multi-selects** (about 30 pages) become a dropdown with checkboxes and chips for the chosen
  values, keeping the hidden native `<select multiple>` the parity tool reads. This settles the
  earlier open question.
- Validation errors show under the field and as a summary at the top of the form.

### Dashboard

Widgets get the card style; the grid already follows stock's breakpoints. On a phone it is one
column. Charts draw at their measured width (done in b5a46fa).

### States

Every page has the same loading (layout plus placeholders, never a blank page or a lone
spinner), empty, error (message and Retry) and read-only (the update guard's banner, restyled)
states.

### Speed, phase 1 (browser)

- **Boot in parallel.** On a page load the shell, sign-in status, translations and the page's
  code start together, instead of shell → code → data; the page's data starts as soon as its
  code arrives. No page declares its requests up front: no 151-page registry (my call).
- **Prefetch.** A menu item's page code is fetched when the pointer rests on it or it gets focus.
- **Layout at once.** The page frame and placeholders render before data arrives.
- **Last data per page.** Read responses are kept in memory for the session and shown at once on
  return, marked as refreshing (with a stock string), then replaced. Reads are GETs, the POSTs
  to `search*` endpoints (ModelGrid loads its rows with `POST …/search_*`), and an explicit
  allowlist of exact paths (`READ_POSTS` in `ui/src/lastData.ts`), each verified read-only in
  the upstream PHP. POST reads and the GETs in `READ_GETS` are kept: a GET in `READ_GETS` is
  listed by exact path and carries no secret (firmware info, the firewall live log, the
  firewall statistics); every other GET's answer is never kept (a GET is a read, so it drops
  nothing, but GETs carry the translations catalogue, config diffs and generated keys and OTP
  seeds). The live log keeps only its seed (an empty `digest`), never a poll for the entries
  after one. While the firmware page shows a kept answer, its Install, Remove, Reinstall,
  Lock and Unlock, its audit and conflict menus and the updates tab's buttons wait for the
  fresh one. A log search is keyed without
  its `validFrom`, which is the time it is sent, so a revisit finds it. Forms and edit dialogs
  always wait for fresh data before they can be edited (anti-goal). Data a page takes from a
  kept answer never drives an action (the VIP status page's CARP buttons wait for a fresh
  answer), and the grid's own row actions (toggle, delete, selection and what acts on it) wait
  for fresh data; a page's own row commands (an alias table entry's delete, a state's kill,
  IPsec connect/disconnect) act on the item they name and stay; edit and clone stay, as their
  dialogs load the record fresh. **Any other POST (a
  save, delete, toggle, apply or action) drops everything kept**, not one area, because saves
  change other areas' lists (an alias or interface edit changes firewall and NAT rows) (my
  call).
- **Measured.** A timing script (Playwright, beside the parity tool) loads every page and
  records time to layout and time to data, run on the throwaway and, read-only, on the gateway.
  Targets: layout under 200 ms after a click; a revisited page shows its last data under
  100 ms.

### Speed, phase 2 (server, only where measured slow)

Using the phase-1 timings from the gateway, every server call still over about 300 ms gets one
of:
- running its configd actions in parallel where a call makes several;
- a short-lived server cache for read-only status (for example service list, interface info),
  refreshed in the background, dropped on any write or configd action through ferrowall.
  Changes made outside ferrowall (the stock GUI, console, cron, DHCP, link state) show within
  **5 seconds at most** (Stephen): no cached value is older than 5 s.
Each cached call gets a test proving that after a change through ferrowall the next read shows
it, and that a value never outlives 5 s.

### Verification

- Unit tests for every shared component (desktop and card views, states, the multi-select's
  hidden native select), as today.
- Desktop parity: the full page comparison and API sets stay green after each phase.
- Mobile checks (new, Playwright at 390×844): every page loads with no sideways page scroll,
  list pages render cards, and every list's edit dialog opens on the phone with every field the
  same dialog shows on desktop. Both come from OPNsense's own form definitions (served by
  `/ferrowall/forms/…`), so phone = desktop = stock's form (my call; the parity tool doesn't open
  stock's dialogs today).
- Light and dark screenshots of a fixed set of pages for review.
- The timing script's results recorded per release.

### Order of work (my call)

1. Visual system, shell, page frame, `ModelGrid` with cards, forms and dialogs, the
   multi-select, states. Most pages change here.
2. Speed phase 1.
3. The 42 custom-table pages and `TreeGrid`, page by page, plus the remaining page-specific
   polish (dashboard widgets, charts, diagnostics pages).
4. Measure on the gateway, then speed phase 2 where needed.

Each step is its own plan and ends releasable.

## Left to the builder

- Exact token values (shades, type sizes) within the rules above; the AA check decides.
- Component names and file layout under `ui/src`, following `STYLE.md`.
- How the card view picks its title and status columns by default.
- The in-memory response store's shape and the prefetch mechanism.
- Which pages form the screenshot review set.
