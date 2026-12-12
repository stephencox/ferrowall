// The phone check: on a 390 px screen a page must not scroll sideways, each grid must be cards
// (not a table), and a card's Edit dialog must hold every field the desktop dialog holds.

export const PHONE = { width: 390, height: 844 };
export const DESKTOP = { width: 1440, height: 1000 };

/**
 * @param {{url: string, scrollWidth: number, innerWidth: number,
 *   grids: {tables: number, cards: number, rows: number}[],
 *   dialog: {phone: string[], desktop: string[]} | null}} snapshot
 * @returns {string[]} what is wrong with the page on a phone
 */
export function phoneProblems(snapshot) {
  const problems = [];
  if (snapshot.scrollWidth > snapshot.innerWidth)
    problems.push("sideways scroll");
  if (snapshot.grids.some((grid) => grid.tables > 0))
    problems.push("grid drawn as a table");
  if (snapshot.grids.some((grid) => grid.rows > 0 && grid.cards === 0))
    problems.push("rows without cards");
  if (snapshot.dialog) {
    const have = new Set(snapshot.dialog.phone);
    for (const id of snapshot.dialog.desktop)
      if (!have.has(id)) problems.push(`dialog lacks ${id}`);
  }
  return problems;
}

/** Opens `url` on ferrowall and waits for its grids to have loaded. */
export async function open(page, base, url, size) {
  await page.setViewportSize(size);
  await page.goto(base + url, { waitUntil: "load" });
  await page.waitForLoadState("networkidle");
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
        rows: total ? Number(total[1]) : 0,
      };
    }),
  }));
}

/**
 * The ids of the fields in the Edit dialog of the first row, or null when the page has no
 * such row. A phone opens it from the card's Actions menu, a desktop from the row's Edit button.
 */
async function editFields(page, phone) {
  const trigger = phone
    ? page.locator("[data-grid] [data-card]").first()
    : page.locator('[data-grid] tbody tr button[aria-label="Edit"]').first();
  if (!(await trigger.count())) return null;
  if (phone) {
    await trigger.getByRole("button", { name: "Actions" }).click();
    await page.getByRole("menuitem", { name: "Edit", exact: true }).click();
  } else {
    await trigger.click();
  }
  const dialog = page.getByRole("dialog").last();
  await dialog.waitFor();
  await page.waitForLoadState("networkidle");
  await page.waitForTimeout(500);
  const ids = await dialog
    .locator("input[id], select[id], textarea[id]")
    .evaluateAll((fields) => fields.map((field) => field.id));
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "detached" }).catch(() => undefined);
  return ids;
}

/** The phone snapshot of one page; the dialog compares the phone's fields with the desktop's. */
export async function collect(page, base, url) {
  await open(page, base, url, DESKTOP);
  const desktop = await editFields(page, false);
  await open(page, base, url, PHONE);
  const snapshot = await measure(page);
  const phone = desktop ? await editFields(page, true) : null;
  return {
    url,
    ...snapshot,
    dialog: desktop ? { phone: phone ?? [], desktop } : null,
  };
}
