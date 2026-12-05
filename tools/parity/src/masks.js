// Everything the comparison deliberately ignores or waits for, in one place. An entry here
// needs a reason: a value that differs between two loads of the same stock page, or a page
// that takes longer than the default to settle.

/** Extra time (ms) a page needs after it loads before its signature is read. */
export const DEFAULT_WAIT_MS = 3000;
export const WAIT_MS = {
  // The dashboard's widgets fill in over several polls.
  "/ui/core/dashboard": 15000,
  // The traffic graph and the RRD list read slow backends.
  "/ui/diagnostics/traffic": 8000,
  "/ui/diagnostics/systemhealth": 8000,
  // The CARP status is read from ifconfig over configd.
  "/ui/diagnostics/interface/vip": 8000,
  // The update check asks the package mirror.
  "/ui/core/firmware#checkupdate": 12000,
};

/**
 * Field values a page fills while it is open, per page, matched against the normalised value.
 * The update check's log carries the time and the mirror's answer, so only its start counts.
 */
export const LIVE_FIELD_VALUES = {
  "/ui/core/firmware#checkupdate": [
    /^\*\*\*got request to check for updates\*\*\*.*/s,
  ],
};

/**
 * Pages that start backend work: the next GUI's page is opened only once this API answers
 * that the work is done, so it doesn't find the other GUI's run still going.
 */
export const BACKEND_IDLE = {
  "/ui/core/firmware#checkupdate": {
    path: "/api/core/firmware/running",
    busy: (answer) => answer.status === "busy",
  },
};

/** Key material both GUIs generate afresh on every load (WireGuard key pairs). */
export const GENERATED_KEY = /[a-z0-9+/]{43}=/g;

/** API calls each GUI's own page frame makes, whatever page is shown. */
export const SHELL_API = {
  php: ["/api/core/menu/search/", "/api/core/system/status"],
  rust: [
    "/api/interfaces/legacy_interface/menu",
    "/api/firewall/nat_out/menu",
    "/api/core/system/general",
    "/api/core/system/status",
  ],
};

/** Option labels that stand for "nothing chosen" in either GUI. */
export const PLACEHOLDER_OPTIONS = new Set([
  "",
  "nothing selected",
  "add…",
  "none",
  "all",
]);

/**
 * Text that each GUI's grid draws its own way, as it reads once numbers are replaced by "#".
 * A grid's rows are compared by rowsOn/rowsOff and its API calls instead.
 */
