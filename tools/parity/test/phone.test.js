import assert from "node:assert/strict";
import { test } from "node:test";
import { isSpaUrl, phoneProblems, stableIds } from "../src/phone.js";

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

test("a failed dialog step is reported beside the measured findings", () => {
  assert.deepEqual(
    phoneProblems({
      ...clean,
      scrollWidth: 400,
      dialogError: "phone: timeout",
    }),
    ["sideways scroll", "dialog check failed: phone: timeout"],
  );
});

test("rows with no edit command are reported as not checked", () => {
  assert.deepEqual(phoneProblems({ ...clean, dialogUnchecked: true }), [
    "dialog not checked",
  ]);
});

test("useId ids are left out of a dialog's fields", () => {
  assert.deepEqual(stableIds([":r5:", "name", "", ":r1:", "x"]), ["name", "x"]);
});

test("only /ui/ routes are ferrowall pages", () => {
  assert.equal(isSpaUrl("/ui/cron"), true);
  assert.equal(isSpaUrl("/ui"), true);
  assert.equal(isSpaUrl("/system_general.php"), false);
  assert.equal(isSpaUrl("http://h:1/index.php?x=/ui/"), false);
  assert.equal(isSpaUrl("/uix/a"), false);
});
