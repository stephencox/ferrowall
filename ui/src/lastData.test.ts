import { beforeEach, describe, expect, test } from "vitest";
import {
  begin,
  finish,
  forgetAll,
  isRead,
  KEPT_MAX,
  peek,
  READ_GETS,
  READ_POSTS,
} from "./lastData";
import readGets from "./readGets.json";
import readPosts from "./readPosts.json";

function keep(
  method: "GET" | "POST",
  url: string,
  body: unknown,
  value: unknown,
) {
  finish(begin(method, url, body), value);
}

beforeEach(forgetAll);

describe("lastData", () => {
  test("a read is kept and found by method, URL and body", () => {
    keep("POST", "/api/a/searchItem", { current: 1 }, { rows: [1] });
    expect(peek("POST", "/api/a/searchItem", { current: 1 })).toEqual({
      rows: [1],
    });
    expect(peek("POST", "/api/a/searchItem", { current: 2 })).toBeUndefined();
    expect(peek("POST", "/api/a/searchItem")).toBeUndefined();
    expect(peek("GET", "/api/a/searchItem", { current: 1 })).toBeUndefined();
    expect(peek("POST", "/api/b/searchItem", { current: 1 })).toBeUndefined();
  });

  test("a GET is a read that drops nothing, kept only if listed", () => {
    keep("POST", "/api/a/searchItem", { current: 1 }, { rows: [1] });
    keep("GET", "/ferrowall/translations", undefined, { Search: "Search" });
    expect(peek("GET", "/ferrowall/translations")).toBeUndefined();
    expect(peek("POST", "/api/a/searchItem", { current: 1 })).toEqual({
      rows: [1],
    });
  });

  test("a GET in READ_GETS is kept", () => {
    keep("GET", "/api/core/firmware/info", undefined, { package: [] });
    expect(peek("GET", "/api/core/firmware/info")).toEqual({ package: [] });
    keep("GET", "/api/diagnostics/firewall/stats?group_by=action", undefined, [
      { label: "pass", value: 1 },
    ]);
    expect(
      peek("GET", "/api/diagnostics/firewall/stats?group_by=action"),
    ).toEqual([{ label: "pass", value: 1 }]);
    // Each query is its own answer.
    expect(
      peek("GET", "/api/diagnostics/firewall/stats?group_by=dst"),
    ).toBeUndefined();
  });

  test("a GET not in READ_GETS is not kept", () => {
    keep("GET", "/api/core/firmware/status", undefined, { status: "none" });
    expect(peek("GET", "/api/core/firmware/status")).toBeUndefined();
    keep("GET", "/api/core/firmware/info/x", undefined, {});
    expect(peek("GET", "/api/core/firmware/info/x")).toBeUndefined();
  });

  test("the log's seed is kept; a poll is not, and leaves the seed", () => {
    const seed = "/api/diagnostics/firewall/log/?digest=&limit=10000";
    keep("GET", seed, undefined, [{ __digest__: "abc" }, { __digest__: "z" }]);
    expect(peek("GET", seed)).toEqual([
      { __digest__: "abc" },
      { __digest__: "z" },
    ]);
    const poll = "/api/diagnostics/firewall/log/?digest=abc&limit=";
    keep("GET", poll, undefined, [
      { __digest__: "new" },
      { __digest__: "abc" },
    ]);
    expect(peek("GET", poll)).toBeUndefined();
    expect(peek("GET", seed)).toEqual([
      { __digest__: "abc" },
      { __digest__: "z" },
    ]);
  });

  test("READ_GETS is the keys of readGets.json, exact paths", () => {
    expect([...READ_GETS]).toEqual(Object.keys(readGets));
    expect([...READ_GETS].sort()).toEqual([
      "/api/core/firmware/info",
      "/api/diagnostics/firewall/log",
      "/api/diagnostics/firewall/stats",
    ]);
  });

  test("a write drops a kept GET", () => {
    keep("GET", "/api/core/firmware/info", undefined, { package: [] });
    finish(begin("POST", "/api/core/firmware/lock/base", {}));
    expect(peek("GET", "/api/core/firmware/info")).toBeUndefined();
  });

  test("isRead", () => {
    expect(isRead("GET", "/api/x/y")).toBe(true);
    expect(isRead("POST", "/api/cron/settings/search_jobs")).toBe(true);
    expect(isRead("POST", "/api/firewall/alias/searchItem?x=1")).toBe(true);
    expect(isRead("POST", "/api/cron/settings/set")).toBe(false);
    expect(isRead("POST", "/api/cron/service/reconfigure")).toBe(false);
  });

  test("the read-only POSTs the pages send unasked are reads", () => {
    for (const url of [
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
      "/api/ntpd/service/status",
      "/api/firewall/alias/list_categories",
      "/api/ipsec/legacy_subsystem/status",
      "/api/monit/status/get/html",
      "/api/diagnostics/log/core/audit",
      "/api/diagnostics/log/ipsec/ipsec",
      "/api/diagnostics/interface/get_vip_status",
      "/api/diagnostics/interface/get_pfsync_nodes",
      "/api/diagnostics/firewall/query_pf_top",
      "/api/diagnostics/firewall/query_states",
      "/api/core/hasync_status/services/",
      "/api/firewall/alias_util/list/bogons",
      "/api/interfaces/overview/interfaces_info",
      "/api/wireguard/service/show",
      "/api/ids/settings/list_rulesets",
      "/api/ids/service/query_alerts",
      "/api/syslog/service/stats/",
      "/api/firewall/migration/count_rules",
      "/api/firewall/migration/count_outbound",
    ])
      expect([url, isRead("POST", url)]).toEqual([url, true]);
    // Each entry is covered above.
    expect(READ_POSTS).toHaveLength(28);
  });

  test("READ_POSTS is the keys of readPosts.json", () => {
    expect([...READ_POSTS]).toEqual(Object.keys(readPosts));
  });

  test("writes that look like them stay writes", () => {
    for (const url of [
      "/api/core/service/restart",
      "/api/firewall/alias/set",
      "/api/ipsec/service/restart",
      "/api/syslog/service/reconfigure",
      "/api/diagnostics/log/core/audit/clear",
      "/api/firewall/alias_util/add/bogons",
      "/api/firewall/alias_util/flush/bogons",
      "/api/ipsec/legacy_subsystem/apply_config",
      "/api/firewall/migration/flush",
      "/api/firewall/migration/flush_outbound",
      // Not checked upstream: no core controller answers it.
      "/api/proxy/service/status",
      "/api/diagnostics/log/core",
    ])
      expect([url, isRead("POST", url)]).toEqual([url, false]);
  });

  test("a search URL ending in a slash is a read too", () => {
    expect(isRead("POST", "/api/kea/leases4/search/")).toBe(true);
    expect(isRead("POST", "/api/core/tunables/search_item/")).toBe(true);
    expect(isRead("POST", "/api/dnsmasq/leases/search/?x=1")).toBe(true);
    expect(isRead("POST", "/api/core/menu/set_favorite/")).toBe(false);
    expect(isRead("POST", "/api/kea/leases4/del_lease/")).toBe(false);
  });

  const u = (i: number) => `/u/${i}/search`;

  test("at most 200 kept, oldest first", () => {
    for (let i = 0; i <= KEPT_MAX; i++) keep("POST", u(i), undefined, i);
    expect(peek("POST", u(0))).toBeUndefined();
    expect(peek("POST", u(1))).toBe(1);
    expect(peek("POST", u(KEPT_MAX))).toBe(KEPT_MAX);
  });

  test("an answer kept again counts as newest", () => {
    for (let i = 0; i < KEPT_MAX; i++) keep("POST", u(i), undefined, i);
    keep("POST", u(0), undefined, "again");
    keep("POST", u(KEPT_MAX), undefined, KEPT_MAX);
    expect(peek("POST", u(0))).toBe("again");
    expect(peek("POST", u(1))).toBeUndefined();
  });
});
