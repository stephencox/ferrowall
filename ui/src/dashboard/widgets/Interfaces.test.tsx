import { screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { Interfaces } from "./Interfaces";

afterEach(() => vi.unstubAllGlobals());

const PATH = "/api/interfaces/overview/interfaces_info";
const recorded = JSON.parse(recording("interfaces_overview_info").body) as {
  rows: unknown[];
};
const TRANSLATIONS = { title: "Interfaces" };

test("only enabled, configured, non-virtual interfaces are listed", async () => {
  renderWidget(
    Interfaces,
    { [PATH]: recorded },
    { translations: TRANSLATIONS },
  );
  const link = await screen.findByRole("link", { name: "LAN" });
  expect(link).toHaveAttribute("href", "/interfaces.php?if=lan");
  const rows = screen.getAllByRole("row");
  expect(rows).toHaveLength(1);
  const row = rows[0] as HTMLElement;
  const plug = within(row).getByRole("img", { name: "up" });
  expect(plug).toHaveClass("MuiSvgIcon-colorSuccess");
  expect(within(row).getByText("10Gbase-T <full-duplex>")).toBeVisible();
  expect(within(row).getByText("10.0.2.15/24")).toBeVisible();
  expect(screen.queryByText("Loopback")).toBeNull();
  expect(screen.queryByText("Unassigned Interface")).toBeNull();
  expect(Interfaces.maxHeight).toBe(650);
  expect(Interfaces.tickTimeout ?? 10).toBe(10);
});

test("the media column hides at 450 px or narrower", async () => {
  const { redraw } = renderWidget(
    Interfaces,
    { [PATH]: recorded },
    { translations: TRANSLATIONS, width: 450 },
  );
  await screen.findByRole("link", { name: "LAN" });
  expect(screen.queryByText("10Gbase-T <full-duplex>")).toBeNull();
  redraw({ width: 451 });
  expect(screen.getByText("10Gbase-T <full-duplex>")).toBeVisible();
});

test("cell_mode stands in for media, and a down interface is red", async () => {
  renderWidget(
    Interfaces,
    {
      [PATH]: {
        rows: [
          {
            identifier: "opt1",
            description: "LTE",
            enabled: true,
            status: "down",
            config: {},
            cell_mode: "LTE Cat 4",
            addr4: "",
            addr6: "2001:db8::1/64",
          },
        ],
      },
    },
    { translations: TRANSLATIONS },
  );
  expect(await screen.findByText("LTE Cat 4")).toBeVisible();
  expect(screen.getByRole("img", { name: "down" })).toHaveClass(
    "MuiSvgIcon-colorError",
  );
  expect(screen.getByText("2001:db8::1/64")).toBeVisible();
});
