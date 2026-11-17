// The pages the UI has, by their OPNsense URL: each Volt view's twin under views/ and each
// legacy page's under www/ (STYLE.md). A URL not listed here opens in the PHP GUI.
import type { ComponentType, LazyExoticComponent } from "react";

/** A page, given its tab: the URL's fragment, as the stock pages read it. */
export type Page = ComponentType<{ tab: string }>;

export type Pages = ReadonlyMap<string, LazyExoticComponent<Page>>;

export const pages: Pages = new Map();

/** The page for `pathname`, one trailing `/` ignored. */
export function pageFor(
  pathname: string,
  registry: Pages = pages,
): LazyExoticComponent<Page> | undefined {
  const path =
    pathname.length > 1 && pathname.endsWith("/")
      ? pathname.slice(0, -1)
      : pathname;
  return registry.get(path);
}
