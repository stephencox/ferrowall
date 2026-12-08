import { expect, test } from "vitest";
import { widgets } from "./index";

test("the widgets drawn so far are registered by their module file", () => {
  expect(Object.keys(widgets).sort()).toEqual([
    "Announcements.js",
    "Disk.js",
    "Firewall.js",
    "Gateways.js",
    "InterfaceStatistics.js",
    "Interfaces.js",
    "Mbuf.js",
    "Memory.js",
    "Notes.js",
    "Picture.js",
    "Services.js",
    "Swap.js",
    "SystemInformation.js",
  ]);
});
