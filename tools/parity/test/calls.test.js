import assert from "node:assert/strict";
import { test } from "node:test";
import { summarizeCalls } from "../src/calls.js";

test("one endpoint: query dropped, median, max and pages", () => {
  const out = summarizeCalls([
    { page: "/a", method: "GET", path: "/api/x/get?y=1", ms: 400 },
    { page: "/b", method: "GET", path: "/api/x/get?y=2", ms: 200 },
  ]);
  assert.deepEqual(out, [
    {
      path: "/api/x/get",
      method: "GET",
      count: 2,
      median: 300,
      max: 400,
      pages: ["/a", "/b"],
    },
  ]);
});

test("a UUID or a number after the last slash groups under *", () => {
  const out = summarizeCalls([
    {
      page: "/a",
      method: "GET",
      path: "/api/x/item/0b1c2d3e-0000-4abc-8def-0123456789ab",
      ms: 10,
    },
    { page: "/a", method: "GET", path: "/api/x/item/17", ms: 30 },
  ]);
  assert.equal(out.length, 1);
  assert.equal(out[0].path, "/api/x/item/*");
  assert.equal(out[0].count, 2);
});

test("the slowest median comes first, pages are unique in first-seen order", () => {
  const out = summarizeCalls([
    { page: "/a", method: "GET", path: "/api/fast", ms: 5 },
    { page: "/b", method: "POST", path: "/api/slow", ms: 900 },
    { page: "/a", method: "POST", path: "/api/slow", ms: 700 },
    { page: "/b", method: "POST", path: "/api/slow", ms: 800 },
  ]);
  assert.deepEqual(
    out.map((entry) => entry.path),
    ["/api/slow", "/api/fast"],
  );
  assert.deepEqual(out[0].pages, ["/b", "/a"]);
  assert.equal(out[0].median, 800);
});
