// The phone check: on a 390 px screen a page must not scroll sideways, each grid must be cards
// (not a table), and a card's Edit dialog must hold every field the desktop dialog holds.

export const PHONE = { width: 390, height: 844 };
export const DESKTOP = { width: 1440, height: 1000 };

/** How long a page has to go quiet on the network; a page that polls never does. */
const QUIET_MS = 15000;

/**
 * @typedef {{url: string, scrollWidth: number, innerWidth: number,
 *   grids: {tables: number, cards: number, groups?: number, rows: number}[],
 *   dialog: {phone: string[], desktop: string[]} | null,
 *   dialogError?: string, dialogUnchecked?: "read-only" | "first page"}} Snapshot
 */

/**
 * @param {Snapshot} snapshot
 * @returns {string[]} what is wrong with the page on a phone
 */
export function phoneProblems(snapshot) {
  const problems = [];
  if (snapshot.scrollWidth > snapshot.innerWidth)
    problems.push("sideways scroll");
  if (snapshot.grids.some((grid) => grid.tables > 0))
    problems.push("grid drawn as a table");
  // A collapsed group shows its header and none of its rows' cards.
  if (
    snapshot.grids.some(
      (grid) => grid.rows > 0 && grid.cards === 0 && !grid.groups,
    )
  )
    problems.push("rows without cards");
  if (snapshot.dialogError)
    problems.push(`dialog check failed: ${snapshot.dialogError}`);
  if (snapshot.dialog) {
    const have = new Set(snapshot.dialog.phone);
    for (const id of snapshot.dialog.desktop)
      if (!have.has(id)) problems.push(`dialog lacks ${id}`);
  }
  return problems;
}

/**
 * What the check could not look at, which is no fault of the page: a read-only grid (a log,
 * the firewall states) has no Edit dialog by design, and an editable grid may have no row
 * offering Edit on its first page (only the system's own aliases or groups).
 * @param {Snapshot} snapshot
 * @returns {string[]}
 */
export function phoneNotes(snapshot) {
  if (snapshot.dialogUnchecked === "read-only") return ["read-only grid"];
  if (snapshot.dialogUnchecked === "first page")
    return ["no editable row on the first page"];
  return [];
}

/**
 * @typedef {{visible: boolean, editable: boolean, edits: boolean[]}} DesktopGrid
 *   a `[data-grid]` on the desktop: whether it is on screen, whether it has an edit dialog
 *   (`data-grid-edit`), and per row of its table body whether that row's Edit is on screen.
 */

/**
 * Why a page with rows had no dialog checked: no grid on screen has an edit dialog, or one
 * has but no row on its first page offers Edit.
 * @param {DesktopGrid[]} grids
 * @returns {"read-only" | "first page"}
 */
export function uncheckedReason(grids) {
  return grids.some((grid) => grid.visible && grid.editable)
    ? "first page"
    : "read-only";
}

/**
 * The phone's card for the desktop's row number `row`, as an index among the grid's
 * `[data-card]`, or -1. ModelGrid draws the same rows in the same order both ways: a group
 * header is a table row on the desktop and a `[data-card-group]` on the phone, every other
 * row (an open row's children too) a table row and a `[data-card]`. So when the phone draws
 * as many items as the desktop drew rows, row n is item n.
 * @param {number} row
 * @param {number} rowCount the desktop table body's rows
 * @param {("card" | "group")[]} items the phone's cards and group headers, in order
 */
export function cardFor(row, rowCount, items) {
  if (items.length !== rowCount || items[row] !== "card") return -1;
  return items.slice(0, row).filter((item) => item === "card").length;
}

/**
 * Waits for the network to go quiet, as long as `QUIET_MS`: a page that polls (WireGuard's
 * status, IPsec's tunnels) never goes quiet and is measured as it stands, as the parity
 * tool reads a page whose load never ends.
 */
export async function quiet(page) {
  try {
    await page.waitForLoadState("networkidle", { timeout: QUIET_MS });
  } catch (error) {
    if (!/Timeout/.test(error.message)) throw error;
  }
}

/** Opens `url` on ferrowall and waits for its grids to have loaded. */
export async function open(page, base, url, size) {
  await page.setViewportSize(size);
  await page.goto(base + url, { waitUntil: "load" });
  await quiet(page);
  await page.waitForTimeout(800);
}

/** The page's width figures and, per `[data-grid]`, its tables, cards and result total. */
async function measure(page) {
  return page.evaluate(() => ({
    scrollWidth: document.documentElement.scrollWidth,
    innerWidth: window.innerWidth,
    grids: [...document.querySelectorAll("[data-grid]")].map((grid) => {
      // The paging line reads "1–10 of 25"; the total is its last number.
      const line =
        grid.querySelector(".MuiTablePagination-displayedRows")?.textContent ??
        "";
      const total = /(\d+)\s*$/.exec(line.trim());
      return {
        tables: grid.querySelectorAll("table").length,
        cards: grid.querySelectorAll("[data-card]").length,
        groups: grid.querySelectorAll("[data-card-group]").length,
        rows: total ? Number(total[1]) : 0,
      };
    }),
  }));
}

/** The pages ferrowall draws: its /ui/ routes and the legacy `/<name>.php` pages. */
export function isOwnUrl(url) {
  const path = new URL(url, "http://host").pathname;
  return (
    path === "/ui" || path.startsWith("/ui/") || /^\/[^/]+\.php$/.test(path)
  );
}

/** React 19's `useId()` ids: "_r_1r_". */
const REACT_ID = /^_r_[0-9a-z]+_$/;

