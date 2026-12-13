import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { cardsOf, grids, phone } from "../../test/phone";
import { recording, type Sent } from "../../test/recorded";
import { serveRecorded } from "../../test/serve";
import { detailDays, DiagnosticsInsight, timeRange } from "./networkinsight";

const API = "/api/diagnostics/networkinsight/";
const ENABLED = "/api/diagnostics/netflow/is_enabled";

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** The NetFlow lab's recorded answers for every Insight call, a test's own first. */
function serve(own: Record<string, (sent: Sent) => string | Response> = {}) {
  const body = (name: string) => () => recording(name).body;
  return serveRecorded(
    {},
    {
      [ENABLED]: body("diagnostics_netflow_is_enabled"),
      [`${API}get_interfaces`]: body("diagnostics_networkinsight_interfaces"),
      [`${API}get_metadata`]: body("diagnostics_networkinsight_metadata"),
      [`${API}timeserie/*`]: body("diagnostics_networkinsight_timeserie_bps"),
      [`${API}top/FlowDstPortTotals/*`]: body(
        "diagnostics_networkinsight_top_ports",
      ),
      [`${API}top/FlowSourceAddrTotals/*`]: body(
        "diagnostics_networkinsight_top_sources",
      ),
      [`${API}top/FlowInterfaceTotals/*`]: body(
        "diagnostics_networkinsight_top_totals",
      ),
      [`${API}top/FlowSourceAddrDetails/*`]: body(
        "diagnostics_networkinsight_top_details",
      ),
      "/api/diagnostics/dns/reverse_lookup": () =>
        '{"10.0.3.10":"lab-host.lab.internal"}',
      // A test's own answers in place of these.
      ...own,
    },
  );
}

const urls = (sent: Sent[], part: string) =>
  sent.map(({ url }) => url).filter((url) => url.includes(part));

test("with local capture off only Info shows", async () => {
  const sent = serve({ [ENABLED]: () => '{"netflow":0,"local":0}' });
  render(<DiagnosticsInsight />);
  const info = await screen.findByRole("tab", { name: "Info" });
  expect(info).toHaveAttribute("aria-selected", "true");
  expect(
    screen.getByText(
      "Local data collection is not enabled at the moment, please configure netflow first",
    ),
  ).toBeVisible();
  expect(
    screen.getByRole("link", { name: "Go to netflow configuration" }),
  ).toHaveAttribute("href", "/ui/diagnostics/netflow");
  await act(() => new Promise((resolve) => setTimeout(resolve, 20)));
  expect(sent.map(({ url }) => url)).toEqual([ENABLED]);
});

test("timeRange and detailDays read as the volt", () => {
  const now = Date.UTC(2026, 11, 6, 13, 30, 15);
  const seconds = Math.round(now / 1000);
  const hour = (at: number) => Math.floor(at / 3600) * 3600;
  expect(timeRange("2h", now)).toEqual({
    from: hour(seconds - 7200),
    to: seconds,
    resolution: 30,
  });
  expect(timeRange("8h", now).resolution).toBe(300);
  expect(timeRange("24h", now).resolution).toBe(300);
  expect(timeRange("7d", now).resolution).toBe(3600);
  expect(timeRange("14d", now).resolution).toBe(3600);
  for (const choice of ["30d", "60d", "90d", "182d", "1y"])
    expect(timeRange(choice, now).resolution).toBe(86400);
  expect(timeRange("1y", now).from).toBe(hour(seconds - 31536000));
  const days = detailDays(now);
  expect(days).toHaveLength(62);
  expect(days[0]).toEqual({
    from: Date.UTC(2026, 11, 6) / 1000,
    to: Date.UTC(2026, 11, 6, 23, 59, 59) / 1000,
    label: "2026-12-06",
  });
  expect(days[61]?.label).toBe("2026-10-06");
});

