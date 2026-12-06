import { expect, test } from "vitest";
import { widgets } from "./index";

test("part 1's widgets are registered by their module file", () => {
  expect(Object.keys(widgets).sort()).toEqual([
    "Disk.js",
    "Mbuf.js",
    "Memory.js",
    "Notes.js",
    "Picture.js",
    "Swap.js",
    "SystemInformation.js",
  ]);
});
