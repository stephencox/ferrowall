import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { recording, type Sent } from "../../test/recorded";
import { posted, serveRecorded } from "../../test/serve";
import {
  DiagnosticsHealth,
  healthSeries,
  minRange,
  type HealthAnswer,
} from "./health";

const API = "/api/diagnostics/systemhealth/";

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** The Health lab's answers: the list, every report as the lab file's archive. */
function serve(own: Record<string, (sent: Sent) => string | Response> = {}) {
  return serveRecorded(
    {
      [`${API}get_rrd_list`]: "diagnostics_systemhealth_rrd_list",
      [`${API}get`]: "diagnostics_systemhealth_get",
    },
    {
      [`${API}get_system_health/*`]: () =>
        recording("diagnostics_systemhealth_lab_0").body,
      [`${API}set`]: () => '{"result":"saved"}',
      [`${API}reconfigure`]: () => '{"status":"OK"}',
      [`${API}del_rrd/*`]: () => '{"status":"OK"}',
      [`${API}del_rrd`]: () => '{"status":"OK"}',
      ...own,
    },
  );
}

const asked = (sent: Sent[], path: string) =>
  sent
    .filter(({ url }) => url.startsWith(`${API}${path}`))
    .map(({ url }) => url);

test("the first category and subject load first", async () => {
  const sent = serve();
  render(<DiagnosticsHealth />);
  // data's first topic is packets, its first item ipsec.
  const category = await screen.findByRole("combobox", { name: "Category" });
  await waitFor(() => expect(category).toHaveValue("packets"));
  expect(
    within(category).getByRole("option", { name: "Packets" }),
  ).toBeInTheDocument();
  const subject = screen.getByRole("combobox", { name: "Subject" });
  expect(subject).toHaveValue("ipsec");
  await waitFor(() =>
    expect(asked(sent, "get_system_health")).toEqual([
      `${API}get_system_health/ipsec-packets/0`,
    ]),
  );
  expect(
    await screen.findByRole("img", {
      name: "System Information - Traffic | Lab",
    }),
  ).toBeInTheDocument();
  // An interface's subject reads as its description.
  const user = userEvent.setup();
  await user.selectOptions(category, "traffic");
  expect(
    within(subject)
      .getAllByRole("option")
      .map((option) => option.textContent),
  ).toEqual(["ipsec", "lab", "lan"]);
});

test("granularity, stacked and logarithmic ask or redraw as opnsense_health.js", async () => {
  const sent = serve();
  const user = userEvent.setup();
  render(<DiagnosticsHealth />);
  const granularity = await screen.findByRole("combobox", {
    name: "Granularity",
  });
  expect(
    within(granularity)
      .getAllByRole("option")
      .map((option) => [option.getAttribute("value"), option.textContent]),
  ).toEqual([
    ["0", "1 minute (Default)"],
    ["1", "5 minutes"],
    ["2", "1 hour"],
    ["3", "24 hours"],
  ]);
  await screen.findByRole("img", {
    name: "System Information - Traffic | Lab",
  });
  await user.selectOptions(granularity, "2");
  await waitFor(() =>
    expect(asked(sent, "get_system_health").at(-1)).toBe(
      `${API}get_system_health/ipsec-packets/2`,
    ),
  );
  // Each choice asks again, as HealthGraph.update() does.
  const logarithmic = screen.getByRole("checkbox", { name: "Logarithmic" });
  await user.click(logarithmic);
  expect(
    await screen.findByText("Bytes/Second (logarithmic scale)"),
  ).toBeInTheDocument();
  await user.click(screen.getByRole("checkbox", { name: "Stacked" }));
  await waitFor(() => expect(asked(sent, "get_system_health")).toHaveLength(4));
  // Another subject starts linear again.
  await user.selectOptions(
    screen.getByRole("combobox", { name: "Subject" }),
    "lan",
  );
  await waitFor(() => expect(logarithmic).not.toBeChecked());
});

