// Hash routing on OPNsense's own page URLs: #/ui/cron, #/system_general.php.
// A tab inside one page (OPNsense uses #fragment) is written as "!tab".
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore, useTransition } from "react";

const HOME = "/ui/core/dashboard";

function current() {
  const hash = window.location.hash.replace(/^#/, "");
  let raw;
  try {
    raw = decodeURIComponent(hash);
  } catch {
    raw = hash; // a stray "%" in a bookmark: keep the text as typed
  }
  return raw || "/"; // the stock GUI's "/" is index.php (wizard notice or the dashboard)
}

// Paths the API server answers itself (a redirect), not pages of this app: a hash route to
// one of them (an old bookmark, a link written as #/...) becomes a real navigation.
const SERVER_PATHS = ["/firewall_rule_lookup.php"];

function serverPath(route) {
  const path = route.split(/[?!#]/)[0];
  return SERVER_PATHS.includes(path) ? route.split("!")[0] : null;
}

export function toRoute(url) {
  return url.replace("#", "!");
}

export function toMenuUrl(route) {
  return route.replace("!", "#");
}

export function useRoute() {
  const [route, setRoute] = useState(current);
  const [pending, startTransition] = useTransition();

  useEffect(() => {
    const onHash = () => {
      const server = serverPath(current());
      if (server) window.location.replace(server);
      else startTransition(() => setRoute(current()));
    };
    // First load: only a server path needs handling (the route state already holds the
    // current route, and pages may have trimmed their fragment with replaceState since).
    const server = serverPath(current());
    if (server) window.location.replace(server);
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  const navigate = useCallback((next) => {
    const target = toRoute(next);
    if (`#${target}` === window.location.hash) return;
    window.location.hash = target;
  }, []);

  return { route, navigate, pending };
}

/**
 * PHP's getUrlHash(key): the page fragment (written after "!" in our routes)
 * as "tab&key=value" or "key=value"; the decoded value when the key matches.
 */
export function urlHash(key = null) {
  const route = current();
  const at = route.indexOf("!");
  const hash = at === -1 ? "" : route.slice(at + 1);
  if (!hash) return undefined;
  const split = hash.indexOf("&");
  const action = split !== -1 ? hash.slice(split + 1) : hash;
  if (action) {
    const [prefix, raw] = action.includes("=") ? action.split("=") : [null, null];
    const phrase = raw ? raw.trim() : "";
    if (prefix === key || key === null) return phrase;
  }
  return "";
}

/**
 * The current route split like a stock-GUI URL: `path`, `query` (URLSearchParams of the
 * part after "?") and `fragment` (the page's own #fragment, written after "!" here).
 */
export function routeParts(route = current()) {
  const at = route.indexOf("!");
  const main = at === -1 ? route : route.slice(0, at);
  const fragment = at === -1 ? "" : route.slice(at + 1);
  const mark = main.indexOf("?");
  const path = mark === -1 ? main : main.slice(0, mark);
  return { route, path: path.length > 1 ? path.replace(/\/+$/, "") : path, query: new URLSearchParams(mark === -1 ? "" : main.slice(mark + 1)), fragment };
}

const onHashChange = (notify) => {
  window.addEventListener("hashchange", notify);
  return () => window.removeEventListener("hashchange", notify);
};

/** routeParts() that follows navigation (a legacy link opened while the page is shown). */
export function useRouteParts() {
  const route = useSyncExternalStore(onHashChange, current, () => HOME);
  return useMemo(() => routeParts(route), [route]);
}

/**
 * The tab a PHP page opens from its URL fragment: "#tab", "#tab&search=…" (getUrlHash) or
 * "#tab?key=value" (Kea and Dnsmasq split on [?&]); `fallback` when it names no tab in `ids`.
 */
export function urlTab(ids, fallback = ids[0]) {
  const name = routeParts().fragment.split(/[?&]/)[0];
  return ids.includes(name) ? name : fallback;
}

/**
 * The page fragment as it stands in the address bar, not URI-decoded: for query-string style
 * fragments (`#field=rid&operator=%3D&value=…`) that URLSearchParams decodes itself.
 */
export function rawFragment() {
  const hash = window.location.hash.replace(/^#/, "");
  const at = hash.indexOf("!");
  return at === -1 ? "" : hash.slice(at + 1);
}

/** The fragment's "?key=value&..." part (Kea/Dnsmasq "#reservations?hostname=…" presets). */
export function urlPreset() {
  const fragment = rawFragment();
  const at = fragment.indexOf("?");
  return at === -1 ? null : Object.fromEntries(new URLSearchParams(fragment.slice(at + 1)));
}

/** Go to a stock-GUI URL inside this app (as a PHP page's `window.location = ...`). */
export function go(url) {
  window.location.hash = toRoute(url);
}

/**
 * Leave a legacy edit URL (…_edit.php?id=3) for the list page once its dialog closes, the way
 * the PHP edit page's Save and Cancel return to the list. Does nothing when the route is not
 * one of `paths`.
 */
export function leaveLegacy(paths, to) {
  if ([].concat(paths).includes(routeParts().path)) go(to);
}

// Stock GUI URLs that are not menu pages but are reachable through links or bookmarks,
// and the page that answers them here.
const LEGACY_ALIASES = {
  "/system_advanced_firewall.php": "/ui/firewall/settings",
  "/firewall_scrub.php": "/ui/firewall/settings",
  "/firewall_scrub_edit.php": "/ui/firewall/settings",
  "/firewall_schedule_edit.php": "/firewall_schedule.php",
  "/interfaces_ppps_edit.php": "/interfaces_ppps.php",
  "/interfaces_wireless_edit.php": "/ui/interfaces/wireless",
  "/ui/cron/item/open": "/ui/cron",
  "/firewall_nat_out_edit.php": "/firewall_nat_out.php",
  // interfaces.php without a valid ?if= redirects to the assignments (interfaces.php GET).
  "/interfaces.php": "/ui/interfaces/assignment",
  // No "user portal" controller in the community edition: index.php redirects to the password page.
  "/ui/user_portal": "/system_usermanager_passwordmg.php",
};

/**
 * The page that answers a route, as the stock GUI would resolve the same URL:
 * trailing slashes are dropped, legacy aliases and bare section URLs map to their
 * page, a query string the page does not use is ignored, and a hash action
 * (#checkupdate, #search=…) belongs to its page or to the first tab of a tabbed page.
 * `known(url)` says whether a page answers url; `all` is every menu URL in order.
 */
export function resolvePage(raw, known, all) {
  if (known(raw)) return raw;
  const cut = (value, mark) => (value.includes(mark) ? value.slice(0, value.indexOf(mark)) : value);
  const fragment = raw.includes("#") ? raw.slice(raw.indexOf("#")) : "";
  let path = cut(cut(raw, "#"), "?");
  const query = cut(raw, "#").slice(path.length);
  path = path.length > 1 ? path.replace(/\/+$/, "") : path;
  // An MVC controller's index action is the page itself (/ui/firewall/alias/index[/<arg>]).
  const index = path.match(/^(\/ui\/[^/]+\/[^/]+)\/index(\/.*)?$/);
  if (index && !known(path) && known(index[1])) path = index[1];
  for (const [from, to] of Object.entries(LEGACY_ALIASES)) {
    if (path === from || (from === "/ui/cron/item/open" && path.startsWith(`${from}/`))) path = to;
  }
  // A tab selected with an action after it: "#reservations&search=…", "#hosts?host=…".
  const tabName = fragment.slice(1).split(/[?&]/)[0];
  const candidates = [`${path}${query}${fragment}`, `${path}${query}`, ...(tabName ? [`${path}#${tabName}`] : []), `${path}${fragment}`, path];
  for (const candidate of candidates) if (known(candidate)) return candidate;
  const tab = all.find((url) => url.startsWith(`${path}#`) && known(url));
  if (tab) return tab;
  // Anything else is not a page in the stock GUI either ("Page not found").
  return path;
}
