import { test } from "node:test";
import assert from "node:assert/strict";
import { compareMenus } from "../src/menu.js";

const menu = [
  { path: ["System", "Settings", "Cron"], url: "/ui/cron" },
  { path: ["System", "Settings", "Tunables"], url: "/ui/core/tunables" },
  { path: ["Lobby", "Logout"], url: "/index.php?logout" },
];
const without = (index) => menu.filter((_, at) => at !== index);

test("identical menus have no differences", () => {
  assert.deepEqual(compareMenus(menu, structuredClone(menu)), []);
});

test("a missing entry is a difference", () => {
  assert.deepEqual(compareMenus(menu, without(1)), [
    "missing: System > Settings > Tunables (/ui/core/tunables)",
  ]);
  assert.deepEqual(compareMenus(without(1), menu), [
    "extra: System > Settings > Tunables (/ui/core/tunables)",
  ]);
});

test("a renamed entry is a difference", () => {
  const renamed = structuredClone(menu);
  renamed[0].path[2] = "Kron";
  assert.deepEqual(compareMenus(menu, renamed), [
    "renamed: System > Settings > Cron is System > Settings > Kron (/ui/cron)",
  ]);
});

test("a different url is a difference", () => {
  const moved = structuredClone(menu);
  moved[0].url = "/ui/cron/index";
  assert.deepEqual(compareMenus(menu, moved), [
    "different url: System > Settings > Cron: /ui/cron, ferrowall /ui/cron/index",
  ]);
});

test("order within a section matters", () => {
  const swapped = [menu[1], menu[0], menu[2]];
  assert.deepEqual(compareMenus(menu, swapped), [
    "order: System > Settings: Cron, Tunables; ferrowall Tunables, Cron",
  ]);
  const sections = [menu[2], menu[0], menu[1]];
  assert.deepEqual(compareMenus(menu, sections), [
    "order: (top): System, Lobby; ferrowall Lobby, System",
  ]);
});
