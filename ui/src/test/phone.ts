import { vi } from "vitest";

/** `matchMedia` answering MUI's queries as a phone (below `sm`) does; `setup.ts` unstubs
 * the global after each test. */
export function phone() {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addListener: () => undefined,
    removeListener: () => undefined,
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
    dispatchEvent: () => false,
  }));
}

/** The list's `[data-grid]` root inside `within` (the whole document by default). */
export function grids(within: ParentNode = document) {
  return [...within.querySelectorAll<HTMLElement>("[data-grid]")];
}

/** The cards inside one list. */
export function cardsOf(grid: Element | undefined) {
  if (!grid) throw new Error("no list");
  return [...grid.querySelectorAll<HTMLElement>("[data-card]")];
}

/** The declarations the document's styles give `element`'s emotion class inside a media rule
 * whose query text has `query` (jsdom reads emotion's `sx` rules back from the sheets). */
export function mediaStyle(element: Element | null, query: string): string {
  const own = [...(element?.classList ?? [])].filter((name) =>
    name.startsWith("css-"),
  );
  const found: string[] = [];
  for (const tag of document.querySelectorAll("style")) {
    for (const rule of tag.sheet?.cssRules ?? []) {
      if (!(rule instanceof CSSMediaRule)) continue;
      if (!rule.conditionText.replace(/\s/g, "").includes(query)) continue;
      for (const inner of rule.cssRules) {
        if (
          inner instanceof CSSStyleRule &&
          own.some((name) => inner.selectorText === `.${name}`)
        )
          found.push(inner.style.cssText);
      }
    }
  }
  return found.join(" ");
}
