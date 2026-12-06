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
  expect(screen.getByText("(0 / 0) MB")).toBeVisible();
  expect(Swap.tickTimeout).toBe(60);
});

test("each device's kilobytes add up, in MB", async () => {
  renderWidget(
    Swap,
    {
      "/api/diagnostics/system/system_swap": {
        swap: [
          { device: "/dev/a", total: "1024", used: "512" },
          { device: "/dev/b", total: "2048", used: "0" },
        ],
      },
    },
    { translations: TRANSLATIONS },
  );
  expect(await screen.findByText("16.67%")).toBeVisible();
  expect(screen.getByText("(0.5 / 3) MB")).toBeVisible();
});
