import { render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { stubFetch } from "../test/recorded";
import { StatusWireless } from "./status_wireless";

const PAGE = "/ferrowall/www/status_wireless.php";

beforeEach(() =>
  window.history.replaceState({}, "", "/status_wireless.php?if=opt3"),
);

test("the wireless status lists the scan and the stations", async () => {
  stubFetch(({ url }) => {
    if (url === `${PAGE}?if=opt3`)
      return new Response(
        JSON.stringify({ if: "opt3", scan: [], stations: [] }),
      );
    return new Response("", { status: 404 });
  });
  render(<StatusWireless />);
  expect(
    await screen.findByText("Nearby access points or ad-hoc peers"),
  ).toBeVisible();
  expect(screen.getByText("Associated or ad-hoc peers")).toBeVisible();
  const scan = screen.getAllByRole("table")[0];
  if (!scan) throw new Error("no scan table");
  expect(
    within(scan)
      .getAllByRole("columnheader")
      .map((cell) => cell.textContent),
  ).toEqual(["SSID", "BSSID", "CHAN", "RATE", "RSSI", "INT", "CAPS"]);
  expect(screen.getByRole("link", { name: "Rescan" })).toHaveAttribute(
    "href",
    "/status_wireless.php?if=opt3&rescanwifi=1",
  );
});

test("a rescan or a missing interface follows the page's redirect", async () => {
  stubFetch(() => new Response(JSON.stringify({ redirect: "/index.php" })));
  window.history.replaceState({}, "", "/status_wireless.php");
  render(<StatusWireless />);
  await waitFor(() => expect(window.location.pathname).toBe("/index.php"));
});
