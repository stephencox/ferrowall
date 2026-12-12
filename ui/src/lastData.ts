// The last answer of every POST read (a search, or one of `READ_POSTS`), for the session, so
// a list can show its last data at once while it asks again. A GET is a read too, so it
// empties nothing, but its answer is never kept: nothing peeks at one, and GETs carry the
// translations catalogue, config diffs and generated keys and OTP seeds, which have no
// business sitting in memory. Every write empties the store (`begin`, then again in
// `finish`), and a read answered after a write was sent is not kept: it may be older than
// the write.
//
// Callers must not mutate what `peek` returns: the same object is handed out each time.

type Method = "GET" | "POST";

/** At most this many answers are kept, the oldest dropped first. */
export const KEPT_MAX = 200;

const kept = new Map<string, unknown>();
let generation = 0;

function keyOf(method: Method, url: string, body?: unknown): string {
  return `${method} ${url} ${JSON.stringify(body ?? null)}`;
}

/**
 * The POSTs that only read, besides the searches: those a page sends without being asked
 * (on load or on a poll), each checked in OPNsense's controller. Exact paths, where `*` is
 * one segment of any name. A read left off costs only kept data; a write put on would let a
 * list show what it was before a save, so nothing goes on unchecked.
 */
export const READ_POSTS: readonly string[] = [
  // ApiMutableServiceControllerBase::statusAction (none of these overrides it): configd
  // `<service> status` and the model's enabled flag.
  "/api/captiveportal/service/status",
  "/api/dnsmasq/service/status",
  "/api/hostdiscovery/service/status",
  "/api/ids/service/status",
  "/api/ipsec/service/status",
  "/api/kea/service/status",
  "/api/monit/service/status",
  "/api/radvd/service/status",
  "/api/syslog/service/status",
  "/api/unbound/service/status",
  // Ntpd ServiceController::statusAction: configd `ntpd status` (ntpd_status.php).
  "/api/ntpd/service/status",
  // Firewall AliasController::listCategoriesAction: reads the alias and category models.
  "/api/firewall/alias/list_categories",
  // IPsec LegacySubsystemController::statusAction: the config's enable flag, a dirty file.
  "/api/ipsec/legacy_subsystem/status",
  // Monit StatusController::getAction: configd `monit fetch` (status.php, curl to monit).
  "/api/monit/status/get/html",
  // Diagnostics LogController::__call, a POST with no action: configd `system diag log`
  // (queryLog.py). With an action (`…/clear`) it is a write, and longer than this.
  "/api/diagnostics/log/*/*",
  // Diagnostics InterfaceController::getVipStatusAction: the VIP model and configd
  // `interface list ifconfig`.
  "/api/diagnostics/interface/get_vip_status",
  // InterfaceController::getPfsyncNodesAction: configd `filter list pfsync` (pfctl -s).
  "/api/diagnostics/interface/get_pfsync_nodes",
  // Diagnostics FirewallController::queryPfTopAction: configd `filter diag top` (pftop.py).
  "/api/diagnostics/firewall/query_pf_top",
  // FirewallController::queryStatesAction: configd `filter list states` (list_states.py).
  "/api/diagnostics/firewall/query_states",
  // Core HasyncStatusController::servicesAction: configd `system ha services_cached`
  // (ha_xmlrpc_exec.php services: the peer's list_services).
  "/api/core/hasync_status/services",
  // Firewall AliasUtilController::listAction: configd `filter list table` (pfctl -T show).
  "/api/firewall/alias_util/list/*",
  // Interfaces OverviewController::interfacesInfoAction: configd interface listings.
  "/api/interfaces/overview/interfaces_info",
  // Wireguard ServiceController::showAction: configd `wireguard show` (wg show all dump).
  "/api/wireguard/service/show",
  // IDS SettingsController::listRulesetsAction: configd `ids list installablerulesets`.
  "/api/ids/settings/list_rulesets",
  // IDS ServiceController::queryAlertsAction: configd `ids query alerts` (queryAlertLog.py).
  "/api/ids/service/query_alerts",
  // Syslog ServiceController::statsAction: configd `syslog stats` (syslog-ng-ctl stats).
  "/api/syslog/service/stats",
  // Firewall MigrationController::countRulesAction, countOutboundAction: the count of
  // configd `filter list legacy_rules` and `filter list legacy_outbound_nat`
  // (list_legacy_rules.php, list_legacy_outbound_nat.php read the config and save nothing).
  "/api/firewall/migration/count_rules",
  "/api/firewall/migration/count_outbound",
];

/** Whether `path` is `pattern`, segment by segment, `*` matching any one segment. */
function matches(pattern: string, path: string): boolean {
  const want = pattern.split("/");
  const have = path.split("/");
  return (
    want.length === have.length &&
    want.every((part, at) => part === "*" || part === have[at])
  );
}

/** A GET, a POST to a search endpoint (`search_jobs`, `searchItem`, `search_item/`), or one
 * of `READ_POSTS`. */
export function isRead(method: Method, url: string): boolean {
  if (method === "GET") return true;
  // Past a trailing slash: most grids' URLs end in one.
  const path = (url.split("?")[0] ?? "").replace(/\/+$/, "");
  if ((path.split("/").pop() ?? "").startsWith("search")) return true;
  return READ_POSTS.some((pattern) => matches(pattern, path));
}

/** The last kept answer for exactly this method, URL and body. */
export function peek<T>(
  method: Method,
  url: string,
  body?: unknown,
): T | undefined {
  return kept.get(keyOf(method, url, body)) as T | undefined;
}

export function forgetAll(): void {
  kept.clear();
}

/** A call under way: what `begin` gives and `finish` takes. */
export interface Started {
  readonly key: string;
  readonly read: boolean;
  /** A POST read, whose answer is kept; a GET's never is. */
  readonly keep: boolean;
  readonly generation: number;
}

/** Note that a call is sent. A write empties the store now; `forceWrite` makes any call one. */
export function begin(
  method: Method,
  url: string,
  body?: unknown,
  forceWrite = false,
): Started {
  const read = !forceWrite && isRead(method, url);
  if (!read) {
    generation += 1;
    forgetAll();
  }
  return {
    key: keyOf(method, url, body),
    read,
    keep: read && method === "POST",
    generation,
  };
}

/**
 * Note that a call ended. A write empties the store again and counts as a new generation,
 * however it ended: call this for it on every path that ends (a sign-in never settles, so
 * it does not run there, which is harmless: the page navigates to the login screen). A read
 * passes its answer only when it was ok, and a POST read's is kept only if no write was sent
 * or ended since `begin`: such a read may have been served before the write took effect. A
 * GET's answer is never kept.
 */
export function finish(started: Started, answer?: unknown): void {
  if (!started.read) {
    generation += 1;
    forgetAll();
    return;
  }
  if (
    !started.keep ||
    answer === undefined ||
    started.generation !== generation
  )
    return;
  kept.delete(started.key);
  kept.set(started.key, answer);
  if (kept.size > KEPT_MAX) {
    const oldest = kept.keys().next();
    if (!oldest.done) kept.delete(oldest.value);
  }
}
