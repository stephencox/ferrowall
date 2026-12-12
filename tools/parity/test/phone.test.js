import assert from "node:assert/strict";
import { test } from "node:test";
import {
  firstEditable,
  isSpaUrl,
  phoneNotes,
  phoneProblems,
  quiet,
  stableIds,
} from "../src/phone.js";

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

test("rows with no edit command are a note, not a problem", () => {
  const unchecked = { ...clean, dialog: null, dialogUnchecked: true };
  assert.deepEqual(phoneProblems(unchecked), []);
  assert.deepEqual(phoneNotes(unchecked), ["dialog not checked"]);
});

test("a checked page has no notes", () => {
  assert.deepEqual(phoneNotes(clean), []);
});

test("a collapsed group's header stands for its rows' cards", () => {
  const grids = [{ tables: 0, cards: 0, groups: 1, rows: 4 }];
  assert.deepEqual(phoneProblems({ ...clean, grids }), []);
});

test("rows with neither cards nor group headers are reported", () => {
  const grids = [{ tables: 0, cards: 0, groups: 0, rows: 4 }];
  assert.deepEqual(phoneProblems({ ...clean, grids }), ["rows without cards"]);
});

test("the edit dialog is opened from the first visible grid with a visible edit", () => {
  assert.equal(
    firstEditable([
      { visible: false, edit: true },
      { visible: true, edit: false },
      { visible: true, edit: true },
    ]),
    2,
  );
});

test("a page whose editable grids are all hidden has none to open", () => {
  assert.equal(
    firstEditable([
      { visible: false, edit: true },
      { visible: true, edit: false },
    ]),
    -1,
  );
});

test("a page that never goes quiet is still measured", async () => {
  const polling = {
    waitForLoadState: () =>
      Promise.reject(
        new Error("page.waitForLoadState: Timeout 15000ms exceeded."),
      ),
  };
  await quiet(polling);
});

test("an error other than a timeout still fails the page", async () => {
  const closed = {
    waitForLoadState: () =>
      Promise.reject(
        new Error("Target page, context or browser has been closed"),
      ),
  };
  await assert.rejects(quiet(closed), /closed/);
});

test("useId ids are left out of a dialog's fields", () => {
  assert.deepEqual(stableIds([":r5:", "name", "", ":r1:", "x"]), ["name", "x"]);
});

test("React 19's useId ids are left out too", () => {
  assert.deepEqual(stableIds(["_r_1r_", "name", "_r_q_", "_r_", "_rx_1_"]), [
    "name",
    "_r_",
    "_rx_1_",
  ]);
});

test("only /ui/ routes are ferrowall pages", () => {
  assert.equal(isSpaUrl("/ui/cron"), true);
  assert.equal(isSpaUrl("/ui"), true);
  assert.equal(isSpaUrl("/system_general.php"), false);
  assert.equal(isSpaUrl("http://h:1/index.php?x=/ui/"), false);
  assert.equal(isSpaUrl("/uix/a"), false);
});
