import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { stubFetch } from "../../test/recorded";
import { CoreService } from "./service";

const rows = [
  {
    id: "configd",
    locked: 1,
    running: 1,
    description: "Configd",
    name: "configd",
  },
  { id: "cron", locked: 0, running: 1, description: "Cron", name: "cron" },
  { id: "dhcpd/2", locked: 0, running: 0, description: "DHCP", name: "dhcpd" },
];

function serve() {
  return stubFetch(({ url }) => {
    if (url === "/api/core/service/search")
      return new Response(
        JSON.stringify({ rows, rowCount: 3, total: 3, current: 1 }),
        { status: 200 },
      );
    if (url.startsWith("/api/core/service/"))
      return new Response('{"result":"ok"}', { status: 200 });
    return new Response("", { status: 404 });
  });
}

const rowOf = (text: string) => {
  const row = screen.getByText(text).closest("tr");
  if (!row) throw new Error(`no row for ${text}`);
  return within(row);
};

test("the services page starts and stops", async () => {
  const sent = serve();
  render(<CoreService />);
  await screen.findByText("Configd");
  // A locked service only restarts; a running one also stops; a stopped one starts.
  const configd = rowOf("Configd");
  expect(configd.getByRole("button", { name: "Restart" })).toBeVisible();
  expect(configd.queryByRole("button", { name: "Stop" })).toBeNull();
  expect(configd.getByLabelText("Running")).toBeVisible();
  expect(rowOf("Cron").getByRole("button", { name: "Stop" })).toBeVisible();
  const dhcp = rowOf("DHCP");
  expect(dhcp.getByLabelText("Stopped")).toBeVisible();
  const searches = () =>
    sent.filter(({ url }) => url === "/api/core/service/search").length;
  const before = searches();
  await userEvent.click(dhcp.getByRole("button", { name: "Start" }));
  await waitFor(() =>
    expect(sent.map(({ method, url }) => `${method} ${url}`)).toContain(
      "POST /api/core/service/start/dhcpd/2",
    ),
  );
  await waitFor(() => expect(searches()).toBe(before + 1));
  await userEvent.click(rowOf("Cron").getByRole("button", { name: "Stop" }));
  await waitFor(() =>
    expect(sent.map(({ url }) => url)).toContain("/api/core/service/stop/cron"),
  );
  expect(screen.queryByRole("checkbox")).toBeNull();
});
