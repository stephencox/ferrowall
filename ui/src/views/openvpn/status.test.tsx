import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { recording, stubFetch, type Sent } from "../../test/recorded";
import { OpenVpnStatus } from "./status";

const API = "/api/openvpn/service/";

/** The row showing `label` in the tab that is shown. */
async function visibleRow(label: string) {
  const found = (await screen.findAllByText(label)).find(
    (cell) => cell.closest("[hidden]") === null,
  );
  const row = found?.closest("tr");
  if (!row) throw new Error(`no row ${label}`);
  return row;
}

const posted = (sent: Sent[], path: string) =>
  sent
    .filter(
      (request) =>
        request.url.replace(/\/$/, "") === `${API}${path}` &&
        request.method === "POST",
    )
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

/** The running lab's sessions; kills answer `kills` in turn. */
function serve(sessions: string, kills: string[] = []) {
  let killed = 0;
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`openvpn_status_${name}`).body, { status: 200 });
    const path = url.replace(/\/$/, "");
    if (path === `${API}search_sessions` && method === "POST")
      return ok(sessions);
    if (path === `${API}search_routes` && method === "POST")
      return ok("routes");
    if (path === `${API}kill_session` && method === "POST")
      return ok(kills[killed++] ?? "kill_by_common_name");
    if (path.startsWith(`${API}restart_service/`)) return ok("restart_client");
    if (path.startsWith(`${API}start_service/`)) return ok("start_server");
    if (path.startsWith(`${API}stop_service/`)) return ok("stop_tap");
    return new Response("", { status: 404 });
  });
}

beforeEach(() => window.history.replaceState({}, "", "/ui/openvpn/status"));

test("the status page lists sessions and kills one", async () => {
  const sent = serve("sessions", [
    "kill_unknown_session",
    "kill_by_common_name",
  ]);
  render(<OpenVpnStatus />);
  const session = await visibleRow("lab_ovpn_user");
  await userEvent.click(within(session).getByRole("button", { name: "Kill" }));
  // Not found by its address: killed by its common name instead, as the stock page does.
  await waitFor(() => expect(posted(sent, "kill_session")).toHaveLength(2));
  const [first, second] = posted(sent, "kill_session");
  expect(first?.server_id).toBe("<uuid>");
  expect(String(first?.session_id)).toMatch(/^udp4:127\.0\.0\.1:\d+$/);
  expect(second).toEqual({ server_id: "<uuid>", session_id: "lab_ovpn_user" });
  // The client instance runs: restart and stop, not start.
  const client = await visibleRow("lab_client");
  expect(within(client).getByRole("button", { name: "Restart" })).toBeVisible();
  expect(within(client).getByRole("button", { name: "Stop" })).toBeVisible();
  expect(within(client).queryByRole("button", { name: "Start" })).toBeNull();
});

test("a stopped instance starts, and the type filter is posted", async () => {
  const sent = serve("sessions_stopped");
  render(<OpenVpnStatus />);
  const server = await visibleRow("lab_server");
  await userEvent.click(within(server).getByRole("button", { name: "Start" }));
  await waitFor(() =>
    expect(sent.some((request) => request.url.includes("start_service/"))).toBe(
      true,
    ),
  );
  await userEvent.selectOptions(screen.getByLabelText("Filter type"), [
    "server",
  ]);
  await waitFor(() =>
    expect(posted(sent, "search_sessions").at(-1)).toMatchObject({
      type: ["server"],
    }),
  );
});

test("the address's search phrase is searched for", async () => {
  window.history.replaceState({}, "", "/ui/openvpn/status#search=lab_client");
  const sent = serve("sessions");
  render(<OpenVpnStatus />);
  await waitFor(() =>
    expect(posted(sent, "search_sessions")[0]).toMatchObject({
      searchPhrase: "lab_client",
    }),
  );
});
