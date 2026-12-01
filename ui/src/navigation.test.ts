import { act, renderHook } from "@testing-library/react";
import { lazy } from "react";
import { describe, expect, test } from "vitest";
import { destination, navigate, useLocation } from "./navigation";
import type { Page } from "./pages";
import type { ShellFacts } from "./shell/types";

const shell: ShellFacts = {
  user: "root",
  hostname: "labgate.internal",
  language: "en_US",
  php_gui: { protocol: "https", port: "4443" },
  product_version: "26.7",
};

const page = lazy(() => Promise.resolve({ default: (() => null) as Page }));
const pages = new Map([
  ["/ui/core/firmware", page],
  ["/interfaces.php", page],
]);

describe("destination", () => {
  test("menu urls open where they belong", () => {
    expect(destination("/ui/core/firmware#status", shell, pages)).toEqual({
      kind: "page",
      path: "/ui/core/firmware",
      tab: "status",
    });
    expect(destination("/ui/core/firmware/", shell, pages)).toEqual({
      kind: "page",
      path: "/ui/core/firmware/",
      tab: "",
    });
    expect(destination("/interfaces.php?if=lan", shell, pages)).toEqual({
      kind: "page",
      path: "/interfaces.php?if=lan",
      tab: "",
    });
    expect(destination("/index.php?logout", shell, pages)).toEqual({
      kind: "server",
      url: "/index.php?logout",
    });
    // An external link, such as Help's (IsExternal="Y"), opens as it is.
    expect(destination("https://docs.opnsense.org/", shell, pages)).toEqual({
      kind: "external",
      url: "https://docs.opnsense.org/",
    });
    // A core page not ported yet, and a plugin's page.
    for (const url of ["/ui/cron", "/ui/caddy/general#domains"]) {
      expect(destination(url, shell, pages)).toEqual({
        kind: "php",
        url: `https://${window.location.hostname}:4443${url}`,
      });
    }
  });
});

describe("useLocation", () => {
  test("back and forward restore the page and tab", async () => {
    window.history.replaceState(null, "", "/ui/core/firmware#status");
    const { result } = renderHook(() => useLocation());
    expect(result.current).toEqual({
      pathname: "/ui/core/firmware",
      path: "/ui/core/firmware",
      tab: "status",
    });
    act(() => navigate("/interfaces.php?if=lan"));
    expect(result.current).toEqual({
      pathname: "/interfaces.php",
      path: "/interfaces.php?if=lan",
      tab: "",
    });
    act(() => navigate("/ui/core/firmware", "plugins"));
    expect(window.location.hash).toBe("#plugins");
    await act(async () => {
      window.history.back();
      await new Promise((resolve) =>
        window.addEventListener("popstate", resolve, { once: true }),
      );
    });
    expect(result.current.path).toBe("/interfaces.php?if=lan");
    await act(async () => {
      window.history.forward();
      await new Promise((resolve) =>
        window.addEventListener("popstate", resolve, { once: true }),
      );
    });
    expect(result.current).toEqual({
      pathname: "/ui/core/firmware",
      path: "/ui/core/firmware",
      tab: "plugins",
    });
  });
});
