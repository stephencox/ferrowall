import assert from "node:assert/strict";
import { test } from "node:test";
import { phoneProblems } from "../src/phone.js";

const clean = {
  url: "/ui/cron",
  scrollWidth: 390,
  innerWidth: 390,
  grids: [{ tables: 0, cards: 3, rows: 3 }],
  dialog: { phone: ["a", "b"], desktop: ["a", "b"] },
};

test("a clean page has no problems", () => {
  assert.deepEqual(phoneProblems(clean), []);
});

test("a page without grids or dialog has no problems", () => {
  assert.deepEqual(phoneProblems({ ...clean, grids: [], dialog: null }), []);
});

test("sideways scroll is reported", () => {
  assert.deepEqual(phoneProblems({ ...clean, scrollWidth: 391 }), [
    "sideways scroll",
  ]);
});

test("a grid drawn as a table is reported", () => {
  const grids = [{ tables: 1, cards: 0, rows: 0 }];
  assert.deepEqual(phoneProblems({ ...clean, grids }), [
    "grid drawn as a table",
  ]);
});

test("rows without cards are reported", () => {
  const grids = [{ tables: 0, cards: 0, rows: 4 }];
  assert.deepEqual(phoneProblems({ ...clean, grids }), ["rows without cards"]);
});

test("each field the phone dialog lacks is reported", () => {
  const dialog = { phone: ["a"], desktop: ["a", "b", "c"] };
  assert.deepEqual(phoneProblems({ ...clean, dialog }), [
    "dialog lacks b",
    "dialog lacks c",
  ]);
});

test("a screenshot is named for its page, width and scheme", async () => {
  const { shotName } = await import("../src/shots.js");
  assert.equal(
    shotName("/ui/firewall/rules", 390, "dark"),
    "ui-firewall-rules-390-dark.png",
  );
});
