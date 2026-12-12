import IconButton from "@mui/material/IconButton";
import {
  type CssVarsTheme,
  decomposeColor,
  getContrastRatio,
  type Theme,
} from "@mui/material/styles";
import { render } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { MONO, SIDEBAR, Themed, theme } from "./theme";

// A theme made with `colorSchemes` carries each scheme's palette; the plain `Theme` type omits it.
const { colorSchemes } = theme as Theme & Pick<CssVarsTheme, "colorSchemes">;
const light = colorSchemes.light?.palette;
const dark = colorSchemes.dark?.palette;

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

test("the accent is OPNsense orange, readable with its text in both modes", () => {
  if (!light || !dark) throw new Error("both colour schemes are defined");
  expect(light.primary.main.toUpperCase()).toBe("#C2560A");
  expect(dark.primary.main.toUpperCase()).toBe("#F28C28");
  for (const p of [light, dark])
    expect(
      getContrastRatio(p.primary.main, p.primary.contrastText),
    ).toBeGreaterThanOrEqual(4.5);
});

test("status colours read on the page background in both modes", () => {
  if (!light || !dark) throw new Error("both colour schemes are defined");
  for (const p of [light, dark])
    for (const c of [
      p.success.main,
      p.error.main,
      p.warning.main,
      p.text.disabled,
    ])
      expect(getContrastRatio(c, p.background.paper)).toBeGreaterThanOrEqual(3);
});

test("the sidebar is dark, and its text and active item read on it", () => {
  expect(
    getContrastRatio(SIDEBAR.text, SIDEBAR.background),
  ).toBeGreaterThanOrEqual(4.5);
  expect(
    getContrastRatio(SIDEBAR.active, SIDEBAR.background),
  ).toBeGreaterThanOrEqual(4.5);
  expect(
    getContrastRatio(SIDEBAR.activeBar, SIDEBAR.background),
  ).toBeGreaterThanOrEqual(3);
});

/** `overlay`, which may be translucent, drawn over the opaque `under`. */
function over(overlay: string, under: string) {
  const top = decomposeColor(overlay);
  const bottom = decomposeColor(under).values;
  const a = top.values[3] ?? 1;
  const [r, g, b] = [0, 1, 2].map((i) =>
    Math.round((top.values[i] ?? 0) * a + (bottom[i] ?? 0) * (1 - a)),
  );
  return `rgb(${r}, ${g}, ${b})`;
}

test("the sidebar's hover, keyboard focus and selected item show on it, and its text still reads", () => {
  const hovered = over(SIDEBAR.hover, SIDEBAR.background);
  expect(hovered).not.toBe(over(SIDEBAR.background, SIDEBAR.background));
  expect(getContrastRatio(SIDEBAR.text, hovered)).toBeGreaterThanOrEqual(4.5);
  // The focus ring is drawn on the sidebar and on a hovered item.
  for (const under of [SIDEBAR.background, hovered])
    expect(getContrastRatio(SIDEBAR.focus, under)).toBeGreaterThanOrEqual(3);
  const selected = over(SIDEBAR.selectedBg, SIDEBAR.background);
  expect(getContrastRatio(SIDEBAR.active, selected)).toBeGreaterThanOrEqual(
    4.5,
  );
  expect(getContrastRatio(SIDEBAR.focus, selected)).toBeGreaterThanOrEqual(3);
});

test("shape, type and monospace come from the theme", () => {
  expect(theme.shape.borderRadius).toBe(6);
  expect(String(theme.typography.fontFamily)).toMatch(/system-ui/);
  expect(MONO).toMatch(/monospace$/);
});

test("below sm, icon buttons are 44px touch targets", () => {
  render(
    <Themed>
      <IconButton aria-label="x" />
    </Themed>,
  );
  expect(styles()).toMatch(
    /@media[^{]*max-width:\s*599\.95px[^{]*\{[^}]*MuiIconButton-root[^}]*min-height:\s*44px/,
  );
});
