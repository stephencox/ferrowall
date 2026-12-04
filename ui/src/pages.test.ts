import { expect, test } from "vitest";
import { pageFor, pages } from "./pages";

test("a page with a trailing parameter is also served without one", () => {
  // Cron/ItemController's openAction($uuid = null): `/ui/cron/item/open/` is the jobs page.
  const cron = pages.get("/ui/cron");
  expect(pageFor("/ui/cron/item/open/")).toBe(cron);
  expect(pageFor("/ui/cron/item/open")).toBe(cron);
  expect(pageFor("/ui/cron/item/open/<uuid>")).toBe(cron);
});

test("an unknown path has no page", () => {
  expect(pageFor("/ui/cron/item")).toBeUndefined();
  expect(pageFor("/ui/cron/item/openx")).toBeUndefined();
});
