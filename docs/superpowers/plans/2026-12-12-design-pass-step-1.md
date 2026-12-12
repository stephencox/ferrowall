# Design pass, step 1: visual system, shell, lists, forms Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give ferrowall's UI the chosen "polished console" look in light and dark, make the
shell, every `ModelGrid` list, edit dialogs and `ModelForm` pages work on a phone, and replace
multi-select list boxes with a checkbox dropdown, while desktop parity stays as it is.

**Architecture:** All look comes from `ui/src/theme.tsx` (tokens plus MUI component
overrides). Shared pieces carry the rest: the shell (`ui/src/shell`), one set of page states
(`ui/src/shell/states.tsx`), `ModelGrid` (desktop table at ≥ sm, cards below), `EditDialog`
and `ModelForm` (full-screen dialog and sticky action bar on phones), and a `MultiChoice`
control used by `Field`. Two new parity-tool scripts check phones and take screenshots.

**Tech Stack:** React 19, MUI 7, TypeScript strict, Vitest + Testing Library, Biome; Playwright
1.65.1 (already in `tools/parity`).

**Spec:** `docs/superpowers/specs/2026-12-12-design-pass-design.md` (step 1 of "Order of work").

## Global Constraints

- Same pages, fields, menu structure, wording and actions as stock; only presentation changes.
- UI text is OPNsense's own msgids only, through `useTranslations()`. New texts this plan uses
  are all in the 26.7 catalogue: "No results found", "Retry", "Errors", "Actions", "Loading",
  "Select All", "Clear". Do not add any other new string.
- The UI fits the parity tool; `tools/parity/src/signature.js` is not changed. Its rules that
  bind here: a `<select>` is read when it (or its closest `.bootstrap-select`) has client rects,
  so a replaced select must stay laid out (visually hidden by clipping, never `display:none` or
  `hidden`); checkboxes inside `[role=listbox]` are not form state; grid row toggles are
  `[data-rowtoggle] input[type=checkbox]`. Parity runs at 1440×1000, i.e. the desktop layout.
- No OPNsense logo or wordmark anywhere.
- Accent: light `primary.main` `#C2560A` (white text, 4.54:1); dark `primary.main` `#F28C28`
  (text `#121212`, 7.63:1). Everything else AA (4.5:1 text, 3:1 icons and borders that carry
  meaning).