const answer = (overrides: Partial<HealthAnswer> = {}): HealthAnswer => ({
  set: {
    count: 2,
    step_size: 60,
    data: [
      {
        key: "delay",
        values: [
          [0, 0.002],
          [60_000, null],
          [120_000, -1],
        ],
      },
      { key: "loss", values: [[0, 5]] },
    ],
  },
  title: "Quality",
  "y-axis_label": "",
  axis_formats: {},
  axis_labels: {},
  field_axes: { loss: "y1" },
  field_scales: { delay: "1000" },
  field_units: { delay: "ms", loss: "%" },
  tooltip_formats: { y: "metric" },
  ...overrides,
});

test("healthSeries and minRange read as opnsense_health.js", () => {
  const linear = healthSeries(answer(), false);
  expect(linear[0]).toMatchObject({
    label: "delay",
    axis: "y",
    unit: "ms",
    format: "metric",
  });
  expect(linear[0]?.points).toEqual([
    { x: 0, y: 2 },
    { x: 60_000, y: null },
    { x: 120_000, y: -1000 },
  ]);
  expect(linear[1]).toMatchObject({ label: "loss", axis: "y1", unit: "%" });
  expect(linear[1]?.format).toBeUndefined();
  // A log scale drops 0 and negatives.
  expect(healthSeries(answer(), true)[0]?.points.map((p) => p.y)).toEqual([
    2,
    null,
    null,
  ]);
  expect(minRange(60_000)).toBe(300_000);
  expect(minRange(300_000)).toBe(1_800_000);
  expect(minRange(3_600_000)).toBe(21_600_000);
  expect(minRange(86_400_000)).toBe(604_800_000);
  expect(minRange(86_400_001)).toBe(2_592_000_000);
});

test("Export and Reset zoom", async () => {
  serve();
  const open = vi.fn();
  vi.stubGlobal("open", open);
  const user = userEvent.setup();
  render(<DiagnosticsHealth />);
  const chart = await screen.findByRole("img", {
    name: "System Information - Traffic | Lab",
  });
  await user.click(
    screen.getByRole("button", { name: "Export current selection as CSV" }),
  );
  expect(open).toHaveBeenCalledWith(`${API}export_as_csv/ipsec-packets/0`);
  const svg = chart as unknown as SVGSVGElement;
  svg.getBoundingClientRect = () =>
    ({ left: 0, top: 0, width: 800, height: 300 }) as DOMRect;
  const before = chart.querySelector("path")?.getAttribute("d");
  fireEvent.mouseDown(svg, { clientX: 100 });
  fireEvent.mouseUp(svg, { clientX: 400 });
  await waitFor(() =>
    expect(chart.querySelector("path")?.getAttribute("d")).not.toBe(before),
  );
  await user.click(screen.getByRole("button", { name: "Reset zoom" }));
  await waitFor(() =>
    expect(chart.querySelector("path")?.getAttribute("d")).toBe(before),
  );
});

test("the Settings tab saves, applies and manages reports", async () => {
  const sent = serve();
  const user = userEvent.setup();
  render(<DiagnosticsHealth />);
  await screen.findByRole("img", {
    name: "System Information - Traffic | Lab",
  });
  await user.click(screen.getByRole("tab", { name: "Settings" }));
  expect(
    await screen.findByRole("checkbox", { name: "Enabled" }),
  ).toBeChecked();
  await user.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, `${API}reconfigure`)).toHaveLength(1),
  );
  expect(posted(sent, `${API}set`)).toHaveLength(1);
  // The collected reports, searched, and one deleted.
  await user.click(
    screen.getByRole("button", { name: "Show collected reports" }),
  );
  const dialog = await screen.findByRole("dialog", {
    name: "Collected Reports",
  });
  expect(within(dialog).getByText("lab-traffic")).toBeInTheDocument();
  await user.type(within(dialog).getByPlaceholderText("Search..."), "lan-");
  expect(within(dialog).queryByText("lab-traffic")).toBeNull();
  expect(within(dialog).getByText("lan-traffic")).toBeInTheDocument();
  const lists = asked(sent, "get_rrd_list").length;
  await user.click(
    within(dialog).getAllByRole("button", {
      name: "Delete report",
    })[1] as HTMLElement,
  );
  await waitFor(() =>
    expect(posted(sent, `${API}del_rrd/lan-traffic.rrd`)).toHaveLength(1),
  );
  expect(within(dialog).queryByText("lan-traffic")).toBeNull();
  await waitFor(() =>
    expect(asked(sent, "get_rrd_list").length).toBe(lists + 1),
  );
  await user.click(within(dialog).getByRole("button", { name: "Close" }));
  // Reset RRD data asks first.
  await user.click(screen.getByRole("button", { name: "Reset RRD data" }));
  expect(
    await screen.findByText(
      "Do you really want to reset the RRD graphs? This will erase all graph data.",
    ),
  ).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Yes" }));
  await waitFor(() => expect(posted(sent, `${API}del_rrd`)).toHaveLength(1));
});

