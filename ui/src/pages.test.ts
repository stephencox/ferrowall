import { render, screen } from "@testing-library/react";
import { createElement, Suspense } from "react";
import { expect, test, vi } from "vitest";
import {
  type Page,
  type Pages,
  page,
  pageFor,
  pages,
  preloadPage,
} from "./pages";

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

function View({ tab }: { tab: string }) {
  return createElement("p", null, `view, tab ${tab}`);
}

test("preload starts the page's import once", async () => {
  const load = vi.fn(() => Promise.resolve<Page>(View));
  const registry: Pages = new Map([["/ui/view", page(load)]]);
  const found = pageFor("/ui/view", registry);
  if (!found?.preload) throw new Error("no preloadable page");
  const first = found.preload();
  expect(found.preload()).toBe(first);
  await first;
  expect(load).toHaveBeenCalledTimes(1);
  render(
    createElement(
      Suspense,
      { fallback: null },
      createElement(found, { tab: "status" }),
    ),
  );
  expect(await screen.findByText("view, tab status")).toBeInTheDocument();
  expect(load).toHaveBeenCalledTimes(1);
});

test("preload never throws, even when the import fails", async () => {
  const failing = page(() => Promise.reject(new Error("no chunk")));
  await expect(failing.preload()).resolves.toBeUndefined();
});

test("preloadPage ignores an unknown path", () => {
  const load = vi.fn(() => Promise.resolve<Page>(View));
  const registry: Pages = new Map([["/ui/view", page(load)]]);
  expect(() => preloadPage("/ui/elsewhere", registry)).not.toThrow();
  expect(load).not.toHaveBeenCalled();
  preloadPage("/ui/view/", registry);
  expect(load).toHaveBeenCalledTimes(1);
});
