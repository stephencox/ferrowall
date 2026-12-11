import { screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { renderWidget, systemAnswer } from "../../test/widget";
import { Swap } from "./Swap";

afterEach(() => vi.unstubAllGlobals());

const TRANSLATIONS = { title: "Swap", used: "Used", free: "Free" };

test("no swap device shows what stock's gauge prints for 0 of 0", async () => {
  renderWidget(
    Swap,
    { "/api/diagnostics/system/system_swap": systemAnswer("systemSwapAction") },
    { translations: TRANSLATIONS },
  );
  expect(await screen.findByText("NaN%")).toBeVisible();
  expect(screen.getByText("0 / 0 MB")).toBeVisible();
  expect(Swap.tickTimeout).toBe(60);
});

test("each device's kilobytes add up, in whole MB (26.7.11)", async () => {
  renderWidget(
    Swap,
    {
      "/api/diagnostics/system/system_swap": {
        swap: [
          { device: "/dev/a", total: "2048", used: "1536" },
          { device: "/dev/b", total: "2048", used: "0" },
        ],
      },
    },
    { translations: TRANSLATIONS },
  );
  // 1536 KB used of 4096: 1 of 4 MB, each rounded down.
  expect(await screen.findByText("25.00%")).toBeVisible();
  expect(screen.getByText("1 / 4 MB")).toBeVisible();
  const titles = [...document.querySelectorAll("svg path title")].map(
    (title) => title.textContent,
  );
  expect(titles).toEqual(["Used: 1 MB", "Free: 3 MB"]);
});
