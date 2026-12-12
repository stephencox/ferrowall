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

/** Node's `process`, where vitest runs, as far as the test below uses it: the UI's types are
 * the browser's, which have none. */
interface Rejections {
  on(event: "unhandledRejection", listener: (reason: unknown) => void): void;
  off(event: "unhandledRejection", listener: (reason: unknown) => void): void;
}
const { process } = globalThis as typeof globalThis & { process: Rejections };

test("a failed boot request is handled, and still rejects for whoever waits on it", async () => {
  const unhandled: unknown[] = [];
  const note = (reason: unknown) => unhandled.push(reason);
  process.on("unhandledRejection", note);
  try {
    // A network that fails at once, before anything waits on the answers.
    vi.stubGlobal(
      "fetch",
      vi.fn(() => Promise.reject(new TypeError("Failed to fetch"))),
    );
    const boot = startBoot("/ui/cron", new Map());
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(unhandled).toEqual([]);
    await expect(boot.shell).rejects.toThrow("Failed to fetch");
    await expect(boot.menu).rejects.toThrow("Failed to fetch");
    await expect(boot.translations).rejects.toThrow("Failed to fetch");
  } finally {
    process.off("unhandledRejection", note);
  }
});
