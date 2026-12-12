import { beforeEach, describe, expect, test } from "vitest";
import { begin, finish, forgetAll, isRead, KEPT_MAX, peek } from "./lastData";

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

  test("isRead", () => {
    expect(isRead("GET", "/api/x/y")).toBe(true);
    expect(isRead("POST", "/api/cron/settings/search_jobs")).toBe(true);
    expect(isRead("POST", "/api/firewall/alias/searchItem?x=1")).toBe(true);
    expect(isRead("POST", "/api/cron/settings/set")).toBe(false);
    expect(isRead("POST", "/api/cron/service/reconfigure")).toBe(false);
  });

  test("at most 200 kept, oldest first", () => {
    for (let i = 0; i <= KEPT_MAX; i++) keep("GET", `/u/${i}`, undefined, i);
    expect(peek("GET", "/u/0")).toBeUndefined();
    expect(peek("GET", "/u/1")).toBe(1);
    expect(peek("GET", `/u/${KEPT_MAX}`)).toBe(KEPT_MAX);
  });

  test("an answer kept again counts as newest", () => {
    for (let i = 0; i < KEPT_MAX; i++) keep("GET", `/u/${i}`, undefined, i);
    keep("GET", "/u/0", undefined, "again");
    keep("GET", `/u/${KEPT_MAX}`, undefined, KEPT_MAX);
    expect(peek("GET", "/u/0")).toBe("again");
    expect(peek("GET", "/u/1")).toBeUndefined();
  });
});
