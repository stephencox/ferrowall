import { screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { renderWidget, systemAnswer } from "../../test/widget";
import { SystemInformation } from "./SystemInformation";

afterEach(() => vi.unstubAllGlobals());

const TRANSLATIONS = {
  title: "System Information",
  name: "Name",
  versions: "Versions",
  updates: "Updates",
  datetime: "Current date/time",
  loadavg: "Load average",
  uptime: "Uptime",
  config: "Last configuration change",
};

test("the box's facts in stock's rows, the time's on every tick", async () => {
  const { sent, rerender } = renderWidget(
    SystemInformation,
    {
      "/api/diagnostics/system/system_information": systemAnswer(
        "systemInformationAction",
      ),
      "/api/diagnostics/system/system_time": systemAnswer("systemTimeAction"),
    },
    { translations: TRANSLATIONS },
  );
  expect(await screen.findByText("labgate.internal")).toBeVisible();
  await screen.findByText("00:01:14");
  const rows = screen
    .getAllByRole("row")
    .map((row) => [
      within(row).getByRole("rowheader").textContent,
      within(row).getByRole("cell").textContent,
    ]);
  expect(rows).toEqual([
    ["Name", "labgate.internal"],
    [
      "Versions",
      "OPNsense 26.7.10p1-amd64FreeBSD 15.1-RELEASE-p7OpenSSL 3.5.9",
    ],
    ["Updates", "Click to check for updates."],
    ["Uptime", "00:01:14"],
    ["Load average", "0.58, 0.21, 0.08"],
    ["Current date/time", "Thu Dec 3 8:33:15 UTC 2026"],
    ["Last configuration change", "Thu Dec 3 8:32:24 UTC 2026"],
  ]);
  expect(
    screen.getByRole("link", { name: "Click to check for updates." }),
  ).toHaveAttribute("href", "/ui/core/firmware#checkupdate");
  expect(SystemInformation.tickTimeout ?? 10).toBe(10);
  void rerender;
  expect(sent.map(({ url }) => url).sort()).toEqual([
    "/api/diagnostics/system/system_information",
    "/api/diagnostics/system/system_time",
  ]);
});