test("Totals: the interface charts, the pies and the totals table", async () => {
  const sent = serve();
  render(<DiagnosticsInsight />);
  expect(
    await screen.findByText("Interface totals (bits/sec)"),
  ).toBeInTheDocument();
  expect(await screen.findByRole("img", { name: "IN" })).toBeInTheDocument();
  expect(screen.getByRole("img", { name: "OUT" })).toBeInTheDocument();
  await waitFor(() =>
    expect(urls(sent, "timeserie/FlowInterfaceTotals/bps/")).toHaveLength(1),
  );
  expect(urls(sent, "timeserie/")[0]).toMatch(/\/30\/if,direction$/);
  // The pies for the first interface (vtnet0, lan).
  const interfaces = screen.getByRole("combobox", { name: "Interface" });
  expect(interfaces).toHaveValue("vtnet0");
  expect(
    await screen.findByRole("group", { name: "Top usage ports" }),
  ).toBeInTheDocument();
  expect(screen.getByText(/^https \(tcp\) \(/)).toBeInTheDocument();
  expect(
    await screen.findByRole("group", { name: "Top usage sources" }),
  ).toBeInTheDocument();
  expect(urls(sent, "top/FlowDstPortTotals/")[0]).toContain(
    "filter_field=if&filter_value=vtnet0",
  );
  // The totals table: packets and bytes, in, out and in all.
  const table = screen.getByRole("table");
  expect(
    within(table)
      .getAllByRole("columnheader")
      .map((cell) => cell.textContent),
  ).toEqual(["", "In", "Out", "Total"]);
  await waitFor(() =>
    expect(within(table).getAllByRole("row")[1]).not.toHaveTextContent(
      /^Packets000$/,
    ),
  );
  expect(urls(sent, "top/FlowInterfaceTotals/")).toHaveLength(2);
});

test("Reverse lookup names the sources", async () => {
  const sent = serve();
  render(<DiagnosticsInsight />);
  await screen.findByRole("group", { name: "Top usage sources" });
  await userEvent.click(
    screen.getByRole("checkbox", { name: "Reverse lookup" }),
  );
  expect(
    await screen.findByText(/^lab-host\.lab\.internal \(/),
  ).toBeInTheDocument();
  expect(urls(sent, "dns/reverse_lookup")[0]).toContain(
    "address%5B%5D=10.0.3.10",
  );
});

test("a pie slice opens Details filtered by it", async () => {
  const sent = serve();
  render(<DiagnosticsInsight />);
  const ports = await screen.findByRole("group", { name: "Top usage ports" });
  await userEvent.click(within(ports).getAllByRole("button")[0] as HTMLElement);
  expect(await screen.findByRole("tab", { name: "Details" })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  expect(screen.getByLabelText("(dst) Port")).toHaveValue("443");
  await waitFor(() =>
    expect(urls(sent, "top/FlowSourceAddrDetails/")).toHaveLength(1),
  );
  expect(urls(sent, "top/FlowSourceAddrDetails/")[0]).toContain(
    "filter_field=if%2Cservice_port&filter_value=vtnet0%2C443",
  );
});

test("Details sends the typed filters as stock does", async () => {
  const sent = serve();
  render(<DiagnosticsInsight />);
  await userEvent.click(await screen.findByRole("tab", { name: "Details" }));
  await userEvent.type(
    screen.getByLabelText("(dst) Address"),
    " 192.0.2.80,198.51.100.53",
  );
  await userEvent.type(
    screen.getByLabelText("(src) Address"),
    "10.0.3.10{Enter}",
  );
  await waitFor(() =>
    expect(urls(sent, "top/FlowSourceAddrDetails/")).toHaveLength(1),
  );
  const asked = new URL(
    urls(sent, "top/FlowSourceAddrDetails/")[0] ?? "",
    "http://box",
  );
  // grid_details(): if, port, source, destination, the values as typed.
  expect(asked.searchParams.get("filter_field")).toBe("if,src_addr,dst_addr");
  expect(asked.searchParams.get("filter_value")).toBe(
    "vtnet0,10.0.3.10, 192.0.2.80,198.51.100.53",
  );
  const table = await screen.findByRole("table");
  expect(
    within(table)
      .getAllByRole("columnheader")
      .map((cell) => cell.textContent),
  ).toEqual(["Service", "Source", "Destination", "Bytes", "Last seen", "%"]);
  expect(within(table).getByText("Total (selection)")).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() =>
    expect(urls(sent, "top/FlowSourceAddrDetails/")).toHaveLength(2),
  );
});

test("Export downloads the chosen collection", async () => {
  serve();
  const assign = vi.fn();
  vi.stubGlobal("location", { ...window.location, assign });
  render(<DiagnosticsInsight />);
  await userEvent.click(await screen.findByRole("tab", { name: "Export" }));
  const collection = await screen.findByRole("combobox", {
    name: "Collection",
  });
  expect(
    within(collection)
      .getAllByRole("option")
      .map((option) => option.textContent),
  ).toEqual([
    "FlowInterfaceTotals",
    "FlowDstPortTotals",
    "FlowSourceAddrDetails",
    "FlowSourceAddrTotals",
  ]);
  const resolution = screen.getByRole("combobox", {
    name: "Resolution (seconds)",
  });
  expect(
    within(resolution)
      .getAllByRole("option")
      .map((option) => option.textContent),
  ).toEqual(["30", "300", "3600", "86400"]);
  await userEvent.selectOptions(collection, "FlowSourceAddrDetails");
  expect(resolution).toHaveValue("86400");
  await userEvent.click(screen.getByRole("button", { name: "Export" }));
  const today = detailDays(Date.now())[0];
  expect(assign).toHaveBeenCalledWith(
    `${API}export/FlowSourceAddrDetails/${today?.from}/${today?.to}/86400`,
  );
});

test("no flows: everything empty, nothing broken", async () => {
  serve({
    [`${API}timeserie/*`]: () => "[]",
    [`${API}top/FlowDstPortTotals/*`]: () => "[]",
    [`${API}top/FlowSourceAddrTotals/*`]: () => "[]",
    [`${API}top/FlowInterfaceTotals/*`]: () => "[]",
    [`${API}top/FlowSourceAddrDetails/*`]: () => "[]",
  });
  const errors = vi.spyOn(console, "error");
  render(<DiagnosticsInsight />);
  expect(await screen.findByRole("img", { name: "IN" })).toBeInTheDocument();
  expect(await screen.findAllByText("No data")).toHaveLength(2);
  const totals = screen.getByRole("table");
  await waitFor(() =>
    expect(within(totals).getAllByRole("row")[1]).toHaveTextContent(
      /^Packets\s*0\s*0\s*0$/,
    ),
  );
  await userEvent.click(screen.getByRole("tab", { name: "Details" }));
  await userEvent.click(screen.getByRole("button", { name: "Refresh" }));
  const details = await screen.findByRole("table");
  await waitFor(() =>
    expect(
      within(details).getByText("Total (selection)").nextSibling,
    ).toHaveTextContent("0 Bytes"),
  );
  expect(within(details).getAllByRole("row")).toHaveLength(2);
  expect(errors).not.toHaveBeenCalled();
});

test("a slower answer for an earlier time range is dropped", async () => {
  let release: ((response: Response) => void) | undefined;
  const titled = (label: string) =>
    new Response(
      JSON.stringify([
        {
          key: "vtnet0,in",
          interface: label,
          direction: "in",
          values: [[0, 1]],
        },
      ]),
      { status: 200 },
    );
  serve({
    [`${API}timeserie/*`]: ({ url }) =>
      url.endsWith("/30/if,direction")
        ? (new Promise<Response>((resolve) => {
            release = resolve;
          }) as unknown as Response)
        : titled("later"),
  });
  render(<DiagnosticsInsight />);
  const choice = await screen.findByRole("combobox", { name: "Time range" });
  await waitFor(() => expect(release).toBeDefined());
  await userEvent.selectOptions(choice, "8h");
  expect(await screen.findByText("later")).toBeInTheDocument();
  await act(async () => {
    release?.(titled("earlier"));
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  expect(screen.queryByText("earlier")).toBeNull();
  expect(screen.getAllByText("later").length).toBeGreaterThan(0);
});

test("the choices stay across tabs, Totals is asked again and Details isn't", async () => {
  const sent = serve();
  const user = userEvent.setup();
  render(<DiagnosticsInsight />);
  await user.selectOptions(
    await screen.findByRole("combobox", { name: "Time range" }),
    "7d",
  );
  await user.selectOptions(
    screen.getByRole("combobox", { name: "Interface" }),
    "lo0",
  );
  await user.click(screen.getByRole("checkbox", { name: "Reverse lookup" }));
  // Details asked once (Refresh), then Totals and back.
  await user.click(screen.getByRole("tab", { name: "Details" }));
  await user.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() =>
    expect(urls(sent, "top/FlowSourceAddrDetails/")).toHaveLength(1),
  );
  await user.click(screen.getByRole("tab", { name: "Export" }));
  await user.selectOptions(
    await screen.findByRole("combobox", { name: "Collection" }),
    "FlowDstPortTotals",
  );
  const before = urls(sent, "timeserie/").length;
  await user.click(screen.getByRole("tab", { name: "Totals" }));
  expect(screen.getByRole("combobox", { name: "Time range" })).toHaveValue(
    "7d",
  );
  expect(screen.getByRole("combobox", { name: "Interface" })).toHaveValue(
    "lo0",
  );
  expect(
    screen.getByRole("checkbox", { name: "Reverse lookup" }),
  ).toBeChecked();
  // The volt re-asks Totals when its tab is shown again, for the chosen period.
  await waitFor(() => expect(urls(sent, "timeserie/").length).toBe(before + 1));
  expect(urls(sent, "timeserie/").at(-1)).toMatch(/\/3600\/if,direction$/);
  await user.click(screen.getByRole("tab", { name: "Export" }));
  expect(screen.getByRole("combobox", { name: "Collection" })).toHaveValue(
    "FlowDstPortTotals",
  );
  await user.click(screen.getByRole("tab", { name: "Details" }));
  expect(urls(sent, "top/FlowSourceAddrDetails/")).toHaveLength(1);
});

test("on a phone the details are cards under a total", async () => {
  phone();
  serve();
  render(<DiagnosticsInsight />);
  await userEvent.click(await screen.findByRole("tab", { name: "Details" }));
  await userEvent.click(await screen.findByRole("button", { name: "Refresh" }));
  await screen.findByText("Total (selection)");
  const [list] = grids();
  expect(list?.querySelector("table")).toBeNull();
  expect(cardsOf(list).length).toBeGreaterThan(0);
  expect(list).toHaveTextContent("Total (selection)");
});