/**
 * A dialog's field ids. React's `useId()` ids (":r5:", or "_r_5_" from React 19) depend on
 * mount order, so the phone's and the desktop's differ for the same field; they say nothing
 * and are left out.
 */
export function stableIds(ids) {
  return ids.filter(
    (id) => id !== "" && !id.startsWith(":") && !REACT_ID.test(id),
  );
}

/**
 * The index of the first grid that is on screen with an edit command on screen, or -1. A
 * grid in a hidden tab is still in the page, but its Edit cannot be clicked.
 * @param {{visible: boolean, edit: boolean}[]} grids
 */
export function firstEditable(grids) {
  return grids.findIndex((grid) => grid.visible && grid.edit);
}

/** Each `[data-grid]` on the desktop, as `DesktopGrid`. */
async function desktopGrids(page) {
  return page.locator("[data-grid]").evaluateAll((all) =>
    all.map((grid) => {
      const shown = (element) => element.getClientRects().length > 0;
      const body = grid.querySelector("table > tbody");
      return {
        visible: shown(grid),
        editable: grid.hasAttribute("data-grid-edit"),
        edits: [...(body?.children ?? [])].map((row) =>
          [...row.querySelectorAll('[data-command="edit"]')].some(shown),
        ),
      };
    }),
  );
}

/** The phone's cards and group headers of grid number `index`, in order. */
async function phoneItems(page, index) {
  return page
    .locator("[data-grid]")
    .nth(index)
    .locator("[data-card], [data-card-group]")
    .evaluateAll((items) =>
      items.map((item) => (item.hasAttribute("data-card") ? "card" : "group")),
    );
}

/** Opens a card's Actions menu; true when it offers Edit, else the menu is closed again. */
async function offersEdit(page, card) {
  const actions = card.getByRole("button", { name: "Actions" });
  if ((await actions.count()) === 0) return false;
  await actions.click({ timeout: 5000 });
  const menu = page.locator("[role=menu]");
  await menu.waitFor({ timeout: 5000 });
  if ((await menu.locator('[data-command="edit"]').count()) > 0) return true;
  await page.keyboard.press("Escape");
  await menu.waitFor({ state: "detached" }).catch(() => undefined);
  return false;
}

/**
 * Opens the Edit dialog of row number `row` of grid number `index`: on the desktop by the
 * row's edit icon; on a phone from the Actions menu of the card `cardFor()` pairs with that
 * row, or when rows and cards don't pair up, of the first card whose menu offers Edit. Both
 * go by `data-command`, as a page's own edit label is its title.
 */
async function openEdit(page, index, row, phone) {
  const grid = page.locator("[data-grid]").nth(index);
  if (!phone) {
    await grid
      .locator("table > tbody > tr")
      .nth(row.index)
      .locator('[data-command="edit"]')
      .first()
      .click({ timeout: 5000 });
    return;
  }
  const cards = grid.locator("[data-card]");
  const paired = cardFor(row.index, row.count, await phoneItems(page, index));
  let opened = paired >= 0 && (await offersEdit(page, cards.nth(paired)));
  for (let card = 0; !opened && card < (await cards.count()); card += 1)
    if (card !== paired) opened = await offersEdit(page, cards.nth(card));
  if (!opened) throw new Error("no card offers Edit");
  await page.locator('[role=menu] [data-command="edit"]').click({
    timeout: 5000,
  });
}

/** The ids of the fields in the Edit dialog that `openEdit()` opens. */
async function editFields(page, index, row, phone) {
  await openEdit(page, index, row, phone);
  const dialog = page.getByRole("dialog").last();
  await dialog.waitFor({ timeout: 10000 });
  await quiet(page);
  await page.waitForTimeout(500);
  const ids = await dialog
    .locator("input[id], select[id], textarea[id]")
    .evaluateAll((fields) => fields.map((field) => field.id));
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "detached" }).catch(() => undefined);
  return stableIds(ids);
}

/**
 * The phone snapshot of one page, or null for a page ferrowall does not draw (an address that is
 * not /ui/ or `.php`, a redirect off ferrowall, or the "opens in the PHP GUI" placeholder). The
 * dialog step never loses the measured findings.
 */
export async function collect(page, base, url) {
  if (!isOwnUrl(url)) return null;
  await open(page, base, url, DESKTOP);
  if (!isOwnUrl(page.url())) return null;
  if (await page.locator("main [data-php-gui]").count()) return null;
  const rows = (await measure(page)).grids.some((grid) => grid.rows > 0);
  const grids = await desktopGrids(page);
  const index = firstEditable(
    grids.map((grid) => ({
      visible: grid.visible,
      edit: grid.edits.some(Boolean),
    })),
  );
  // The same row both ways: the first on the desktop whose Edit is on screen.
  const row = index >= 0 && {
    index: grids[index].edits.indexOf(true),
    count: grids[index].edits.length,
  };
  const dialog = { phone: [], desktop: [] };
  let dialogError;
  try {
    if (row) dialog.desktop = await editFields(page, index, row, false);
  } catch (error) {
    dialogError = `desktop: ${error.message.split("\n")[0]}`;
  }
  await open(page, base, url, PHONE);
  const snapshot = await measure(page);
  try {
    if (row && !dialogError)
      dialog.phone = await editFields(page, index, row, true);
  } catch (error) {
    dialogError = `phone: ${error.message.split("\n")[0]}`;
  }
  return {
    url,
    ...snapshot,
    dialog: index >= 0 && !dialogError ? dialog : null,
    dialogError,
    dialogUnchecked: index < 0 && rows ? uncheckedReason(grids) : undefined,
  };
}
