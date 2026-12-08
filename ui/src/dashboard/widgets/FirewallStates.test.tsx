import { screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { renderWidget } from "../../test/widget";
import { FirewallStates } from "./FirewallStates";

afterEach(() => vi.unstubAllGlobals());

test("states in use of the limit", async () => {
  renderWidget(
    FirewallStates,
    {
      "/api/diagnostics/firewall/pf_states": {
        current: "1200",
        limit: "100000",
      },
    },
    { translations: { title: "Firewall States", used: "Used", free: "Free" } },
  );
  expect(await screen.findByText("1.20%")).toBeVisible();
  expect(screen.getByText("(1200 / 100000)")).toBeVisible();
  const titles = [...document.querySelectorAll("svg path title")].map(
    (title) => title.textContent,
  );
  expect(titles[0]).toMatch(/^Used: /);
  expect(titles[1]).toMatch(/^Free: /);
  expect(FirewallStates.tickTimeout).toBe(60);
  expect(FirewallStates.minW).toBe(1);
});
