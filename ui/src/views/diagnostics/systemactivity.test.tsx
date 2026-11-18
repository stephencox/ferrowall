import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { stubFetch } from "../../test/recorded";
import { DiagnosticsActivity } from "./systemactivity";

const activity = {
  headers: [
    "last pid: 41848;  load averages:    0.41,    0.32,    0.30",
    "146 threads:   3 running, 128 sleeping, 15 waiting",
  ],
  details: [
    {
      C: "1",
      PID: "11",
      THR: "100004",
      USERNAME: "root",
      PRI: "199",
      NICE: "ki31",
      SIZE: "0B",
      RES: "100K",
      STATE: "CPU1",
      TIME: "2:24",
      WCPU: "1.95%",
      COMMAND: "[idle{idle: cpu1}]",
    },
    {
      C: "0",
      PID: "300",
      THR: "100090",
      USERNAME: "root",
      PRI: "20",
      NICE: "0",
      SIZE: "120M",
      RES: "512K",
      STATE: "select",
      TIME: "0:03",
      WCPU: "0.10%",
      COMMAND: "python3 configd",
    },
    {
      C: "0",
      PID: "77",
      THR: "100050",
      USERNAME: "unbound",
      PRI: "20",
      NICE: "0",
      SIZE: "60M",
      RES: "1M",
      STATE: "kqread",
      TIME: "0:01",
      WCPU: "0.00%",
      COMMAND: "unbound -c /var/unbound/unbound.conf",
    },
  ],
};

function serve() {
  return stubFetch(({ url }) =>
    url === "/api/diagnostics/activity/get_activity"
      ? new Response(JSON.stringify(activity), { status: 200 })
      : new Response("", { status: 404 }),
  );
}

const commands = () =>
  screen
    .getAllByRole("row")
    .slice(1)
    .map((row) => row.textContent ?? "");

test("the activity page lists processes, searched and sorted here", async () => {
  const sent = serve();
  render(<DiagnosticsActivity />);
  expect(await screen.findByText("[idle{idle: cpu1}]")).toBeVisible();
  // The header lines are shown on asking.
  expect(screen.queryByText(/146 threads/)).toBeNull();
  await userEvent.click(
    screen.getByRole("button", { name: "Show the summary" }),
  );
  expect(screen.getByText(/146 threads/)).toBeVisible();
  // Sorted by resident size as memory sizes (100K, 512K, 1M), not as text (1M first).
  await userEvent.click(screen.getByRole("button", { name: "RES" }));
  await waitFor(() =>
    expect(commands().map((row) => row.includes("unbound"))).toEqual([
      false,
      false,
      true,
    ]),
  );
  expect(commands()[0]).toContain("[idle{idle: cpu1}]");
  // The search runs here, not on the server.
  await userEvent.type(screen.getByPlaceholderText("Search"), "configd");
  await waitFor(() => expect(commands()).toHaveLength(1), { timeout: 3000 });
  expect(sent).toHaveLength(1);
  await userEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(sent).toHaveLength(2));
});
