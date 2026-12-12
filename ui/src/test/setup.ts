import "@testing-library/jest-dom/vitest";
import { cleanup, configure } from "@testing-library/react";
import { afterEach, vi } from "vitest";
import { forgetAll } from "../lastData";

// findBy… and waitFor give a page 5 s, not 1, to answer: on a busy host its fetches and
// renders take longer than testing-library's default.
configure({ asyncUtilTimeout: 5000 });

// Each test is a fresh session: nothing a list was answered in one is shown in the next.
afterEach(() => {
  cleanup();
  forgetAll();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});
