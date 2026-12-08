import { screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { renderWidget } from "../../test/widget";
import { Carp } from "./Carp";

afterEach(() => vi.unstubAllGlobals());

const PATH = "/api/diagnostics/interface/get_vip_status";
const TRANSLATIONS = {
  title: "CARP Status",
  unconfigured: "No CARP Interfaces configured. Click to configure CARP.",
  carp: "CARP IP",
  alias: "IP Alias",
};
const vip = (more: Record<string, unknown>) => ({
  interface: "lan",
  vhid: "1",
  status: "MASTER",
  status_txt: "MASTER",
  subnet: "10.0.2.100",
  mode: "carp",
  vhid_txt: "vhid 1 (freq. 1/0)",
  ...more,
});

test("each VHID with its addresses", async () => {
  renderWidget(
    Carp,
    {
      [PATH]: {
        rows: [
          vip({}),
          vip({
            mode: "ipalias",
            subnet: "10.0.2.101",
            status: "BACKUP",
            status_txt: "BACKUP",
          }),
          vip({
            interface: "wan",
            vhid: "2",
            mode: "ipalias",
            subnet: "192.0.2.5",
          }),
        ],
      },
    },
    { translations: TRANSLATIONS },
  );
  const link = await screen.findByRole("link", { name: "lan @ VHID 1" });
  expect(link).toHaveAttribute("href", "/ui/interfaces/vip#search=lan");
  expect(link).toHaveAttribute("target", "_blank");
  const rows = screen.getAllByRole("row");
  // wan's VHID 2 has no carp entry: not shown.
  expect(rows).toHaveLength(1);
  const row = rows[0] as HTMLElement;
  expect(row.textContent).toContain("10.0.2.100 (CARP IP)");
  expect(row.textContent).toContain("10.0.2.101 (IP Alias)");
  const master = within(row).getByText("MASTER");
  expect(master).toHaveAttribute("title", "vhid 1 (freq. 1/0)");
  expect(master).toHaveAttribute("data-state", "master");
  expect(within(row).getByText("BACKUP")).toHaveAttribute(
    "data-state",
    "other",
  );
  expect(Carp.maxHeight).toBe(650);
});

test("no VIPs links to their page", async () => {
  renderWidget(Carp, { [PATH]: { rows: [] } }, { translations: TRANSLATIONS });
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.unconfigured }),
  ).toHaveAttribute("href", "/ui/interfaces/vip");
});

test("a VHID gone leaves the table", async () => {
  let rows = [vip({}), vip({ interface: "opt1", vhid: "3" })];
  const { redraw } = renderWidget(
    Carp,
    { [PATH]: () => ({ rows }) },
    { translations: TRANSLATIONS },
  );
  await screen.findByRole("link", { name: "opt1 @ VHID 3" });
  rows = [vip({})];
  redraw({ tick: 1 });
  await vi.waitFor(() =>
    expect(screen.queryByRole("link", { name: "opt1 @ VHID 3" })).toBeNull(),
  );
});
