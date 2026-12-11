import { render } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { Themed } from "./theme";

afterEach(() => vi.unstubAllGlobals());

const styles = () =>
  [...document.querySelectorAll("style")]
    .map((style) => style.textContent)
    .join("\n");

test("in dark mode the page tells the browser so, and native scrollbars and controls follow it", () => {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: query.includes("prefers-color-scheme: dark"),
    media: query,
    onchange: null,
    addListener: () => undefined,
    removeListener: () => undefined,
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
    dispatchEvent: () => false,
  }));
  render(
    <Themed>
      <p>page</p>
    </Themed>,
  );
  expect(styles()).toMatch(/color-scheme:\s*dark/);
});
