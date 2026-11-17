// Where the UI is: the browser's own path is the page, and its fragment the page's tab, as
// the stock GUI's URLs have them.
import { useSyncExternalStore } from "react";
import { pageFor, pages, type Pages } from "./pages";
import type { ShellFacts } from "./shell/types";

export type Destination =
  | { kind: "page"; path: string; tab: string }
  | { kind: "server"; url: string }
  | { kind: "php"; url: string }
  | { kind: "external"; url: string };

/** Menu URLs ferrowall's server answers itself, outside the UI. */
const SERVER_URLS = ["/index.php?logout"];

/**
 * Where a menu URL opens: a page the UI has, in place; the sign-out, at the server; another
 * site (Help's, `IsExternal`), as it is; anything else (a core page not ported yet, a
 * plugin's page) in the PHP GUI on this host.
 */
export function destination(
  menuUrl: string,
  shell: ShellFacts,
  registry: Pages = pages,
): Destination {
  if (SERVER_URLS.includes(menuUrl)) return { kind: "server", url: menuUrl };
  if (/^https?:\/\//i.test(menuUrl)) return { kind: "external", url: menuUrl };
  const at = menuUrl.indexOf("#");
  const path = at === -1 ? menuUrl : menuUrl.slice(0, at);
  const tab = at === -1 ? "" : menuUrl.slice(at + 1);
  if (pageFor(path.split("?")[0] ?? "", registry))
    return { kind: "page", path, tab };
  return { kind: "php", url: phpGuiUrl(menuUrl, shell) };
}

/** `url` in the PHP GUI, which listens beside ferrowall on this host. */
export function phpGuiUrl(url: string, shell: ShellFacts): string {
  const { protocol, port } = shell.php_gui;
  return `${protocol}://${window.location.hostname}:${port}${url}`;
}

export interface Location {
  pathname: string;
  /** The path with its query. */
  path: string;
  tab: string;
}

const NAVIGATED = "ferrowall:navigate";

function subscribe(changed: () => void) {
  window.addEventListener("popstate", changed);
  window.addEventListener(NAVIGATED, changed);
  return () => {
    window.removeEventListener("popstate", changed);
    window.removeEventListener(NAVIGATED, changed);
  };
}

function snapshot(): string {
  const { pathname, search, hash } = window.location;
  return pathname + search + hash;
}

export function useLocation(): Location {
  const href = useSyncExternalStore(subscribe, snapshot);
  const at = href.indexOf("#");
  const path = at === -1 ? href : href.slice(0, at);
  return {
    pathname: path.split("?")[0] ?? "",
    path,
    tab: at === -1 ? "" : href.slice(at + 1),
  };
}

export function navigate(path: string, tab = "") {
  window.history.pushState(null, "", tab ? `${path}#${tab}` : path);
  window.dispatchEvent(new Event(NAVIGATED));
}
