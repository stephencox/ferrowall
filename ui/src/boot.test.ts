import { expect, test, vi } from "vitest";
import { startBoot } from "./boot";
import { type Page, type Pages, page } from "./pages";

test("the shell, menu, translations and the page's code start together", () => {
  const asked: string[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn((url: string) => {
      asked.push(url);
      return new Promise<Response>(() => {});
    }),
  );
  const load = vi.fn(() => new Promise<Page>(() => {}));
  const registry: Pages = new Map([["/ui/core/firmware", page(load)]]);
  const settled: string[] = [];
  const boot = startBoot("/ui/core/firmware", registry);
  const watch = (name: string, promise: Promise<unknown>) => {
    promise.then(
      () => settled.push(name),
      () => settled.push(name),
    );
  };
  watch("shell", boot.shell);
  watch("menu", boot.menu);
  watch("translations", boot.translations);
  expect(asked.sort()).toEqual([
    "/ferrowall/menu",
    "/ferrowall/shell",
    "/ferrowall/translations",
  ]);
  expect(load).toHaveBeenCalledTimes(1);
  expect(settled).toEqual([]);
});

test("a path with no page of its own loads no page code", () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(() => new Promise<Response>(() => {})),
  );
  const load = vi.fn(() => new Promise<Page>(() => {}));
  const registry: Pages = new Map([["/ui/core/firmware", page(load)]]);
  startBoot("/ui/cron", registry);
  expect(load).not.toHaveBeenCalled();
});
