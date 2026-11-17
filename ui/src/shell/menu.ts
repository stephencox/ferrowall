// The menu tree as the API gives it, for showing: names decoded, and where the browser is.
import { decodeEntities } from "../html";
import type { Location } from "../navigation";
import type { MenuEntry } from "./types";

/** The tree with its names and URLs as they read, the API having escaped them. */
export function decodeMenu(entries: MenuEntry[]): MenuEntry[] {
  return entries.map((entry) => ({
    ...entry,
    VisibleName: decodeEntities(entry.VisibleName),
    Url: decodeEntities(entry.Url),
    Children: decodeMenu(entry.Children),
  }));
}

/** Whether an entry shows in the menu: hidden entries only select their parents. */
export function shown(entry: MenuEntry): boolean {
  return (
    entry.Visibility !== "hidden" &&
    (entry.Url !== "" || entry.Children.some(shown))
  );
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