test("with no reports the graph says so and Settings still works", async () => {
  serve({
    [`${API}get_rrd_list`]: () =>
      '{"data":[],"files":[],"interfaces":[],"result":"ok"}',
  });
  const user = userEvent.setup();
  render(<DiagnosticsHealth />);
  expect(await screen.findByText("No local data available.")).toBeVisible();
  expect(screen.queryByRole("img")).toBeNull();
  expect(screen.queryByRole("combobox", { name: "Category" })).toBeNull();
  await user.click(screen.getByRole("tab", { name: "Settings" }));
  expect(
    await screen.findByRole("checkbox", { name: "Enabled" }),
  ).toBeInTheDocument();
});

test("leaving Health drops the answer still on its way", async () => {
  let release: ((response: Response) => void) | undefined;
  serve({
    [`${API}get_system_health/*`]: () =>
      new Promise<Response>((resolve) => {
        release = resolve;
      }) as unknown as Response,
  });
  const errors = vi.spyOn(console, "error");
  const { unmount } = render(<DiagnosticsHealth />);
  await screen.findByRole("combobox", { name: "Category" });
  await waitFor(() => expect(release).toBeDefined());
  unmount();
  await act(async () => {
    release?.(
      new Response(recording("diagnostics_systemhealth_lab_0").body, {
        status: 200,
      }),
    );
    await Promise.resolve();
  });
  expect(errors).not.toHaveBeenCalled();
});

test("a slower answer for an earlier choice is dropped", async () => {
  const held = new Map<string, (response: Response) => void>();
  serve({
    [`${API}get_system_health/*`]: ({ url }) => {
      if (url.endsWith("/0"))
        return recording("diagnostics_systemhealth_lab_0").body;
      return new Promise<Response>((resolve) => {
        held.set(url.slice(-1), resolve);
      }) as unknown as Response;
    },
  });
  const user = userEvent.setup();
  render(<DiagnosticsHealth />);
  await screen.findByRole("img", {
    name: "System Information - Traffic | Lab",
  });
  const granularity = screen.getByRole("combobox", { name: "Granularity" });
  await user.selectOptions(granularity, "1");
  await user.selectOptions(granularity, "2");
  await waitFor(() => expect(held.size).toBe(2));
  const titled = (title: string) =>
    new Response(
      JSON.stringify({
        ...(JSON.parse(
          recording("diagnostics_systemhealth_lab_0").body,
        ) as object),
        title,
      }),
      { status: 200 },
    );
  await act(async () => {
    held.get("2")?.(titled("Two"));
    await Promise.resolve();
  });
  expect(await screen.findByRole("img", { name: "Two" })).toBeInTheDocument();
  await act(async () => {
    held.get("1")?.(titled("One"));
    await new Promise((resolve) => setTimeout(resolve, 10));
  });
  expect(screen.getByRole("img", { name: "Two" })).toBeInTheDocument();
  expect(screen.queryByRole("img", { name: "One" })).toBeNull();
  expect(screen.queryByRole("progressbar")).toBeNull();
});
