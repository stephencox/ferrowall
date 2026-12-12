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
 *   dialogError?: string, dialogUnchecked?: boolean}} Snapshot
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
 * the firewall states) has no Edit dialog by design.
 * @param {Snapshot} snapshot
 * @returns {string[]}
 */
export function phoneNotes(snapshot) {
  return snapshot.dialogUnchecked ? ["dialog not checked"] : [];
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

/** Only ferrowall's own routes are SPA pages; the `.php` pages are the stock GUI's. */
export function isSpaUrl(url) {
  const path = new URL(url, "http://host").pathname;
  return path === "/ui" || path.startsWith("/ui/");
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

/** The index (among all `[data-grid]`) of the first visible grid with a visible edit command. */
async function editableGrid(page) {
  const grids = await page.locator("[data-grid]").evaluateAll((all) =>
    all.map((grid) => {
      const shown = (element) => element.getClientRects().length > 0;
      return {
        visible: shown(grid),
        edit: [...grid.querySelectorAll('tbody [data-command="edit"]')].some(
          shown,
        ),
      };
    }),
  );
  return firstEditable(grids);
}

/**
 * The ids of the fields in the Edit dialog of grid number `index`'s first row. A phone opens it
 * from the card's Actions menu, a desktop from the row's edit icon; both by `data-command`, as
 * a page's own edit label is its title.
 */
async function editFields(page, index, phone) {
  const grid = page.locator("[data-grid]").nth(index);
  if (phone) {
    await grid
      .locator("[data-card]")
      .first()
      .getByRole("button", { name: "Actions" })
      .click({ timeout: 5000 });
    await page.locator('[role=menu] [data-command="edit"]').click({
      timeout: 5000,
    });
  } else {
    await grid
      .locator('tbody [data-command="edit"]')
      .first()
      .click({ timeout: 5000 });
  }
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
 * The phone snapshot of one page, or null for a page that is not a ferrowall route (a stock
 * `.php` page, or a redirect out of /ui/). The dialog step never loses the measured findings.
 */
export async function collect(page, base, url) {
  if (!isSpaUrl(url)) return null;
  await open(page, base, url, DESKTOP);
  if (!isSpaUrl(page.url())) return null;
  const rows = (await measure(page)).grids.some((grid) => grid.rows > 0);
  const index = await editableGrid(page);
  const dialog = { phone: [], desktop: [] };
  let dialogError;
  try {
    if (index >= 0) dialog.desktop = await editFields(page, index, false);
  } catch (error) {
    dialogError = `desktop: ${error.message.split("\n")[0]}`;
  }
  await open(page, base, url, PHONE);
  const snapshot = await measure(page);
  try {
    if (index >= 0 && !dialogError)
      dialog.phone = await editFields(page, index, true);
  } catch (error) {
    dialogError = `phone: ${error.message.split("\n")[0]}`;
  }
  return {
    url,
    ...snapshot,
    dialog: index >= 0 && !dialogError ? dialog : null,
    dialogError,
    dialogUnchecked: index < 0 && rows,
  };
}
