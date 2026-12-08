import { screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { Gateways } from "./Gateways";

afterEach(() => vi.unstubAllGlobals());

const PATH = "/api/routing/settings/search_gateway";
const recorded = JSON.parse(recording("routing_search_two").body) as unknown;
const TRANSLATIONS = {
  title: "Gateways",
  unconfigured: "No Gateways configured. Click to configure gateways.",
  rtt: "RTT",
  rttd: "RTTd",
  loss: "Loss",
  active: "active",
};

const gateway = (uuid: string, more: Record<string, unknown> = {}) => ({
  uuid,
  name: `GW_${uuid}`,
  gateway: "192.0.2.1",
  status: "Online",
  loss: "~",
  delay: "~",
  stddev: "~",
  defaultgw: false,
  ...more,
});

test("each gateway as stock shows it", async () => {
  renderWidget(Gateways, { [PATH]: recorded }, { translations: TRANSLATIONS });
  const lan = await screen.findByRole("link", { name: "LAN_GW" });
  expect(lan).toHaveAttribute(
    "href",
    "/ui/routing/configuration#edit=%3Cuuid%3E",
  );
  expect(lan).toHaveAttribute("target", "_blank");
  const rows = screen.getAllByRole("row");
  expect(rows).toHaveLength(2);
  const first = rows[0] as HTMLElement;
  expect(within(first).getByText("(active)")).toBeVisible();
  expect(within(first).getByText("10.0.2.2")).toBeVisible();
  expect(within(first).getByRole("img", { name: "Online" })).toHaveClass(
    "MuiSvgIcon-colorSuccess",
  );
  const second = rows[1] as HTMLElement;
  expect(within(second).queryByText("(active)")).toBeNull();
  expect(
    within(second).getByRole("img", { name: "Misconfigured Gateway IP" }),
  ).toHaveClass("MuiSvgIcon-colorWarning");
  expect(screen.queryByText(/RTT|Loss/)).toBeNull();
  expect(Gateways.maxHeight).toBe(650);
  expect(Gateways.optionsFrom).toBe(PATH);
});

test("measured gateways show their RTT, RTTd and loss", async () => {
  renderWidget(
    Gateways,
    {
      [PATH]: {
        rows: [
          gateway("u1", {
            delay: "1.2 ms",
            stddev: "0.3 ms",
            loss: "0.0 %",
            status: "Offline",
          }),
        ],
      },
    },
    { translations: TRANSLATIONS },
  );
  const row = (await screen.findAllByRole("row"))[0] as HTMLElement;
  expect(row.textContent).toContain("RTT: 1.2 ms");
  expect(row.textContent).toContain("RTTd: 0.3 ms");
  expect(row.textContent).toContain("Loss: 0.0 %");
  expect(within(row).getByRole("img", { name: "Offline" })).toHaveClass(
    "MuiSvgIcon-colorError",
  );
});

test("no gateways links to their page", async () => {
  renderWidget(
    Gateways,
    { [PATH]: { rows: [] } },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", {
      name: "No Gateways configured. Click to configure gateways.",
    }),
  ).toHaveAttribute("href", "/ui/routing/configuration");
});

test("the chosen gateways only", async () => {
  renderWidget(
    Gateways,
    { [PATH]: { rows: [gateway("u1"), gateway("u2")] } },
    { translations: TRANSLATIONS, config: { gateways: ["u2"] } },
  );
  expect(await screen.findByRole("link", { name: "GW_u2" })).toBeVisible();
  expect(screen.queryByRole("link", { name: "GW_u1" })).toBeNull();
});

test("a gateway added later is shown by default", async () => {
  let rows = [gateway("u1"), gateway("u2")];
  const { redraw } = renderWidget(
    Gateways,
    { [PATH]: () => ({ rows }) },
    { translations: TRANSLATIONS },
  );
  await screen.findByRole("link", { name: "GW_u2" });
  rows = [...rows, gateway("u3")];
  redraw({ tick: 1 });
  expect(await screen.findByRole("link", { name: "GW_u3" })).toBeVisible();
  expect(screen.getAllByRole("row")).toHaveLength(3);
});

test("the options list the gateways by name, all by default", () => {
  const options = Gateways.options?.(TRANSLATIONS, {
    rows: [gateway("u1"), gateway("u2")],
  });
  expect(options).toEqual({
    gateways: {
      title: "Gateways",
      type: "select_multiple",
      options: [
        { value: "u1", label: "GW_u1" },
        { value: "u2", label: "GW_u2" },
      ],
      default: ["u1", "u2"],
    },
  });
});
