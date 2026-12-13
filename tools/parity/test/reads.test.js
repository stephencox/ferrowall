import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { guardReads, isReadRequest, readPostPaths } from "../src/reads.js";

test("a read is a GET, a search or a listed POST", () => {
  assert.equal(isReadRequest("GET", "/api/x/y"), true);
  assert.equal(isReadRequest("HEAD", "/api/x/y"), true);
  assert.equal(isReadRequest("POST", "/api/firewall/alias/search_item"), true);
  assert.equal(
    isReadRequest("POST", "/api/firewall/alias/searchItem?x=1"),
    true,
  );
  assert.equal(isReadRequest("POST", "/api/ipsec/service/status"), true);
  assert.equal(isReadRequest("POST", "/api/diagnostics/log/core/system"), true);
  assert.equal(isReadRequest("POST", "/api/firewall/alias/set_item/1"), false);
  assert.equal(isReadRequest("POST", "/api/core/service/restart/x"), false);
  assert.equal(isReadRequest("POST", "/system_general.php"), false);
  assert.equal(isReadRequest("POST", "/system_general.php?x=1"), false);
  assert.equal(isReadRequest("DELETE", "/api/x/y"), false);
});

test("the tool and the UI read the same list", () => {
  const file = new URL("../../../ui/src/readPosts.json", import.meta.url);
  const keys = Object.keys(JSON.parse(readFileSync(file, "utf8")));
  assert.deepEqual(readPostPaths, keys);
  assert.ok(keys.length > 20);
});

function stubPage() {
  const handlers = [];
  return {
    handlers,
    route: async (pattern, handler) => handlers.push({ pattern, handler }),
  };
}

const fakeRoute = (method, url) => {
  const calls = [];
  return {
    calls,
    request: () => ({ method: () => method, url: () => url }),
    abort: async (reason) => calls.push(["abort", reason]),
    continue: async () => calls.push(["continue"]),
  };
};

test("the guard aborts a write and lists it, and continues a read", async () => {
  const page = stubPage();
  const guard = guardReads(page);
  assert.deepEqual(guard.blocked, []);
  const [{ handler }] = page.handlers;
  const post = fakeRoute("POST", "https://gw/api/core/service/restart/x?a=1");
  await handler(post);
  assert.deepEqual(post.calls, [["abort", "blockedbyclient"]]);
  assert.deepEqual(guard.blocked, ["POST /api/core/service/restart/x"]);
  const get = fakeRoute("GET", "https://gw/api/core/menu/search");
  await handler(get);
  assert.deepEqual(get.calls, [["continue"]]);
  assert.equal(guard.blocked.length, 1);
});
