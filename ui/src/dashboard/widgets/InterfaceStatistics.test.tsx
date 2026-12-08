import { screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { InterfaceStatistics } from "./InterfaceStatistics";

afterEach(() => vi.unstubAllGlobals());

const PATH = "/api/diagnostics/traffic/interface";
const recorded = JSON.parse(
  recording("diagnostics_traffic_interface").body,
) as { interfaces: Record<string, Record<string, string>> };
const TRANSLATIONS = {
  title: "Interface Statistics",
  interface: "Interface",
  bytesin: "Bytes In",
  bytesout: "Bytes Out",
  packetsin: "Packets In",
  packetsout: "Packets Out",
  errorsin: "Errors In",
  errorsout: "Errors Out",
  collisions: "Collisions",
};

const counters = (name: string, packets: number) => ({
  name,
  "bytes received": "1000",
  "bytes transmitted": "0",
  "packets received": String(packets),
  "packets transmitted": "0",
  "input errors": "0",
  "output errors": "0",
  collisions: "0",
});

test("at 700 px or wider, a table", async () => {
  renderWidget(
    InterfaceStatistics,
    { [PATH]: recorded },
    { translations: TRANSLATIONS, width: 700 },
  );
  const link = await screen.findByRole("link", { name: "LAN" });
  expect(link).toHaveAttribute("href", "/interfaces.php?if=lan");
  expect(
    screen.getAllByRole("columnheader").map((cell) => cell.textContent),
  ).toEqual([
    "Interface",
    "Bytes In",
    "Bytes Out",
    "Packets In",
    "Packets Out",
    "Errors In",
    "Errors Out",
    "Collisions",
  ]);
  const row = screen.getAllByRole("row")[1] as HTMLElement;
  expect(
    within(row)
      .getAllByRole("cell")
      .map((cell) => cell.textContent),
  ).toEqual([
    "LAN",
    "121.41 KB",
    "270.37 KB",
    (587).toLocaleString(),
    (578).toLocaleString(),
    "0",
    "0",
    "0",
  ]);
  expect(
    screen.queryByRole("img", { name: "Interface Statistics" }),
  ).toBeNull();
});

test("narrower, a doughnut", async () => {
  const { redraw } = renderWidget(
    InterfaceStatistics,
    { [PATH]: recorded },
    { translations: TRANSLATIONS, width: 699 },
  );
  const chart = await screen.findByRole("img", {
    name: "Interface Statistics",
  });
  expect(chart.querySelector("path title")).toHaveTextContent(
    `LAN: ${(1165).toLocaleString()}`,
  );
  expect(screen.queryByRole("table")).toBeNull();
  // A legend wider than 450 px only.
  expect(screen.getByText(/^LAN \(/)).toBeInTheDocument();
  expect(document.querySelectorAll("svg text")).toHaveLength(0);
  redraw({ width: 450 });
  expect(screen.queryByText(/^LAN \(/)).toBeNull();
});

test("an interface gone from the answer leaves the table", async () => {
  let interfaces: Record<string, unknown> = {
    lan: counters("LAN", 5),
    opt1: counters("DMZ", 3),
  };
  const { redraw } = renderWidget(
    InterfaceStatistics,
    { [PATH]: () => ({ interfaces }) },
    { translations: TRANSLATIONS, width: 800 },
  );
  await screen.findByRole("link", { name: "DMZ" });
  interfaces = { lan: counters("LAN", 6) };
  redraw({ tick: 1 });
  await vi.waitFor(() =>
    expect(screen.queryByRole("link", { name: "DMZ" })).toBeNull(),
  );
  expect(screen.getByRole("link", { name: "LAN" })).toBeVisible();
});
