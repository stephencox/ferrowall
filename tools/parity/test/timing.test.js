import assert from "node:assert/strict";
import { test } from "node:test";
import { LAYOUT_TARGET, REVISIT_TARGET, summarize } from "../src/timing.js";

const sample = (url, layout, data, revisit) => ({
  url,
  layout,
  data,
  revisit,
});

test("the targets are the spec's", () => {
  assert.equal(LAYOUT_TARGET, 200);
  assert.equal(REVISIT_TARGET, 100);
});

test("medians and nearest-rank p95 over ten samples", () => {
  const samples = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100].map((n) =>
    sample(`/ui/p${n}`, n, n * 2, null),
  );
  const result = summarize(samples);
  assert.equal(result.pages, 10);
  // Median of an even count is the mean of the middle two.
  assert.deepEqual(result.layout, { median: 55, p95: 100 });
  assert.deepEqual(result.data, { median: 110, p95: 200 });
});

test("p95 is nearest-rank: the value at ceil(0.95 n)", () => {
  const samples = Array.from({ length: 20 }, (_, i) =>
    sample(`/ui/p${i}`, i + 1, null, null),
  );
  assert.equal(summarize(samples).layout.p95, 19);
});

test("nulls are ignored", () => {
  const result = summarize([
    sample("/ui/a", 100, null, 50),
    sample("/ui/b", 300, 900, null),
    sample("/ui/c", null, 100, 70),
  ]);
  assert.equal(result.pages, 3);
  assert.deepEqual(result.layout, { median: 200, p95: 300 });
  assert.deepEqual(result.data, { median: 500, p95: 900 });
  assert.deepEqual(result.revisit, { median: 60, p95: 70, count: 2 });
});

test("no values at all gives nulls and a zero count", () => {
  const result = summarize([sample("/ui/a", null, null, null)]);
  assert.deepEqual(result.layout, { median: null, p95: null });
  assert.deepEqual(result.revisit, { median: null, p95: null, count: 0 });
  assert.deepEqual(result.over, []);
});

test("over lists exactly the samples past a target", () => {
  const result = summarize([
    sample("/ui/a", 200, null, 100),
    sample("/ui/b", 201, null, 101),
    sample("/ui/c", 500, null, 40),
    sample("/ui/d", 10, null, 250),
  ]);
  assert.deepEqual(result.over, [
    { url: "/ui/b", what: "layout", ms: 201 },
    { url: "/ui/b", what: "revisit", ms: 101 },
    { url: "/ui/c", what: "layout", ms: 500 },
    { url: "/ui/d", what: "revisit", ms: 250 },
  ]);
});
