import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { IpsecTunnels } from "./IpsecTunnels";

afterEach(() => vi.unstubAllGlobals());

const ENABLED = "/api/ipsec/connections/is_enabled";
const PHASE1 = "/api/ipsec/sessions/search_phase1";
const answer = (name: string) => JSON.parse(recording(name).body) as unknown;
const TRANSLATIONS = {
  title: "IPsec Tunnels",
  online: "Online",
  offline: "Offline",
  total: "Tunnels",
  unconfigured: "IPsec is currently disabled. Click to configure IPsec.",
  notunnels: "Phase1 not configured",
  notavailable: "N/A",
  installtime: "Install Time",
  nophase2connected: "Phase2 disconnected",
  connect: "Connect",
  disconnect: "Disconnect",
  defunct: "Tunnel defunct",
};
const tunnel = (more: Record<string, unknown>) => ({
  phase1desc: "t",
  "local-addrs": "192.0.2.1",
  "remote-addrs": "192.0.2.9",
  connected: false,
  ikeid: "1",
  name: "con1",
  "install-time": null,
  "bytes-in": 0,
  "bytes-out": 0,
  ...more,
});

test("tunnels connected first", async () => {
  renderWidget(
    IpsecTunnels,
    {
      [ENABLED]: answer("ipsec_connections_is_enabled_on"),
      [PHASE1]: answer("ipsec_status_phase1"),
    },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByText("Tunnels: 2 | Online: 2 | Offline: 0"),
  ).toBeVisible();
  const rows = screen.getAllByRole("row").slice(1);
  expect(rows).toHaveLength(2);
  const [first, second] = [rows[0], rows[1]] as [HTMLElement, HTMLElement];
  expect(within(first).getByText("lab_ipsec_a")).toBeVisible();
  expect(
    within(first).getByRole("link", { name: "192.0.2.1 | 192.0.2.2" }),
  ).toHaveAttribute("href", "/ui/ipsec/sessions#search=%3Cuuid%3E");
  expect(first.textContent).toContain("Install Time: 60s");
  expect(first.textContent).toContain("1.10 KB");
  expect(first.textContent).toContain("2.20 KB");
  expect(
    within(first).getByRole("button", { name: "Disconnect: lab_ipsec_a" }),
  ).toBeVisible();
  expect(second.textContent).toContain("Phase2 disconnected");
  expect(second.textContent).not.toContain("N/A");
  expect(IpsecTunnels.maxHeight).toBe(650);
});

test("two defunct tunnels are both shown", async () => {
  renderWidget(
    IpsecTunnels,
    {
      [ENABLED]: { enabled: true },
      [PHASE1]: {
        rows: [
          tunnel({ phase1desc: "old a", ikeid: null }),
          tunnel({ phase1desc: "old b", ikeid: null }),
        ],
      },
    },
    { translations: TRANSLATIONS },
  );
  expect(await screen.findByText("old a")).toBeVisible();
  expect(screen.getByText("old b")).toBeVisible();
  expect(screen.getAllByText("Tunnel defunct")).toHaveLength(2);
  expect(
    screen.queryByRole("button", { name: /Connect|Disconnect/ }),
  ).toBeNull();
});

test("IPsec off or no phase 1", async () => {
  const off = renderWidget(
    IpsecTunnels,
    { [ENABLED]: { enabled: false }, [PHASE1]: { rows: [] } },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.unconfigured }),
  ).toHaveAttribute("href", "/ui/ipsec/connections");
  off.unmount();
  renderWidget(
    IpsecTunnels,
    { [ENABLED]: { enabled: true }, [PHASE1]: { rows: [] } },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.notunnels }),
  ).toBeVisible();
});

test("connect locks the tunnels until it is done", async () => {
  const asked: string[] = [];
  let finish: () => void = () => undefined;
  const { redraw } = renderWidget(
    IpsecTunnels,
    {},
    {
      translations: TRANSLATIONS,
    },
  );
  vi.stubGlobal(
    "fetch",
    vi.fn((url: string, init: RequestInit = {}) => {
      asked.push(
        `${init.method ?? "GET"} ${url} ${typeof init.body === "string" ? init.body : ""}`,
      );
      if (init.method === "POST")
        return new Promise<Response>((resolve) => {
          finish = () => resolve(new Response("{}", { status: 200 }));
        });
      const body =
        url === ENABLED
          ? { enabled: true }
          : {
              rows: [
                tunnel({ phase1desc: "down", ikeid: "7" }),
                tunnel({ phase1desc: "up", ikeid: "8", connected: true }),
              ],
            };
      return Promise.resolve(
        new Response(JSON.stringify(body), { status: 200 }),
      );
    }),
  );
  redraw({ tick: 1 });
  await screen.findByText("down");
  asked.length = 0;
  await userEvent.click(screen.getByRole("button", { name: "Connect: down" }));
  expect(asked).toEqual(['POST /api/ipsec/sessions/connect/7 {"ikeid":"7"}']);
  expect(screen.getByRole("progressbar")).toBeVisible();
  redraw({ tick: 2 });
  await userEvent.click(screen.getByRole("button", { name: "Disconnect: up" }));
  expect(asked).toHaveLength(1);
  await act(async () => {
    finish();
    await Promise.resolve();
  });
  await vi.waitFor(() => expect(asked).toHaveLength(3));
  expect(asked.slice(1).map((line) => line.split(" ")[1])).toEqual([
    ENABLED,
    PHASE1,
  ]);
  expect(screen.queryByRole("progressbar")).toBeNull();
});
