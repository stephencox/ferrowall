import { screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { KeaLeases } from "./KeaLeases";

afterEach(() => vi.unstubAllGlobals());

const answer = (name: string) => JSON.parse(recording(name).body) as unknown;
const V4 = "/api/kea/dhcpv4/get";
const V6 = "/api/kea/dhcpv6/get";
const L4 = "/api/kea/leases4/search";
const L6 = "/api/kea/leases6/search";
const TRANSLATIONS = {
  title: "Kea DHCP",
  unconfigured: "Kea is currently disabled.",
  noleases: "No leases found.",
  leases: "Leases",
  leasesselect: "Select amount of leases to show",
  notavailable: "N/A",
};

test("v4 and v6 leases together", async () => {
  const { sent } = renderWidget(
    KeaLeases,
    {
      [V4]: answer("kea_v4_get"),
      [V6]: answer("kea_v6_get"),
      [L4]: {
        rows: [
          { hostname: "old4", address: "192.0.2.1", hwaddr: "aa", expire: 100 },
          { hostname: "new4", address: "192.0.2.2", hwaddr: "bb", expire: 300 },
        ],
        stats: { active: 2, inactive: 1, total: 3 },
      },
      [L6]: {
        rows: [
          { hostname: "", address: "2001:db8::5", hwaddr: "", expire: 200 },
        ],
        stats: { active: 1, inactive: 0, total: 1 },
      },
    },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByText("Active: 3 | Inactive: 1 | Total: 4"),
  ).toBeVisible();
  // Two in all (the default), newest first; stock would show two of each.
  expect(screen.getAllByRole("link").map((link) => link.textContent)).toEqual([
    "192.0.2.2",
    "2001:db8::5",
  ]);
  expect(screen.getByRole("link", { name: "192.0.2.2" })).toHaveAttribute(
    "href",
    "/ui/kea/dhcp/leases4#search=192.0.2.2",
  );
  expect(screen.getByRole("link", { name: "2001:db8::5" })).toHaveAttribute(
    "href",
    "/ui/kea/dhcp/leases6#search=2001%3Adb8%3A%3A5",
  );
  expect(JSON.parse(sent.find(({ url }) => url === L6)?.body ?? "{}")).toEqual({
    rowCount: 2,
    sort: { expire: "desc" },
  });
  expect(KeaLeases.maxHeight).toBe(650);
});

test("the box's leases", async () => {
  renderWidget(
    KeaLeases,
    {
      [V4]: answer("kea_v4_get"),
      [V6]: answer("kea_v6_get"),
      [L4]: answer("kea_leases_v4_search"),
      [L6]: answer("kea_leases_v6_search"),
    },
    { translations: TRANSLATIONS, config: { leasesToShow: "10" } },
  );
  expect(
    await screen.findByText("Active: 3 | Inactive: 0 | Total: 3"),
  ).toBeVisible();
  expect(screen.getAllByRole("link")).toHaveLength(3);
});

test("Kea off", async () => {
  renderWidget(
    KeaLeases,
    {
      [V4]: { dhcpv4: { general: { enabled: "0" } } },
      [V6]: { dhcpv6: { general: { enabled: "0" } } },
    },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.unconfigured }),
  ).toHaveAttribute("href", "/ui/kea/dhcp/v4#settings");
});
