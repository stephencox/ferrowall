import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";

// Nothing a set asks may reach out from the box: the Announcements widget's feed has configd
// fetch opnsense.org's news (`firmware feed`).
const OUTWARD = ["/api/core/dashboard/product_info_feed"];

test("no set asks for what reaches out", () => {
  const dir = new URL("../sets/", import.meta.url);
  for (const name of readdirSync(dir).filter((file) =>
    file.endsWith(".json"),
  )) {
    const calls = JSON.parse(readFileSync(new URL(name, dir), "utf8"));
    for (const call of calls) {
      const path = String(call[1])
        .split("?")[0]
        .replace(/\/$/, "")
        .toLowerCase();
      assert.ok(!OUTWARD.includes(path), `${name}: ${call[1]}`);
    }
  }
});
