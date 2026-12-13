import { render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { cardsOf, grids, phone } from "../test/phone";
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

test("on a phone the scan and the stations are cards, the flags after them", async () => {
  phone();
  stubFetch(
    () =>
      new Response(
        JSON.stringify({
          if: "opt3",
          scan: [["lab", "aa:bb:cc:dd:ee:01", "6", "54M", "-40", "100", "EP"]],
          stations: [
            [
              "aa:bb:cc:dd:ee:02",
              "1",
              "6",
              "54M",
              "-50",
              "0",
              "1",
              "2",
              "ES",
              "b",
            ],
            [
              "aa:bb:cc:dd:ee:03",
              "2",
              "6",
              "54M",
              "-60",
              "0",
              "1",
              "2",
              "ES",
              "b",
            ],
          ],
        }),
      ),
  );
  render(<StatusWireless />);
  await screen.findByText("Associated or ad-hoc peers");
  const [scan, stations] = grids();
  expect(document.querySelector("table")).toBeNull();
  expect(cardsOf(scan)).toHaveLength(1);
  expect(cardsOf(stations)).toHaveLength(2);
  expect(stations).toHaveTextContent("Flags:");
  expect(scan).not.toHaveTextContent("Flags:");
  // A bare number says what it is: its column's name beside it.
  expect(cardsOf(stations)[0]).toHaveTextContent("RSSI: -50");
  expect(cardsOf(stations)[0]).toHaveTextContent("AID: 1");
  expect(cardsOf(scan)[0]).toHaveTextContent("CHAN: 6");
});
