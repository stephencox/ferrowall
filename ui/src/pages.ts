// The pages the UI has, by their OPNsense URL: each Volt view's twin under views/ and each
// legacy page's under www/ (STYLE.md). A URL not listed here opens in the PHP GUI.
import { lazy, type ComponentType, type LazyExoticComponent } from "react";

/** A page, given its tab: the URL's fragment, as the stock pages read it. */
export type Page = ComponentType<{ tab: string }>;

export type Pages = ReadonlyMap<string, LazyExoticComponent<Page>>;

const page = (load: () => Promise<Page>) =>
  lazy(() => load().then((component) => ({ default: component })));

const cron = page(() =>
  import("./views/cron/index").then((view) => view.CronIndex),
);

const syslog = page(() =>
  import("./views/syslog/index").then((view) => view.SyslogIndex),
);

const tunables = page(() =>
  import("./views/core/tunables").then((view) => view.CoreTunables),
);

const hasync = page(() =>
  import("./views/core/hasync").then((view) => view.CoreHasync),
);
const hasyncStatus = page(() =>
  import("./views/core/hasync_status").then((view) => view.CoreHasyncStatus),
);

/** Each page by its URL; a key ending in `/*` takes the rest of the path as parameters. */
export const pages: Pages = new Map([
  ["/ui/cron", cron],
  ["/ui/cron/item/open/*", cron],
  ["/ui/core/hasync", hasync],
  ["/ui/core/hasync_status", hasyncStatus],
  ["/ui/core/tunables", tunables],
  ["/ui/syslog", syslog],
]);

/** The page for `pathname`, one trailing `/` ignored. */
export function pageFor(
  pathname: string,
  registry: Pages = pages,
): LazyExoticComponent<Page> | undefined {
  const path =
    pathname.length > 1 && pathname.endsWith("/")
      ? pathname.slice(0, -1)
      : pathname;
  const exact = registry.get(path);
  if (exact) return exact;
  for (const [key, found] of registry) {
    if (key.endsWith("/*") && path.startsWith(key.slice(0, -1))) return found;
  }
  return undefined;
}
