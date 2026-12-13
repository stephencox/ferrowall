import { renderHook } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { usePhone } from "./phone";
import { phone } from "./test/phone";

/** `matchMedia` answering `(min-width:Npx)` queries for a viewport of `width`. */
function viewport(width: number) {
  vi.stubGlobal("matchMedia", (query: string) => {
    const min = /min-width:\s*([\d.]+)px/.exec(query);
    return {
      matches: min ? width >= Number(min[1]) : false,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      dispatchEvent: () => false,
    };
  });
}

test("below sm it is a phone", () => {
  phone();
  expect(renderHook(() => usePhone()).result.current).toBe(true);
});

test("from sm it is not", () => {
  viewport(600);
  expect(renderHook(() => usePhone()).result.current).toBe(false);
  viewport(1440);
  expect(renderHook(() => usePhone()).result.current).toBe(false);
});

test("with no media queries to ask it is not a phone", () => {
  expect(renderHook(() => usePhone()).result.current).toBe(false);
});
