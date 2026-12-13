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
