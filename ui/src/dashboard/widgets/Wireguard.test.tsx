import { screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { Wireguard } from "./Wireguard";

afterEach(() => vi.unstubAllGlobals());

const GENERAL = "/api/wireguard/general/get";
const SHOW = "/api/wireguard/service/show";
const answer = (name: string) => JSON.parse(recording(name).body) as unknown;
const TRANSLATIONS = {
  title: "Wireguard",
  unconfigured:
    "Wireguard is currently disabled. Click to configure Wireguard.",
  notunnels: "No tunnels connected",
  online: "Online",
  offline: "Offline",
  stale: "Stale",
  notavailable: "N/A",
};
const peer = (name: string, status: string, more = {}) => ({
  if: "wg0",
  type: "peer",
  name,
  "public-key": `${name}-key`,
  "allowed-ips": "",
  "transfer-rx": 0,
  "transfer-tx": 0,
  "latest-handshake-epoch": null,
  "peer-status": status,
  ...more,
});

test("peers online first", async () => {
  renderWidget(
    Wireguard,
    {
      [GENERAL]: answer("wireguard_general_get"),
      [SHOW]: answer("wireguard_show_all"),
    },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByText("Online: 2 | Stale: 0 | Offline: 0"),
  ).toBeVisible();
  const link = screen.getByRole("link", { name: "wg0 | lab_peer_b" });
  expect(link).toHaveAttribute(
    "href",
    "/ui/wireguard/general#peers&search=lab_peer_b",
  );
  expect(link).toHaveAttribute("target", "_blank");
  const row = link.closest('[role="row"]') as HTMLElement;
  expect(row.textContent).toContain("203.0.113.129/32");
  expect(row.textContent).toContain("2026-12-11 03:11:42");
  expect(row.textContent).toContain("304.00 B");
  expect(within(row).getByRole("img", { name: "Online" })).toHaveClass(
    "MuiSvgIcon-colorSuccess",
  );
  // Interfaces aren't peers.
  expect(screen.queryByRole("link", { name: /lab_wg_a/ })).toBeNull();
  expect(Wireguard.maxHeight).toBe(650);
});

test("stale before offline, and what a peer without a handshake shows", async () => {
  renderWidget(
    Wireguard,
    {
      [GENERAL]: { general: { enabled: "1" } },
      [SHOW]: {
        rows: [
          peer("gone", "offline"),
          peer("idle", "stale"),
          peer("live", "online", { "latest-handshake-epoch": "now" }),
        ],
      },
    },
    { translations: TRANSLATIONS },
  );
  await screen.findByText("Online: 1 | Stale: 1 | Offline: 1");
  expect(screen.getAllByRole("link").map((link) => link.textContent)).toEqual([
    "wg0 | live",
    "wg0 | idle",
    "wg0 | gone",
  ]);
  const gone = screen
    .getByRole("link", { name: "wg0 | gone" })
    .closest('[role="row"]') as HTMLElement;
  expect(gone.textContent).toContain("N/A");
  expect(within(gone).getByRole("img", { name: "Offline" })).toHaveClass(
    "MuiSvgIcon-colorError",
  );
});

test("WireGuard off or no peers", async () => {
  const off = renderWidget(
    Wireguard,
    {
      [GENERAL]: answer("wireguard_general_get_off"),
      [SHOW]: answer("wireguard_show_all"),
    },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.unconfigured }),
  ).toHaveAttribute("href", "/ui/wireguard/general");
  off.unmount();
  renderWidget(
    Wireguard,
    { [GENERAL]: { general: { enabled: "1" } }, [SHOW]: { rows: [] } },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.notunnels }),
  ).toBeVisible();
});