- System font stack; monospace stack for addresses, ports, MACs, keys. No new npm dependency
  (downloads need Stephen's permission; never `npm ci`).
- Breakpoints are MUI's: phone layout below `sm` (600 px) for lists and dialogs; drawer menu and
  sticky action bar below `md` (900 px).
- Biome clean, TypeScript strict, no lint exemptions or disable comments; `STYLE.md` rules;
  comments say what stock does where the code mirrors it.
- Commits: `git -c user.name="Stephen Cox" -c user.email="stephencoxmail@gmail.com" commit`,
  message ending `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; stage explicit paths.
- Throwaway VM only for running ferrowall (`sh ~/vm/opn-26.7/scratch.sh start|reset`,
  `sh ~/vm/opn-26.7/deploy-ferrowall.sh`, stock at `127.0.0.1:10540`, ferrowall at
  `127.0.0.1:10544`, test login root/opnsense via `PARITY_USER`/`PARITY_PASS`); never the
  home gateway. Reset the throwaway when done.

## Review Focus

1. A card whose values are long and unbroken (an IPv6 address, a certificate subject, a 200-char
   description) must wrap or clip inside the card, never widen the page. Test in Task 5.
2. A grid with no `description` column and no plain text column (only icons/formatters) still
   gets a card title. Test in Task 5 (`cardLayout`).
3. A multi-select whose saved values include ones not in its options (tokenize fields with
   `allownew`, or an option since removed) keeps and shows them, and optgroups survive. Test in
   Task 7.
4. Rotating a phone (the width crossing `sm`) while an edit dialog is open keeps what was typed.
   Test in Task 6.
5. Dark mode: status colours (success, error, disabled) and the sidebar's active item stay
   readable on their backgrounds. Test in Task 1.

---

### Task 0: Baseline parity run

**Files:** none (output in `tools/parity/out/design-base/`, git-ignored).

- [ ] **Step 1:** Start the throwaway and deploy the current tree:
  `sh ~/vm/opn-26.7/scratch.sh start && sh ~/vm/opn-26.7/deploy-ferrowall.sh`.
  Expected: `stock 10540: 200` and `ferrowall 10544: 200`.
- [ ] **Step 2:** Run the full page comparison:
  `cd tools/parity && PARITY_USER=root PARITY_PASS=opnsense node bin/parity.mjs --php http://127.0.0.1:10540 --rust http://127.0.0.1:10544 --out out/design-base`.
  Expected: it finishes; record the list of pages that differ in the ledger as the baseline.
  Every later run must differ on no page outside this list.

### Task 1: Theme tokens

**Files:**
- Modify: `ui/src/theme.tsx`
- Test: `ui/src/theme.test.tsx`

**Interfaces:**
- Produces: `theme` (as today), `Themed` (as today), and
  `export const MONO: string` (monospace font stack),
  `export const SIDEBAR: { background: string; text: string; active: string; activeBar: string }`
  (one set used in both modes), `export const APPBAR_HEIGHT = 56`.

- [ ] **Step 1: Write the failing tests** in `theme.test.tsx`:

```tsx
import { getContrastRatio } from "@mui/material/styles";
import { MONO, SIDEBAR, theme } from "./theme";

const light = theme.colorSchemes.light!.palette;
const dark = theme.colorSchemes.dark!.palette;

test("the accent is OPNsense orange, readable with its text in both modes", () => {
  expect(light.primary.main.toUpperCase()).toBe("#C2560A");
  expect(dark.primary.main.toUpperCase()).toBe("#F28C28");
  for (const p of [light, dark])
    expect(getContrastRatio(p.primary.main, p.primary.contrastText)).toBeGreaterThanOrEqual(4.5);
});

test("status colours read on the page background in both modes", () => {
  for (const p of [light, dark])
    for (const c of [p.success.main, p.error.main, p.warning.main, p.text.disabled])
      expect(getContrastRatio(c, p.background.paper)).toBeGreaterThanOrEqual(3);
});

test("the sidebar is dark, and its text and active item read on it", () => {
  expect(getContrastRatio(SIDEBAR.text, SIDEBAR.background)).toBeGreaterThanOrEqual(4.5);
  expect(getContrastRatio(SIDEBAR.active, SIDEBAR.background)).toBeGreaterThanOrEqual(4.5);
  expect(getContrastRatio(SIDEBAR.activeBar, SIDEBAR.background)).toBeGreaterThanOrEqual(3);
});

test("shape, type and monospace come from the theme", () => {
  expect(theme.shape.borderRadius).toBe(6);
  expect(String(theme.typography.fontFamily)).toMatch(/system-ui/);
  expect(MONO).toMatch(/monospace$/);
});
```

- [ ] **Step 2:** Run `cd ui && npx --no-install vitest run src/theme.test.tsx`.
  Expected: FAIL (`MONO`/`SIDEBAR` not exported; primary is MUI blue).
- [ ] **Step 3: Implement** in `theme.tsx`: `colorSchemes` with the light and dark palettes
  above (`background.default` a light grey `#F6F7F9` / dark `#11151C`, paper white / `#171C24`;
  greys tuned to pass the tests), `shape.borderRadius: 6`, `typography.fontFamily` the system
  stack (`system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif`),
  and component overrides: `MuiButton` `disableElevation` and `textTransform: "none"`;
  `MuiTableCell` head cells 12 px semibold uppercase muted on a tinted background, body rows
  ~36 px; `MuiTabs` accent indicator; `MuiPaper` outlined default with 1 px divider border;
  `MuiAppBar` `color: "inherit"` with paper background and a bottom border, no shadow;
  `MuiChip` small radius; `MuiDialog` radius 8; below `sm`, `MuiButton`, `MuiIconButton` and
  `MuiFab` get a 44 px minimum height and width (touch targets). Keep `Themed` and
  `enableColorScheme`. Add a test: below `sm` the emitted styles give `MuiIconButton-root` a
  `min-height:44px`.
- [ ] **Step 4:** Run the same test plus the full suite: `npx --no-install vitest run`.
  Expected: PASS; no other test fails (tests asserting MUI default colours, if any, are updated
  only where they test colour, not behaviour).
- [ ] **Step 5: Commit** `ui/src/theme.tsx ui/src/theme.test.tsx`: "UI: the design pass's theme
  (accent, palette, type, shape, component defaults)".

### Task 2: Shell (sidebar, top bar, page title)

**Files:**
- Modify: `ui/src/shell/Shell.tsx`, `ui/src/shell/Menu.tsx`, `ui/src/shell/Breadcrumbs.tsx`
- Test: `ui/src/shell/Shell.test.tsx`

**Interfaces:**
- Consumes: `SIDEBAR`, `APPBAR_HEIGHT` from Task 1.
- Produces: nothing new for later tasks.

- [ ] **Step 1: Write the failing tests** in `Shell.test.tsx` (use the file's existing render
  helpers and served shell/menu fixtures):
  - "the header shows the host and the ferrowall mark, never OPNsense's":
    `getByText(<fixture hostname>)`; `getByText("ferrowall")`; and
    `within(getByRole("banner")).queryByText(/OPNsense/)` is null.
  - "the open page's menu item is marked current": the selected trail's leaf link has
    `aria-current="page"`, and no other menu link has it.
  - "the page title is the menu path as stock heads it": `getByRole("heading", { level: 1 })`
    has the text `names.join(": ")` (unchanged behaviour, guards the restyle).
- [ ] **Step 2:** Run `npx --no-install vitest run src/shell/Shell.test.tsx`. Expected: the
  first two FAIL.
- [ ] **Step 3: Implement.**
  - `Shell.tsx`: `AppBar` uses the theme's paper style (Task 1 override), height
    `APPBAR_HEIGHT`; left of the hostname a small "ferrowall" mark
    (`Typography variant="caption"`, muted, not translated: it is the product's name).
    Drawer paper: `SIDEBAR.background`, text `SIDEBAR.text`, no right border. Main area
    background `background.default`, padding `{ xs: 2, md: 3 }`.
  - `Menu.tsx`: items in `SIDEBAR.text`; the current leaf gets `aria-current="page"`, colour
    `SIDEBAR.active`, a 3 px `SIDEBAR.activeBar` left border and a faint accent background;
    section icons inherit the text colour.
  - `Breadcrumbs.tsx`: the `h1` becomes `variant="h5"`, weight 600, `mb: 2`; same text.
- [ ] **Step 4:** Run the shell tests and the full suite. Expected: PASS.
- [ ] **Step 5: Commit** the three files and the test: "UI: the shell in the design pass's
  style".

### Task 3: Page states

**Files:**
- Create: `ui/src/shell/states.tsx`
- Modify: `ui/src/shell/Shell.tsx` (the `Suspense` fallback and the shell's own loading),
  `ui/src/shell/PageBoundary.tsx` (its error view)
- Test: `ui/src/shell/states.test.tsx`

**Interfaces:**
- Produces:
  - `export function Loading({ rows }: { rows?: number }): JSX.Element`: placeholder lines
    (MUI `Skeleton`, `rows` default 3) with `role="progressbar"` and
    `aria-label={t("Loading")}`.
  - `export function Failure({ message, onRetry }: { message: string; onRetry?: () => void }): JSX.Element`:
    an error `Alert` with the message and, when `onRetry` is given, a `t("Retry")` button.
  - `export function Empty({ action }: { action?: ReactNode }): JSX.Element`:
    `t("No results found")` centred, muted, then `action`.

- [ ] **Step 1: Write the failing tests:**
  - "Loading is announced": `getByRole("progressbar", { name: "Loading" })`.
  - "Failure shows the message and retries": message text present; clicking "Retry" calls
    `onRetry` once; without `onRetry` there is no button.
  - "Empty says stock's words and offers the action": `getByText("No results found")`;
    a passed `<button>Add</button>` renders.
- [ ] **Step 2:** Run `npx --no-install vitest run src/shell/states.test.tsx`. Expected: FAIL
  (module missing).
- [ ] **Step 3: Implement** `states.tsx`; use `Loading` for `PageView`'s `Suspense` fallback and
  the shell's own wait (replacing `LinearProgress`), and `Failure` in `PageBoundary` (its retry
  remounts the page: a `key` bump).
- [ ] **Step 4:** Run the new tests and the full suite. Expected: PASS (update tests that look
  for MUI's `LinearProgress` to look for the "Loading" progressbar).
- [ ] **Step 5: Commit**: "UI: one loading, empty and failure state for every page".

### Task 4: ModelGrid on desktop

**Files:**
- Modify: `ui/src/grid/ModelGrid.tsx`
- Test: `ui/src/grid/ModelGrid.test.tsx`

**Interfaces:**
- Consumes: `Loading`, `Failure` from Task 3.

- [ ] **Step 1: Write the failing tests:**
  - "before the first answer the grid shows its header and placeholder rows": with a `source`
    that never resolves, the column headers render and
    `getByRole("progressbar", { name: "Loading" })` is inside the table.
  - "a failed search offers Retry, which searches again": `source` rejects once then resolves;
    click "Retry"; the rows appear; `source` was called twice.
  - "one primary button": with `apply` set, "Apply" has class `MuiButton-contained` and "Add"
    does not; without `apply`, "Add" is the contained one.
  - Keep: the existing "No results found" row test (desktop empty state stays a table row so
    parity reads the same text).
- [ ] **Step 2:** Run `npx --no-install vitest run src/grid/ModelGrid.test.tsx`. Expected: the
  new tests FAIL.
- [ ] **Step 3: Implement:** placeholder rows (one `TableRow` with a `colSpan` cell holding
  `<Loading rows={3} />`) while `result` is undefined and no failure; on a failed search,
  `<Failure message onRetry={reload} />` in place of the plain `Alert`; toolbar order: search,
  flexible space, actions, "Delete selected", "Add" (with an `AddIcon` start icon), maximize;
  "Add" is `contained` unless the grid has `apply`, in which case "Apply" is the only contained
  button. `statusled` and `boolean` icons keep their `data-value` and colours (success / error /
  disabled). Text, labels and element roles otherwise unchanged.
- [ ] **Step 4:** Run the grid tests and the full suite. Expected: PASS.
- [ ] **Step 5: Commit**: "UI: grids load, fail and act in the design pass's style".

Note (plan decision): the spec's sticky table header is left out of step 1. A sticky header
needs the table outside a horizontal scroll container, and ModelGrid's container scrolls
sideways for wide grids; solving both belongs with step 3's table work. Ledger it as a ruling.

### Task 5: ModelGrid as cards on a phone

**Files:**
- Create: `ui/src/grid/cards.ts`, `ui/src/grid/GridCards.tsx`
- Modify: `ui/src/grid/ModelGrid.tsx`
- Test: `ui/src/grid/cards.test.ts`, `ui/src/grid/ModelGrid.test.tsx`

**Interfaces:**
- Produces:
  - `export interface CardLayout { title: GridColumn | undefined; status: GridColumn | undefined; rest: GridColumn[] }`
  - `export function cardLayout(columns: GridColumn[], pick?: { title?: string; status?: string }): CardLayout`
    in `cards.ts`. Rules: `pick` wins when it names a shown column. Title: the column with id
    `description`, else the first column with no formatter, else the first column that is not
    `commands`, `rowtoggle`, `statusled` or `boolean`, else undefined. Status: the first
    `rowtoggle`, else `statusled`, else `boolean` column. Rest: the other shown columns in their
    order, without `commands` and the title/status.
  - ModelGrid prop `card?: { title?: string; status?: string }` passed to `cardLayout`.
  - `GridCards` renders the cards from what ModelGrid already computes (rows, the `cell()`
    renderer, the offered commands, selection); it is internal to ModelGrid.

- [ ] **Step 1: Write the failing tests.** `cards.test.ts`:
  - title is `description` when present; else first plain column; with only formatted columns
    (`statusled`, `bytes`) the title is the `bytes` column (first non-icon); status prefers
    `rowtoggle` over `statusled` over `boolean`; `rest` excludes `commands`, title and status;
    `pick` overrides; an unknown `pick` is ignored.
  In `ModelGrid.test.tsx`, with `matchMedia` stubbed so `(min-width:600px)` is false:
  - "on a phone each row is a card": no `table` element; each row's description is visible;
    its other columns read on one line joined with " · ".
  - "a card's Actions menu has the row's commands": click the button named "Actions"; menu
    items "Edit", "Clone", "Delete" (as the row offers them).
  - "tapping a card opens its editor": click the card's title; the edit dialog opens with the
    row's values.
  - "Add is a floating button": `getByRole("button", { name: "Add" })` has class `MuiFab-root`.
  - "a long unbroken value stays inside the card" (Review Focus 1): a row with a 200-char
    description and an IPv6 address; the card's text elements carry
    `overflowWrap: "anywhere"` (assert via the element's computed style or class from `sx`)
    and the card has `minWidth: 0`.
  - "the row toggle still works in a card": clicking the card's `[data-rowtoggle]` checkbox
    posts the toggle URL.
- [ ] **Step 2:** Run both test files. Expected: FAIL.
- [ ] **Step 3: Implement.** `ModelGrid` reads
  `const phone = !useMediaQuery(theme.breakpoints.up("sm"), { defaultMatches: true, noSsr: true })`.
  Phone: search field full width, then `GridCards`, then pagination; "Add" becomes a `Fab`
  (bottom right, above content, `aria-label={t("Add")}`); "Apply" stays a contained button
  under the cards. A card is an outlined `Paper`: line 1 the title cell and the status cell
  (`cell()` output, so toggles keep `data-rowtoggle`), line 2 the rest's text joined " · " in
  `MONO`, then any `rowCommands` output; an `IconButton aria-label={t("Actions")}` opens a
  `Menu` of the offered commands (same handlers as the desktop icons); clicking the card body
  (not the toggle or menu) opens edit when edit is offered. Selection: a checkbox at the card's
  left when `select`. `groupRow` renders as a subheader between cards; child rows are indented
  cards. Desktop (≥ sm) output is unchanged from Task 4.
- [ ] **Step 4:** Run the grid tests and the full suite. Expected: PASS.
- [ ] **Step 5: Commit**: "UI: grids become cards on a phone".

### Task 6: Dialogs and forms on a phone

**Files:**
- Create: `ui/src/forms/ActionBar.tsx`, `ui/src/forms/ErrorSummary.tsx`
- Modify: `ui/src/grid/EditDialog.tsx`, `ui/src/forms/ModelForm.tsx`
- Test: `ui/src/forms/ActionBar.test.tsx`, `ui/src/forms/ErrorSummary.test.tsx`,
  `ui/src/grid/EditDialog.test.tsx` (create if absent), `ui/src/forms/ModelForm.test.tsx`

**Interfaces:**
- Produces:
  - `export function ActionBar({ children }: { children: ReactNode }): JSX.Element`: a row of
    buttons; below `md` it is `position: sticky; bottom: 0` with the paper background and a top
    divider, marked `data-actionbar=""`.
  - `export function ErrorSummary({ errors, labels }: { errors: Record<string, string | string[]>; labels: Record<string, string> }): JSX.Element | null`:
    null when `errors` is empty; else an error `Alert` titled `t("Errors")` listing each field's
    label (falling back to its id) as a link-button that focuses `document.getElementById(id)`.

- [ ] **Step 1: Write the failing tests:**
  - `ActionBar`: renders its children inside `[data-actionbar]`; with `matchMedia` narrow the
    element's `sx` makes it sticky (assert the emitted style text contains `position:sticky`,
    as `theme.test.tsx` reads emitted styles).
  - `ErrorSummary`: empty → renders nothing; two errors → heading "Errors" and two buttons
    named by the labels; clicking one focuses the input with that id.
  - `EditDialog`: narrow → the dialog paper has class `MuiDialog-paperFullScreen`; wide → not.
    "rotating keeps what was typed" (Review Focus 4): narrow, type into a field, flip the
    `matchMedia` stub to wide and rerender, the field still holds the typed text.
  - `ModelForm`: its Save/Apply button is inside `[data-actionbar]`; after a save answered with
    validation errors, `ErrorSummary` lists the failing fields.
- [ ] **Step 2:** Run the four test files. Expected: FAIL.
- [ ] **Step 3: Implement:** `EditDialog` `fullScreen` below `sm` (`useMediaQuery`), its
  `DialogActions` keep Cancel/Save; `ErrorSummary` at the top of `EditDialog`'s content and of
  `ModelForm` when the last save returned field errors (labels from the form definition);
  `ModelForm` wraps its button in `ActionBar`. The dialog's state is held above the
  `fullScreen` switch so toggling it does not remount the form.
- [ ] **Step 4:** Run the tests and the full suite. Expected: PASS.
- [ ] **Step 5: Commit**: "UI: dialogs fill a phone, Save stays in reach, errors are listed".

### Task 7: Multi-select dropdown

**Files:**
- Create: `ui/src/forms/MultiChoice.tsx`
- Modify: `ui/src/forms/Field.tsx` (the `select_multiple` branch only; `dropdown` stays a
  `NativeSelect`)
- Test: `ui/src/forms/MultiChoice.test.tsx`, `ui/src/forms/FormBody.test.tsx`

**Interfaces:**
- Produces:
  `export function MultiChoice({ id, label, options, value, placeholder, disabled, error, onChange }: { id: string; label: string; options: Option[]; value: string[]; placeholder: string; disabled?: boolean; error?: boolean; onChange: (value: string[]) => void }): JSX.Element`.
  `placeholder` is what the closed control shows with nothing chosen (Field passes the hint,
  else `t("Nothing selected")`, as today).

- [ ] **Step 1: Write the failing tests** (`MultiChoice.test.tsx`):
  - "closed, it shows the chosen labels as stock's selectpicker does": value `["lan","wan"]`
    with labels LAN, WAN → the button reads "LAN, WAN"; empty value → the placeholder.
  - "it keeps a laid-out native select the parity tool reads": `container.querySelector("select[multiple]")`
    exists, has `id`, its selected options equal `value`, it is not `hidden`, and its inline/
    class style is not `display: none` (it uses the clip pattern).
  - "the open list is checkboxes in a listbox": click the button; `getByRole("listbox")` holds a
    checkbox per option; ticking "WAN" calls `onChange(["lan","wan"])` in option order.
  - "Select All and Clear": both present in the open list; they set all / none.
  - "optgroups show as headings": options with optgroup "Interfaces" render a subheader
    "Interfaces" in the list, and the native select has an `<optgroup label="Interfaces">`.
  - "values not among the options are kept and shown" (Review Focus 3): value
    `["lan","10.0.0.0/8"]` with only LAN as an option → the button reads "LAN, 10.0.0.0/8", the
    native select still has a selected option `10.0.0.0/8`, ticking another option keeps
    `10.0.0.0/8` in the `onChange` value.
  - `FormBody.test.tsx`: a `select_multiple` field renders `MultiChoice` (a button with the
    field's label) and the tokenize "Add" row still adds a free value.
- [ ] **Step 2:** Run both files. Expected: FAIL.
- [ ] **Step 3: Implement** `MultiChoice`: an outlined input-styled `ButtonBase` with the
  label (shrunk, as other fields) and the summary text (stock's selectpicker
  `selectedTextFormat: values`: labels joined ", "); a `Popover` with
  `role="listbox"` `aria-multiselectable="true"` containing "Select All" / "Clear" and a
  `FormControlLabel`+`Checkbox` per option, grouped under `ListSubheader`s by optgroup; the
  native `<select multiple id={id}>` beside it, visually hidden by the clip pattern
  (`position:absolute; width:1px; height:1px; overflow:hidden; clip:rect(0 0 0 0); white-space:nowrap`)
  and `tabIndex={-1}`, `aria-hidden`, mirroring `value` (unknown values as extra options) with
  a no-op `onChange` handler. `Field` passes the existing props; error and help rendering stay
  in `Field`.
- [ ] **Step 4:** Run the tests and the full suite. Expected: PASS.
- [ ] **Step 5: Commit**: "UI: multi-selects become a checkbox dropdown".

### Task 8: Phone check and screenshots (parity tool)

**Files:**
- Create: `tools/parity/src/phone.js`, `tools/parity/bin/phone.mjs`, `tools/parity/bin/shots.mjs`
- Modify: `tools/parity/README.md` (a "Phones and screenshots" section)
- Test: `tools/parity/test/phone.test.js`

**Interfaces:**
- Produces:
  - `export function phoneProblems(snapshot)` in `src/phone.js`. `snapshot` is
    `{ url, scrollWidth, innerWidth, grids: [{ tables: number, cards: number, rows: number }], dialog: { phone: string[], desktop: string[] } | null }`;
    it returns an array of problem strings: `"sideways scroll"` when
    `scrollWidth > innerWidth`; `"grid drawn as a table"` when a grid has `tables > 0`;
    `"rows without cards"` when `rows > 0 && cards === 0`; and
    `"dialog lacks <id>"` for each id in `dialog.desktop` missing from `dialog.phone`.
  - `bin/phone.mjs` (ferrowall side only): signs in with `login()` from `src/session.js`,
    takes pages from `pages.json` through `selectPages()` (`--only`/`--except` as parity.mjs),
    opens each at 390×844, collects the snapshot (grids are `[data-grid]` elements: ModelGrid
    gets `data-grid=""` on its root in this task; `rows` from the grid's result total shown,
    `cards` counts `[data-card]`), and for the first card with an "Actions" menu opens Edit and
    records the dialog's field ids (`input, select, textarea` with an `id`), then repeats that at
    1440×1000 for the desktop list; prints one line per page with problems, then
    `phone: ok` or `phone: FAILED (<n> pages)`, exit 1 on failure.
  - `bin/shots.mjs --out <dir> [--only ...]`: for each selected page, PNGs at 1440×1000 and
    390×844 in light and dark (`colorScheme` context option), named
    `<slug>-<width>-<scheme>.png`.
  - ModelGrid's root gets `data-grid=""`; each card `data-card=""` (modify
    `ui/src/grid/ModelGrid.tsx`/`GridCards.tsx`, with a ModelGrid test asserting both).

- [ ] **Step 1: Write the failing tests** (`phone.test.js`, `node:test`): each problem string
  above from a crafted snapshot, and `[]` for a clean one.
- [ ] **Step 2:** Run `cd tools/parity && npm test`. Expected: FAIL (module missing).
- [ ] **Step 3: Implement** the three files and the two `data-` attributes.
- [ ] **Step 4:** Run `npm test` and `(cd ../.. && npx --no-install biome check tools/parity)`
  and the UI grid tests. Expected: PASS.
- [ ] **Step 5: Commit**: "Parity: a phone check and light/dark screenshots".

### Task 9: Verify on the throwaway

**Files:** fixes only, wherever the checks point.

- [ ] **Step 1:** `cd ui && npx --no-install vitest run && npx --no-install tsc --noEmit -p . && npx --no-install biome ci src`.
  Expected: all pass.
- [ ] **Step 2:** `sh ~/vm/opn-26.7/deploy-ferrowall.sh`. Expected: both sides 200.
- [ ] **Step 3:** Desktop parity:
  `PARITY_USER=root PARITY_PASS=opnsense node bin/parity.mjs --php http://127.0.0.1:10540 --rust http://127.0.0.1:10544 --out out/design-1`.
  Expected: no page differs that wasn't in Task 0's baseline list. A new difference is fixed in
  the UI (never in `signature.js`) and the run repeated.
- [ ] **Step 4:** Phone check: `PARITY_USER=root PARITY_PASS=opnsense node bin/phone.mjs --rust http://127.0.0.1:10544`.
  Expected: `phone: ok`. Pages that open in the PHP GUI are skipped by the script (no
  `[data-grid]` and no ferrowall route); sideways scroll on a ferrowall page is a failure to
  fix here.
- [ ] **Step 5:** Screenshots of the review set: `node bin/shots.mjs --out out/shots-1 --only /ui/firewall/alias --only /ui/cron --only /ui/core/user --only /system_authservers.php --only /ui/unbound/overrides --only /ui/kea/dhcp/v4 --only /ui/core/dashboard`.
  Read each PNG; fix anything that breaks the look described in the spec (contrast, clipped
  text, misaligned toolbars, cards that don't read). Record the set in the ledger.
- [ ] **Step 6:** Commit any fixes (each with its test), then `sh ~/vm/opn-26.7/scratch.sh reset`.
