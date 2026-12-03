// The sidebar as /ferrowall/menu gives it: which entries are sections, and where the
// browser is.
import type { Location } from "../navigation";
import type { MenuEntry } from "./types";

/**
 * Whether an entry is a section, as base_menu_system.volt draws the menu: a top-level entry
 * with children, or a second-level entry without a URL. Any other entry is a link, its own
 * children (the hidden ones that only select it, for instance) not drawn.
 */
export function isSection(entry: MenuEntry, depth: number): boolean {
  if (depth === 0) return entry.Children.length > 0;
  return depth === 1 && entry.Url === "";
}

/** How well a menu URL names `href`: exactly, by its `*` pattern, or by its page alone. */
function match(url: string, href: string, path: string): number {
  if (!url) return 0;
  if (url === href) return 3;
  if (url.includes("*")) {
    const pattern = url
      .split("*")
      .map((part) => part.replace(/[.+?^${}()|[\]\\]/g, "\\$&"))
      .join(".*");
    if (new RegExp(`^${pattern}$`).test(href)) return 2;
  }
  return url.split("#")[0] === path ? 1 : 0;
}

/**
 * The entries from the top of the menu down to the one naming the browser's location, the
 * best match first found in menu order; empty when none does. A hidden entry that matched
 * stands for its parent.
 */
export function selectedTrail(
  entries: MenuEntry[],
  location: Location,
): MenuEntry[] {
  const href = location.tab
    ? `${location.path}#${location.tab}`
    : location.path;
  let best: { score: number; trail: MenuEntry[] } = { score: 0, trail: [] };
  const walk = (level: MenuEntry[], above: MenuEntry[]) => {
    for (const entry of level) {
      const trail = [...above, entry];
      const score = match(entry.Url, href, location.path);
      if (score > best.score) best = { score, trail };
      walk(entry.Children, trail);
    }
  };
  walk(entries, []);
  return best.trail.filter((entry) => entry.Visibility !== "hidden");
}

/** A link the sidebar draws, with its place: what the stock script's `MenuItem.breadcrumb()`
 * reads off the drawn menu. */
export interface DrawnLink {
  entry: MenuEntry;
  breadcrumb: string;
}

/** The links the sidebar draws, in menu order (the Favorites section left out). */
export function drawnLinks(entries: MenuEntry[]): DrawnLink[] {
  const found: DrawnLink[] = [];
  const walk = (level: MenuEntry[], depth: number, above: string[]) => {
    for (const entry of level) {
      if (!entry.isVisible || (depth === 0 && entry.Id === "Favorites"))
        continue;
      const names = [...above, entry.VisibleName];
      if (isSection(entry, depth)) walk(entry.Children, depth + 1, names);
      else found.push({ entry, breadcrumb: names.join(": ") });
    }
  };
  walk(entries, 0, []);
  return found;
}

/** `getSelectedUrl()`: the URL of the first selected entry down the trail that has one; for
 * a URL with a fragment, the page's own path with its current tab (opnsense_favorites.js). */
export function favoriteUrl(trail: MenuEntry[], location: Location): string {
  const url = trail.find((entry) => entry.Url !== "")?.Url ?? "";
  const at = url.indexOf("#");
  if (at === -1) return url;
  return `${location.pathname}#${location.tab || url.slice(at + 1)}`;
}
