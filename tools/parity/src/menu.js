// The menu as a person sees it in each GUI's sidebar, and how the two differ.

const key = (path) => path.join(" > ");

/**
 * The sidebar's entries in menu order, each as its path of names and its URL, a section
 * with an empty URL. The stock
 * sidebar (base_menu_system.volt) nests a submenu's links in the `.collapse` after its
 * toggle; ferrowall's marks its submenus with `data-menu-section` and their links with
 * `data-menu-url`.
 * @param {import("playwright").Page} page
 * @param {"php"|"rust"} side
 * @returns {Promise<{path: string[], url: string}[]>}
 */
export async function readMenu(page, side) {
  if (side === "php") {
    await page.waitForSelector("#mainmenu a", { state: "attached" });
    return page.evaluate(() => {
      const name = (a) => a.textContent.replace(/\s+/g, " ").trim();
      const entries = [];
      const walk = (container, path) => {
        for (const a of container.querySelectorAll(":scope > a")) {
          // An entry a script hid (`.hide()`: the Favorites header with no favourites) is
          // not drawn, nor is its submenu; a collapsed submenu still is.
          if (a.style.display === "none") continue;
          if (a.dataset.toggle === "collapse") {
            entries.push({ path: [...path, name(a)], url: "" });
            const children = a.nextElementSibling;
            if (children) walk(children, [...path, name(a)]);
          } else {
            entries.push({
              path: [...path, name(a)],
              url: a.getAttribute("href"),
            });
          }
        }
      };
      walk(document.querySelector("#mainmenu > .list-group"), []);
      return entries;
    });
  }
  await page.waitForSelector('nav[aria-label="Menu"] [data-menu-url]', {
    state: "attached",
  });
  return page.evaluate(() => {
    const name = (item) => item.textContent.replace(/\s+/g, " ").trim();
    const entries = [];
    const walk = (list, path) => {
      for (const item of list.children) {
        if (item.dataset.menuUrl !== undefined) {
          entries.push({
            path: [...path, name(item)],
            url: item.dataset.menuUrl,
          });
        } else if (item.dataset.menuSection !== undefined) {
          entries.push({ path: [...path, name(item)], url: "" });
          const children = item.nextElementSibling?.querySelector(
            "[data-menu-children]",
          );
          if (children) walk(children, [...path, name(item)]);
        }
      }
    };
    walk(document.querySelector('nav[aria-label="Menu"] > ul'), []);
    return entries;
  });
}

/** Each section's entries in order: the names under each path, `""` for the top. */
function orders(entries) {
  const sections = new Map();
  for (const { path } of entries) {
    for (let depth = 0; depth < path.length; depth++) {
      const parent = key(path.slice(0, depth));
      const names = sections.get(parent) ?? [];
      if (!names.includes(path[depth])) names.push(path[depth]);
      sections.set(parent, names);
    }
  }
  return sections;
}

/**
 * What differs between the stock menu and ferrowall's: entries missing, extra, renamed
 * (another name at the same place for the same URL), at a different URL, or in a
 * different order within a section.
 * @returns {string[]}
 */
export function compareMenus(php, rust) {
  const differences = [];
  const theirs = new Map(rust.map((entry) => [key(entry.path), entry]));
  const ours = new Map(php.map((entry) => [key(entry.path), entry]));
  const extra = rust.filter((entry) => !ours.has(key(entry.path)));
  for (const entry of php) {
    const found = theirs.get(key(entry.path));
    if (found) {
      if (found.url !== entry.url)
        differences.push(
          `different url: ${key(entry.path)}: ${entry.url}, ferrowall ${found.url}`,
        );
      continue;
    }
    const parent = key(entry.path.slice(0, -1));
    const at = extra.findIndex(
      (other) =>
        other.url === entry.url && key(other.path.slice(0, -1)) === parent,
    );
    if (at === -1) {
      differences.push(`missing: ${key(entry.path)} (${entry.url})`);
    } else {
      const [renamed] = extra.splice(at, 1);
      differences.push(
        `renamed: ${key(entry.path)} is ${key(renamed.path)} (${entry.url})`,
      );
    }
  }
  for (const entry of extra)
    differences.push(`extra: ${key(entry.path)} (${entry.url})`);
  if (differences.length > 0) return differences;
  const theirOrders = orders(rust);
  for (const [section, names] of orders(php)) {
    const other = theirOrders.get(section) ?? [];
    if (names.join("\n") !== other.join("\n"))
      differences.push(
        `order: ${section || "(top)"}: ${names.join(", ")}; ferrowall ${other.join(", ")}`,
      );
  }
  return differences;
}
