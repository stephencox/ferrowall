import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { OpenVPNClients } from "./OpenVPNClients";

afterEach(() => vi.unstubAllGlobals());

const SESSIONS = "/api/openvpn/service/search_sessions";
const KILL = "/api/openvpn/service/kill_session";
const TRANSLATIONS = {
  title: "OpenVPN Client Connections",
  noclients: "No clients connected",
  server: "Server",
  kill: "Kill connection",
  clients: "Clients",
};
const client = (cn: string, received: string, sent: string) => ({
  id: `srv1_${cn}-session`,
  description: "lab_server",
  is_client: true,
  common_name: cn,
  status: "ok",
  real_address: "198.51.100.7:1194",
  virtual_address: "203.0.113.9",
  bytes_received: received,
  bytes_sent: sent,
  connected_since: "2026-12-08 10:00:00",
});

test("clients by server, busiest first", async () => {
  const { sent } = renderWidget(
    OpenVPNClients,
    {
      [SESSIONS]: JSON.parse(
        recording("openvpn_status_sessions_server").body,
      ) as unknown,
    },
    { translations: TRANSLATIONS },
  );
  const link = await screen.findByRole("link", { name: "lab_ovpn_user" });
  expect(link).toHaveAttribute(
    "href",
    "/ui/openvpn/status#search=lab_ovpn_user",
  );
  expect(sent[0]?.method).toBe("POST");
  expect(JSON.parse(sent[0]?.body ?? "{}")).toEqual({ type: ["server"] });
  const row = link.closest('[role="row"]') as HTMLElement;
  expect(row.textContent).toContain("Server lab_server");
  expect(row.textContent).toContain("Clients: 1");
  expect(row.textContent).toContain(
    "udp4:127.0.0.1:32639 | 203.0.113.2 | 2001:db8:1195::1000",
  );
  expect(row.textContent).toContain("2026-12-03 22:50:37");
  expect(row.textContent).toContain("4 KB");
  expect(within(row).getByRole("img", { name: "ok" })).toHaveClass(
    "MuiSvgIcon-colorSuccess",
  );
  expect(
    within(row).getByRole("button", { name: "Kill connection: lab_ovpn_user" }),
  ).toBeVisible();
  expect(OpenVPNClients.maxHeight).toBe(650);
});

test("busiest by bytes in and out added up", async () => {
  // Stock adds the two strings ("90" + "10" is "9010"), so "small" would come first.
  renderWidget(
    OpenVPNClients,
    {
      [SESSIONS]: {
        rows: [client("small", "90", "10"), client("big", "500", "500")],
      },
    },
    { translations: TRANSLATIONS },
  );
  await screen.findByRole("link", { name: "big" });
  expect(screen.getAllByRole("link").map((link) => link.textContent)).toEqual([
    "big",
    "small",
  ]);
});

test("a kill not found by id is retried by common name", async () => {
  const posted: Array<[string, unknown]> = [];
  let finish: () => void = () => undefined;
  const { redraw } = renderWidget(
    OpenVPNClients,
    {},
    {
      translations: TRANSLATIONS,
    },
  );
  vi.stubGlobal(
    "fetch",
    vi.fn((url: string, init: RequestInit = {}) => {
      const body = JSON.parse(
        typeof init.body === "string" ? init.body : "{}",
      ) as unknown;
      posted.push([url, body]);
      if (url === KILL && posted.filter(([at]) => at === KILL).length === 1)
        return new Promise<Response>((resolve) => {
          finish = () =>
            resolve(new Response('{"status":"not_found"}', { status: 200 }));
        });
      if (url === KILL)
        return Promise.resolve(
          new Response('{"status":"ok"}', { status: 200 }),
        );
      return Promise.resolve(
        new Response(JSON.stringify({ rows: [client("alice", "1", "1")] }), {
          status: 200,
        }),
      );
    }),
  );
  redraw({ tick: 1 });
  await screen.findByRole("link", { name: "alice" });
  posted.length = 0;
  await userEvent.click(
    screen.getByRole("button", { name: "Kill connection: alice" }),
  );
  expect(posted).toEqual([
    [KILL, { server_id: "srv1", session_id: "alice-session" }],
  ]);
  expect(screen.getByRole("progressbar")).toBeVisible();
  redraw({ tick: 2 });
  expect(posted).toHaveLength(1);
  await act(async () => {
    finish();
    await Promise.resolve();
  });
  await vi.waitFor(() => expect(posted).toHaveLength(3));
  expect(posted[1]).toEqual([KILL, { server_id: "srv1", session_id: "alice" }]);
  expect(posted[2]?.[0]).toBe(SESSIONS);
});

test("connections that appear later are shown", async () => {
  let rows: unknown[] = [];
  const { redraw } = renderWidget(
    OpenVPNClients,
    { [SESSIONS]: () => ({ rows }) },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.noclients }),
  ).toHaveAttribute("href", "/ui/openvpn/instances");
  rows = [client("bob", "1", "1")];
  redraw({ tick: 1 });
  expect(await screen.findByRole("link", { name: "bob" })).toBeVisible();
});
