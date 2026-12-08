import { test } from "node:test";
import assert from "node:assert/strict";
import { selectPages } from "../src/select.js";

const PAGES = ["/a", "/b", "/c#checkupdate"];

test("with neither list every page runs, and the linked files are compared", () => {
  assert.deepEqual(selectPages(PAGES, [], []), {
    pages: [
      { key: "0", url: "/a" },
      { key: "1", url: "/b" },
      { key: "2", url: "/c#checkupdate" },
    ],
    files: true,
  });
});

test("--except leaves its pages out and still compares the linked files", () => {
  assert.deepEqual(selectPages(PAGES, [], ["/c#checkupdate"]), {
    pages: [
      { key: "0", url: "/a" },
      { key: "1", url: "/b" },
    ],
    files: true,
  });
});

test("--only runs its pages, keyed as in pages.json, without the linked files", () => {
  assert.deepEqual(selectPages(PAGES, ["/b"], []), {
    pages: [{ key: "1", url: "/b" }],
    files: false,
  });
});