export const TEXT_FURNITURE = [/^showing # to # of # entries$/];

/**
 * API answers that differ between two reads of the stock API itself. `values` lists paths
 * whose values are generated afresh on every read; `shape` marks live answers (counters,
 * process and state lists) that are compared by their keys and nesting only; `kind` names
 * the field a live list's entries differ in shape by (each entry is held to the stock
 * entries of its own kind).
 */
/** The alias table counters AliasField fills in from `filter diag table_size`. */
const ALIAS_COUNTERS = [
  "current_items",
  "last_updated",
  "eval_nomatch",
  "eval_match",
  "in_block_p",
  "in_block_b",
  "in_pass_p",
  "in_pass_b",
  "out_block_p",
  "out_block_b",
  "out_pass_p",
  "out_pass_b",
];

export const API_LIVE = {
  // A fresh random DUID is offered when none is stored.
  "/api/interfaces/settings/get": { values: [".duids.uuid", ".duids.en"] },
  "/api/firewall/filter_util/rule_stats": { shape: true },
  "/api/diagnostics/system/system_resources": { shape: true },
  "/api/diagnostics/system/memory": { shape: true },
  "/api/diagnostics/traffic/interface": { shape: true },
  "/api/diagnostics/activity/get_activity": { shape: true },
  "/api/diagnostics/interface/get_interface_statistics": { shape: true },
  "/api/diagnostics/firewall/query_states": { shape: true },
  "/api/diagnostics/firewall/pf_statistics/info": { shape: true },
  // pf's interface counters, and each rule's evaluations and last active time.
  "/api/diagnostics/firewall/pf_statistics/interfaces": { shape: true },
  "/api/diagnostics/firewall/pf_statistics/rules": { shape: true },
  // The firewall log grows with the comparison's own connections.
  "/api/diagnostics/firewall/log": { shape: true, kind: "protoname" },
  "/api/diagnostics/firewall/stats": { shape: true },
  // The interfaces' counters move, and iftop sees whichever hosts talked in its 2 s.
  "/api/diagnostics/traffic/interface": { shape: true },
  "/api/diagnostics/traffic/top/lan": { shape: true },
  "/api/diagnostics/log/core/firewall": { shape: true },
  "/api/diagnostics/log/core/filter": { shape: true },
  "/api/unbound/diagnostics/stats": { shape: true },
  // Unbound's cache and infrastructure entries count their TTLs down; the statistics
  // database gains the box's own queries.
  "/api/unbound/diagnostics/dumpcache": { shape: true },
  "/api/unbound/diagnostics/dumpinfra": { shape: true },
  "/api/unbound/overview/rolling/24": { shape: true },
  "/api/unbound/overview/rolling/1": { shape: true },
  "/api/unbound/overview/rolling/12/1": { shape: true },
  // The top domains are keyed by domain, in order of their counts.
  "/api/unbound/overview/totals/10": {
    shape: true,
    maps: ["top", "top_blocked"],
  },
  // A blocked query names its policy's uuid, a passed one none.
  "/api/unbound/overview/search_queries": { shape: true, kind: "action" },
  "/api/syslog/service/stats/": { shape: true },
  "/api/diagnostics/system/system_time": { shape: true },
  "/api/diagnostics/system/system_disk": { shape: true },
  "/api/diagnostics/system/system_mbuf": { shape: true },
  // Each route's use counter moves.
  "/api/diagnostics/interface/get_routes/": { shape: true },
  // A new random seed on every call.
  "/api/auth/user/new_otp_seed": { shape: true },
  // A new key pair on every call.
  "/api/wireguard/server/key_pair": { shape: true },
  // IPsec's generated key pairs: new keys on every call.
  "/api/ipsec/key_pairs/gen_key_pair/rsa/1024": { shape: true },
  "/api/ipsec/key_pairs/gen_key_pair/ecdsa/0521": { shape: true },
  // A fresh WireGuard key pair or PSK on every call.
  "/api/wireguard/server/key_pair": { shape: true },
  "/api/wireguard/client/psk": { shape: true },
  // Handshakes and byte counters move with the tunnels' keepalives.
  "/api/wireguard/service/show": {
    keys: [
      "latest-handshake",
      "latest-handshake-age",
      "latest-handshake-epoch",
      "transfer-rx",
      "transfer-tx",
    ],
  },
  // setkey prints its own pid and the SAs' current times anew on every call.
  "/api/ipsec/sad/search": {
    keys: ["pid", "addtime_current", "addtime_diff", "sadb_seq"],
  },
  "/api/ipsec/spd/search": { keys: ["pid"] },
  // A new connection's uuid, made on every call (a copy's too).
  "/api/ipsec/connections/get_connection": { values: [".connection.uuid"] },
  "/api/ipsec/connections/get_connection/55fc29b4-0d41-4a23-baf4-8effcec5ca38":
    {
      values: [".connection.uuid"],
    },
  // Each table's size and counters move with every packet pf checks against it.
  "/api/firewall/alias/search_item": { keys: ALIAS_COUNTERS },
  // A loaded table's entries count what pf matched against them.
  "/api/firewall/alias_util/list/lab_hosts": { keys: ALIAS_COUNTERS },
  "/api/firewall/alias/export": { keys: ALIAS_COUNTERS },
  "/api/firewall/alias/get": { keys: ALIAS_COUNTERS },
  "/api/firewall/alias/get_table_size": {
    keys: [...ALIAS_COUNTERS, "count", "updated"],
  },
  // The pipes' and queues' packet and byte counters, their rules' last access, and their
  // live flows.
  "/api/trafficshaper/service/statistics": {
    keys: ["pkts", "bytes", "accessed", "accessed_epoch", "flows"],
    lists: ["flows"],
  },
  // Inspect merges each rule's pf counters.
  "/api/firewall/filter/search_rule": {
    keys: ["pf_rules", "evaluations", "packets", "bytes", "states"],
  },
  // The state table's size moves with every connection.
  "/api/diagnostics/firewall/pf_states": { keys: ["current"] },
  // An OpenVPN session's byte counters move with its keepalives.
  "/api/openvpn/service/search_sessions": {
    keys: ["bytes_sent", "bytes_received"],
  },
  // The OpenVPN log grows with each session's renegotiation and keepalive.
  "/api/diagnostics/log/core/openvpn": { shape: true },
};
