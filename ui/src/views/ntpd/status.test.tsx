import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { serveRecorded } from "../../test/serve";
import { NtpdStatus } from "./status";

const RECORDED = {
  "/api/ntpd/service/meta": "ntpd_service_meta",
  "/api/ntpd/service/status": "ntpd_service_status",
  "/api/ntpd/service/gps": "ntpd_service_gps",
};

test("the peers grid names each status from meta, with its help on hover", async () => {
  serveRecorded(RECORDED);
  render(<NtpdStatus />);
  expect(await screen.findByText("192.0.2.123")).toBeVisible();
  const pool = screen.getByText("0.lab.pool.ntp.org").closest("tr");
  if (!pool) throw new Error("no pool row");
  expect(within(pool).getByText("DNS Pool")).toBeVisible();
  expect(screen.getAllByText("Not Considered")).toHaveLength(2);
  await userEvent.hover(screen.getByText("Ref ID"));
  expect(
    await screen.findByText(
      "Reference ID of the server that the remote peer is synchronized to. This may be another server or a hardware device.",
    ),
  ).toBeVisible();
  await userEvent.hover(within(pool).getByText("p"));
  expect(
    await screen.findByText(
      "This peer was discovered via an NTP pool association",
    ),
  ).toBeVisible();
});

test("the GPS panel shows only with a fix", async () => {
  serveRecorded(RECORDED);
  const { unmount } = render(<NtpdStatus />);
  expect(await screen.findByText("192.0.2.123")).toBeVisible();
  expect(screen.queryByText("GPS Information")).toBeNull();
  unmount();
  serveRecorded(RECORDED, {
    "/api/ntpd/service/gps": () =>
      JSON.stringify({
        ntpq_servers: [],
        gps: {
          sentence: "$GPGGA",
          ok: "1",
          alt: "12.5",
          alt_unit: "M",
          sat: "7",
          lat: -36.85,
          lat_deg: 36,
          lat_min: 51,
          lat_dir: "S",
          lon: 174.7633,
          lon_deg: 174,
          lon_min: 45.798,
          lon_dir: "E",
        },
      }),
  });
  render(<NtpdStatus />);
  expect(await screen.findByText("GPS Information")).toBeVisible();
  expect(screen.getByText(/-36\.85000/)).toBeVisible();
  expect(screen.getByText(/in use 7/)).toBeVisible();
});
