import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { recording, type Sent } from "../../test/recorded";
import { posted, serveRecorded } from "../../test/serve";
import { DiagnosticsNetflow } from "./netflow";

const API = "/api/diagnostics/netflow/";

afterEach(() => {
  vi.unstubAllGlobals();
});

/** The NetFlow lab's answers, saves answered by `saved` (a recording's name). */
function serve(
  saved = "diagnostics_netflow_set_lab",
  own: Record<string, (sent: Sent) => string> = {},
) {
  return serveRecorded(
    { [`${API}getconfig`]: "diagnostics_netflow_getconfig" },
    {
      [`${API}setconfig`]: () => recording(saved).body,
      [`${API}reconfigure`]: () =>
        recording("diagnostics_netflow_reconfigure").body,
      [`${API}cache_stats`]: () =>
        recording("diagnostics_netflow_cache_stats_running").body,
      [`${API}reset`]: () => recording("diagnostics_netflow_reset").body,
      ...own,
    },
  );
}

test("Capture shows the form; Apply saves then reconfigures", async () => {
  const sent = serve();
  render(<DiagnosticsNetflow />);
  for (const label of [
    "Listening interfaces",
    "NAT interfaces",
    "Capture local",
    "Version",
    "Destinations",
  ])
    expect((await screen.findAllByText(label))[0]).toBeInTheDocument();
  // The timeouts are advanced fields, shown in advanced mode.
  expect(screen.queryByText("Active Timeout")).toBeNull();
  await userEvent.click(
    screen.getByRole("checkbox", { name: "advanced mode" }),
  );
  expect(screen.getByLabelText("Active Timeout")).toHaveValue("1800");
  expect(screen.getByLabelText("Inactive Timeout")).toHaveValue("15");
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, `${API}reconfigure`)).toHaveLength(1),
  );
  expect(posted(sent, `${API}setconfig`)).toHaveLength(1);
  const body = JSON.parse(posted(sent, `${API}setconfig`)[0]?.body ?? "{}") as {
    netflow?: { capture?: { interfaces?: string } };
  };
  expect(body.netflow?.capture?.interfaces).toBe("opt2");
});

test("validation messages show under their fields", async () => {
  const sent = serve("diagnostics_netflow_set_egress_missing");
  render(<DiagnosticsNetflow />);
  await userEvent.click(await screen.findByRole("button", { name: "Apply" }));
  expect(
    await screen.findByText(
      "WAN interfaces missing in listening interfaces: lan",
    ),
  ).toBeVisible();
  expect(posted(sent, `${API}reconfigure`)).toHaveLength(0);
});

test("Cache lists each node sorted, asked when the tab opens and on Refresh", async () => {
  const sent = serve();
  render(<DiagnosticsNetflow />);
  const asked = () =>
    sent.filter(({ url }) => url === `${API}cache_stats`).length;
  expect(asked()).toBe(0);
  await userEvent.click(await screen.findByRole("tab", { name: "Cache" }));
  const table = await screen.findByRole("table");
  expect(
    within(table)
      .getAllByRole("columnheader")
      .map((cell) => cell.textContent),
  ).toEqual(["Flow", "Interface", "Destinations", "Sources", "Pkts"]);
  await waitFor(() =>
    expect(within(table).getAllByRole("row")).toHaveLength(3),
  );
  const rows = within(table).getAllByRole("row").slice(1);
  expect(rows.map((row) => row.firstChild?.textContent)).toEqual([
    "ksocket_netflow_vtnet2",
    "netflow_vtnet2",
  ]);
  expect(rows[1]).toHaveTextContent(/netflow_vtnet2\s*vtnet2\s*0\s*0\s*0/);
  expect(asked()).toBe(1);
  await userEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(asked()).toBe(2));
  // The apply bar and the reset stay on Capture.
  expect(screen.queryByRole("button", { name: "Apply" })).toBeNull();
  expect(
    screen.queryByRole("button", { name: "Reset Netflow Data" }),
  ).toBeNull();
});

test("an empty cache shows no rows", async () => {
  serve(undefined, { [`${API}cache_stats`]: () => "[]" });
  render(<DiagnosticsNetflow />);
  await userEvent.click(await screen.findByRole("tab", { name: "Cache" }));
  const table = await screen.findByRole("table");
  await waitFor(() =>
    expect(within(table).getAllByRole("row")).toHaveLength(1),
  );
});

test("Reset Netflow Data asks first", async () => {
  const sent = serve();
  render(<DiagnosticsNetflow />);
  await userEvent.click(
    await screen.findByRole("button", { name: "Reset Netflow Data" }),
  );
  const message =
    "Do you really want to reset the netflow data? This will erase all Insight graph data.";
  expect(await screen.findByText(message)).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(posted(sent, `${API}reset`)).toHaveLength(0);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await userEvent.click(
    screen.getByRole("button", { name: "Reset Netflow Data" }),
  );
  await userEvent.click(await screen.findByRole("button", { name: "Yes" }));
  await waitFor(() => expect(posted(sent, `${API}reset`)).toHaveLength(1));
});
