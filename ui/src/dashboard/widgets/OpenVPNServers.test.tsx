import { screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { OpenVPNServers } from "./OpenVPNServers";

afterEach(() => vi.unstubAllGlobals());

const SESSIONS = "/api/openvpn/service/search_sessions";
const TRANSLATIONS = {
  title: "OpenVPN Server Connections",
  noservers: "Not connected to any server",
  server: "Server",
  client: "Client",
  stopped: "Stopped",
};

test("each client instance as stock shows it", async () => {
  const { sent } = renderWidget(
    OpenVPNServers,
    {
      [SESSIONS]: JSON.parse(
        recording("openvpn_status_sessions_client").body,
      ) as unknown,
    },
    { translations: TRANSLATIONS },
  );
  const link = await screen.findByRole("link", { name: "lab_client" });
  expect(link).toHaveAttribute("href", "/ui/openvpn/status#search=lab_client");
  expect(JSON.parse(sent[0]?.body ?? "{}")).toEqual({ type: ["client"] });
  const row = link.closest('[role="row"]') as HTMLElement;
  expect(row.textContent).toContain("127.0.0.1");
  expect(row.textContent).toContain("203.0.113.2");
  expect(row.textContent).toContain("2026-12-11 03:06:08");
  expect(row.textContent).toContain("4 KB");
  expect(within(row).getByRole("img", { name: "connected" })).toHaveClass(
    "MuiSvgIcon-colorSuccess",
  );
  expect(OpenVPNServers.maxHeight).toBe(650);
});

test("a stopped or failing instance", async () => {
  renderWidget(
    OpenVPNServers,
    {
      [SESSIONS]: {
        rows: [
          { id: "a", description: "", status: "", real_address: "" },
          { id: "b", description: "broken", status: "failed" },
          { id: "c", description: "waiting", status: "reconnecting" },
        ],
      },
    },
    { translations: TRANSLATIONS },
  );
  const stopped = await screen.findByRole("link", { name: "Client" });
  const row = stopped.closest('[role="row"]') as HTMLElement;
  expect(within(row).getByRole("img", { name: "Stopped" })).toBeTruthy();
  expect(screen.getByRole("img", { name: "failed" })).toHaveClass(
    "MuiSvgIcon-colorError",
  );
  expect(screen.getByRole("img", { name: "reconnecting" })).toHaveClass(
    "MuiSvgIcon-colorWarning",
  );
});

test("none, then a connection", async () => {
  let rows: unknown[] = [];
  const { redraw } = renderWidget(
    OpenVPNServers,
    { [SESSIONS]: () => ({ rows }) },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.noservers }),
  ).toHaveAttribute("href", "/ui/openvpn/instances");
  rows = [{ id: "d", description: "later", status: "connected" }];
  redraw({ tick: 1 });
  expect(await screen.findByRole("link", { name: "later" })).toBeVisible();
});
