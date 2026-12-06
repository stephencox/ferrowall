import { screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { renderWidget, systemAnswer } from "../../test/widget";
import { Memory } from "./Memory";

afterEach(() => vi.unstubAllGlobals());

const TRANSLATIONS = {
  title: "Memory",
  used: "Used",
  free: "Free",
  arc: "ARC",
};

test("used, ARC and free in MB, the share used", async () => {
  renderWidget(
    Memory,
    {
      "/api/diagnostics/system/system_resources": systemAnswer(
        "systemResourcesAction",
      ),
    },
    { translations: TRANSLATIONS },
  );
  // 622 of 4047 MB, no ARC.
  expect(await screen.findByText("15.37%")).toBeVisible();
  expect(screen.getByText("622 / 4047 MB")).toBeVisible();
  const titles = [...document.querySelectorAll("svg path title")].map(
    (title) => title.textContent,
  );
  expect(titles).toEqual(["Used: 622 MB", "Free: 3425 MB"]);
  expect(Memory.tickTimeout).toBe(60);
  expect(Memory.minW).toBe(1);
});

test("ARC is taken out of used", async () => {
  renderWidget(
    Memory,
    {
      "/api/diagnostics/system/system_resources": {
        memory: {
          total: "1",
          total_frmt: "1000",
          used_frmt: "600",
          arc: "1",
          arc_frmt: "200",
        },
      },
    },
    { translations: TRANSLATIONS },
  );
  expect(await screen.findByText("40.00%")).toBeVisible();
  expect(screen.getByText("400 / 1000 MB")).toBeVisible();
});
