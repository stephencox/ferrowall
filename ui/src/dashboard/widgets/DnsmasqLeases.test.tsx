import { screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { DnsmasqLeases } from "./DnsmasqLeases";

afterEach(() => vi.unstubAllGlobals());

const SETTINGS = "/api/dnsmasq/settings/get";
const LEASES = "/api/dnsmasq/leases/search";
const answer = (name: string) => JSON.parse(recording(name).body) as unknown;
const TRANSLATIONS = {
  title: "Dnsmasq DHCP",
  unconfigured: "Dnsmasq is currently disabled.",
  noleases: "No leases found.",
  leases: "Leases",
  leasesselect: "Select amount of leases to show",
  notavailable: "N/A",
};

test("the newest leases under the pool's use", async () => {
  const { sent } = renderWidget(
    DnsmasqLeases,
    {
      [SETTINGS]: answer("dnsmasq_settings_get"),
      [LEASES]: answer("dnsmasq_leases_search"),
    },
    { translations: TRANSLATIONS, config: { leasesToShow: "5" } },
  );
  // lease_max empty: 1000; 4 leases.
  expect(await screen.findByText("0% (4 / 1000 Leases)")).toBeVisible();
  const search = sent.find(({ url }) => url === LEASES);
  expect(search?.method).toBe("POST");
  expect(JSON.parse(search?.body ?? "{}")).toEqual({
    rowCount: 5,
    sort: { expire: "desc" },
  });
  const link = screen.getByRole("link", { name: "192.0.2.160" });
  expect(link).toHaveAttribute("href", "/ui/dnsmasq/leases#search=192.0.2.160");
  const row = link.closest('[role="row"]') as HTMLElement;
  expect(row.textContent).toContain("lab-dhcp");
  expect(
    within(row).getByRole("img", { name: "02:00:00:00:03:01" }),
  ).toBeTruthy();
  expect(DnsmasqLeases.maxHeight).toBe(650);
});

test("two by default, and a nameless lease reads N/A", async () => {
  const { sent } = renderWidget(
    DnsmasqLeases,
    {
      [SETTINGS]: { dnsmasq: { enable: "1", dhcp: { lease_max: "10" } } },
      [LEASES]: {
        total: 3,
        rows: [{ hostname: "*", address: "192.0.2.9", hwaddr: "" }],
      },
    },
    { translations: TRANSLATIONS },
  );
  expect(await screen.findByText("30% (3 / 10 Leases)")).toBeVisible();
  expect(
    JSON.parse(sent.find(({ url }) => url === LEASES)?.body ?? "{}"),
  ).toMatchObject({ rowCount: 2 });
  const row = screen
    .getByRole("link", { name: "192.0.2.9" })
    .closest('[role="row"]') as HTMLElement;
  expect(row.textContent).toContain("N/A");
});

test("Dnsmasq off or no leases", async () => {
  const off = renderWidget(
    DnsmasqLeases,
    { [SETTINGS]: { dnsmasq: { enable: "0" } }, [LEASES]: { rows: [] } },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.unconfigured }),
  ).toHaveAttribute("href", "/ui/dnsmasq/settings#general");
  off.unmount();
  renderWidget(
    DnsmasqLeases,
    {
      [SETTINGS]: { dnsmasq: { enable: "1" } },
      [LEASES]: { rows: [], total: 0 },
    },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.noleases }),
  ).toHaveAttribute("href", "/ui/dnsmasq/leases");
});

test("the options", () => {
  expect(DnsmasqLeases.options?.(TRANSLATIONS)).toEqual({
    leasesToShow: {
      title: "Select amount of leases to show",
      type: "select",
      options: ["2", "5", "10", "20", "30", "40", "50"].map((value) => ({
        value,
        label: value,
      })),
      default: "2",
    },
  });
});
