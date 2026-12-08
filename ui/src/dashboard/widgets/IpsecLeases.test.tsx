import { screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { IpsecLeases } from "./IpsecLeases";

afterEach(() => vi.unstubAllGlobals());

const ENABLED = "/api/ipsec/connections/is_enabled";
const POOLS = "/api/ipsec/leases/pools";
const answer = (name: string) => JSON.parse(recording(name).body) as unknown;
const TRANSLATIONS = {
  title: "IPsec Leases",
  online: "Online",
  offline: "Offline",
  users: "Users",
  unconfigured: "IPsec is currently disabled. Click to configure IPsec.",
  noleases: "There are currently no leases.",
};

test("users online first", async () => {
  renderWidget(
    IpsecLeases,
    {
      [ENABLED]: answer("ipsec_connections_is_enabled_on"),
      [POOLS]: answer("ipsec_status_pools"),
    },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByText("Users: 2 | Online: 1 | Offline: 1"),
  ).toBeVisible();
  const rows = screen.getAllByRole("row").slice(1);
  expect(rows[0]?.textContent).toContain("user@lab.internal");
  expect(rows[1]?.textContent).toContain("other@lab.internal");
  expect(
    within(rows[0] as HTMLElement).getByRole("img", { name: "Online" }),
  ).toHaveClass("MuiSvgIcon-colorSuccess");
  expect(
    within(rows[1] as HTMLElement).getByRole("img", { name: "Offline" }),
  ).toHaveClass("MuiSvgIcon-colorError");
  expect(rows[0]?.textContent).toContain("198.51.100.129");
  expect(IpsecLeases.tickTimeout).toBe(4);
  expect(IpsecLeases.maxHeight).toBe(650);
});

test("IPsec off, without asking the pools", async () => {
  const { sent } = renderWidget(
    IpsecLeases,
    {
      [ENABLED]: answer("ipsec_connections_is_enabled_off"),
      [POOLS]: answer("ipsec_status_pools"),
    },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.unconfigured }),
  ).toHaveAttribute("href", "/ui/ipsec/connections");
  expect(sent.map(({ url }) => url)).toEqual([ENABLED]);
});

test("no leases says so", async () => {
  renderWidget(
    IpsecLeases,
    {
      [ENABLED]: answer("ipsec_connections_is_enabled_on"),
      [POOLS]: { pools: {}, leases: [] },
    },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.noleases }),
  ).toHaveAttribute("href", "/ui/ipsec/connections");
});
