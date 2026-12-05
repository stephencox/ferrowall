import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { answer } from "../../test/recorded";
import {
  DiagnosticsTraffic,
  rates,
  talkers,
  type Talker,
  type TopAnswer,
  type TrafficAnswer,
} from "./traffic";

const INTERFACE = "/api/diagnostics/traffic/interface";
const TOP = "/api/diagnostics/traffic/top/";

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  window.localStorage.clear();
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** fetch() answered by `reply` (which may hold its answer back), every URL asked kept. */
function serve(reply: (url: string) => Promise<Response> | Response): string[] {
  const asked: string[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn((url: string) => {
      asked.push(url);
      return Promise.resolve(reply(url));
    }),
  );
  return asked;
}

const recorded = (url: string) =>
  url === INTERFACE
    ? answer("diagnostics_traffic_interface")
    : answer("diagnostics_traffic_top_lan");

const interfaces = () => screen.getByRole("listbox", { name: "Interfaces" });
const lan = () => within(interfaces()).getByRole("option", { name: "LAN" });

const count = (asked: string[], prefix: string) =>
  asked.filter((url) => url.startsWith(prefix)).length;

const traffic = (time: number, received: number): TrafficAnswer => ({
  interfaces: {
    lan: { name: "LAN", "bytes received": String(received) },
  },
  time,
});

test("the rate uses the box's time between answers", () => {
  const found = rates(
    traffic(100.0, 1000),
    traffic(102.0, 3000),
    "bytes received",
  );
  expect(found.get("lan")).toBe(8000);
  // An interface the first answer didn't have has no rate yet.
  const later: TrafficAnswer = {
    interfaces: { ...traffic(102, 3000).interfaces, opt1: { name: "OPT1" } },
    time: 102,
  };
  expect(rates(traffic(100, 1000), later, "bytes received").has("opt1")).toBe(
    false,
  );
});

test("the graphs plot the selected interfaces", async () => {
  const asked = serve(recorded);
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(<DiagnosticsTraffic />);
  for (const name of [
    "In (bps)",
    "Out (bps)",
    "Top hosts in (bps)",
    "Top hosts out (bps)",
  ])
    expect(await screen.findByRole("img", { name })).toBeInTheDocument();
  // No stored choice: lan (and wan, which this box hasn't) is shown.
  expect(lan()).toHaveProperty("selected", true);
  const before = count(asked, INTERFACE);
  await act(() => vi.advanceTimersByTimeAsync(2_000));
  expect(count(asked, INTERFACE)).toBe(before + 1);
  const interval = screen.getByRole("combobox", { name: "Interval" });
  expect(
    within(interval)
      .getAllByRole("option")
      .map((option) => option.textContent),
  ).toEqual([
    "500 Milliseconds",
    "1 Second",
    "2 Seconds",
    "5 Seconds",
    "10 Seconds",
  ]);
  await user.selectOptions(interval, "5000");
  expect(window.localStorage.getItem("api.diagnostics.traffic.interval")).toBe(
    "5000",
  );
  const maxIn = screen.getByRole("combobox", { name: "Max in" });
  const options = within(maxIn).getAllByRole("option");
  expect(options[0]).toHaveTextContent("Auto in");
  expect(options.at(-1)).toHaveTextContent("100 Gbps");
  await user.selectOptions(maxIn, "1000000000");
  expect(
    window.localStorage.getItem("api.diagnostics.traffic.max_in_bps"),
  ).toBe("1000000000");
  expect(
    within(screen.getByRole("combobox", { name: "Max out" })).getAllByRole(
      "option",
    )[0],
  ).toHaveTextContent("Auto out");
  await user.deselectOptions(interfaces(), "lan");
  expect(window.localStorage.getItem("api.diagnostics.traffic.interface")).toBe(
    "",
  );
});

test("a slow top answer is never asked twice at once", async () => {
  let release: ((response: Response) => void) | undefined;
  let failing = false;
  const asked = serve((url) => {
    if (url === INTERFACE) return answer("diagnostics_traffic_interface");
    if (failing) return new Response("", { status: 500 });
    return new Promise<Response>((resolve) => {
      release = resolve;
    });
  });
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(<DiagnosticsTraffic />);
  await screen.findByRole("img", { name: "Top hosts in (bps)" });
  await act(() => vi.advanceTimersByTimeAsync(10_000));
  expect(count(asked, TOP)).toBe(1);
  expect(asked.find((url) => url.startsWith(TOP))).toBe(`${TOP}lan`);
  // Answered: asked again at once.
  failing = true;
  await act(async () => {
    release?.(answer("diagnostics_traffic_top_lan"));
    await vi.advanceTimersByTimeAsync(0);
  });
  expect(count(asked, TOP)).toBe(2);
  // That one failed: asked again only after the interval (2 s).
  await act(() => vi.advanceTimersByTimeAsync(1_000));
  expect(count(asked, TOP)).toBe(2);
  await act(() => vi.advanceTimersByTimeAsync(1_000));
  expect(count(asked, TOP)).toBe(3);
  // No interface selected: not asked any more.
  await user.deselectOptions(interfaces(), "lan");
  const now = count(asked, TOP);
  await act(() => vi.advanceTimersByTimeAsync(10_000));
  expect(count(asked, TOP)).toBe(now);
});

const top = (
  records: Array<Partial<TopAnswer[string]["records"][number]>>,
): TopAnswer => ({
  lan: {
    records: records.map((record) => ({ address: "192.0.2.1", ...record })),
  },
});

test("Top talkers keeps, sums and sorts rows as traffic.volt", () => {
  const first = talkers(
    [],
    top([
      {
        address: "192.0.2.1",
        rname: "one.lab",
        rate_in: "8.0 Kb",
        rate_out: "1.0 Kb",
        rate_bits_in: 8000,
        rate_bits_out: 1000,
        cumulative_bytes_in: 1000,
        cumulative_bytes_out: 100,
      },
      {
        address: "192.0.2.2",
        rate_in: "16.0 Kb",
        rate_out: "0 b",
        rate_bits_in: 16000,
        rate_bits_out: 0,
        cumulative_bytes_in: 2000,
        cumulative_bytes_out: 0,
      },
    ]),
    100_000,
    ["lan"],
  );
  // The busiest (in + out) first: stock sorts by last seen only (bug list row 122).
  expect(first.map((row) => row.address)).toEqual(["192.0.2.2", "192.0.2.1"]);
  const second = talkers(
    first,
    top([
      {
        address: "192.0.2.1",
        rate_in: "4.0 Kb",
        rate_out: "1.0 Kb",
        rate_bits_in: 4000,
        rate_bits_out: 1000,
        cumulative_bytes_in: 500,
        cumulative_bytes_out: 50,
      },
    ]),
    102_000,
    ["lan"],
  );
  const one = second.find((row) => row.address === "192.0.2.1") as Talker;
  // Totals add up; the max keeps the highest rate.
  expect(one.totalIn).toBe(1500);
  expect(one.totalOut).toBe(150);
  expect(one.rateIn).toBe("4.0 Kb");
  expect(one.maxInText).toBe("8.0 Kb");
  // A row missing from this answer shows 0b now.
  const two = second.find((row) => row.address === "192.0.2.2") as Talker;
  expect(two.rateIn).toBe("0b");
  expect(two.maxInText).toBe("16.0 Kb");
  expect(second.map((row) => row.address)).toEqual(["192.0.2.1", "192.0.2.2"]);
  // Unseen for 120 s: gone; a deselected interface's rows: gone.
  expect(talkers(second, {}, 222_001, ["lan"])).toHaveLength(1);
  expect(talkers(second, {}, 103_000, [])).toHaveLength(0);
});

test("the Top talkers tab shows the table's columns and names", async () => {
  serve(recorded);
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(<DiagnosticsTraffic />);
  await user.click(await screen.findByRole("tab", { name: "Top talkers" }));
  const table = await screen.findByRole("table");
  expect(
    within(table)
      .getAllByRole("columnheader")
      .map((cell) => cell.textContent),
  ).toEqual([
    "",
    "Address",
    "In (bps)",
    "Out (bps)",
    "In max(bps)",
    "Out max(bps)",
    "Total In",
    "Total Out",
    "Timestamp",
  ]);
  // The recorded host has no name: its address alone.
  expect(await within(table).findByText("199.7.91.13")).toBeInTheDocument();
});

test("stored choices that don't fit fall back", async () => {
  window.localStorage.setItem("api.diagnostics.traffic.interface", "gone");
  window.localStorage.setItem("api.diagnostics.traffic.interval", "99999");
  let asked = serve(recorded);
  const { unmount } = render(<DiagnosticsTraffic />);
  await screen.findByRole("img", { name: "In (bps)" });
  expect(lan()).toHaveProperty("selected", false);
  expect(screen.getByRole("combobox", { name: "Interval" })).toHaveValue(
    "2000",
  );
  await act(() => vi.advanceTimersByTimeAsync(5_000));
  expect(count(asked, TOP)).toBe(0);
  unmount();
  vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
    throw new Error("storage refused");
  });
  asked = serve(recorded);
  render(<DiagnosticsTraffic />);
  await screen.findByRole("img", { name: "In (bps)" });
  expect(lan()).toHaveProperty("selected", true);
  expect(screen.getByRole("combobox", { name: "Interval" })).toHaveValue(
    "2000",
  );
  expect(count(asked, INTERFACE)).toBeGreaterThan(0);
});

test("leaving Traffic stops both pollers, even with a top call in flight", async () => {
  let release: ((response: Response) => void) | undefined;
  const asked = serve((url) => {
    if (url === INTERFACE) return answer("diagnostics_traffic_interface");
    return new Promise<Response>((resolve) => {
      release = resolve;
    });
  });
  const errors = vi.spyOn(console, "error");
  const { unmount } = render(<DiagnosticsTraffic />);
  await screen.findByRole("img", { name: "In (bps)" });
  await act(() => vi.advanceTimersByTimeAsync(100));
  expect(count(asked, TOP)).toBe(1);
  unmount();
  const after = asked.length;
  await act(async () => {
    release?.(answer("diagnostics_traffic_top_lan"));
    await vi.advanceTimersByTimeAsync(20_000);
  });
  expect(asked.length).toBe(after);
  expect(errors).not.toHaveBeenCalled();
});

test("both rate charts plot a point for every answer after the first", async () => {
  let poll = 0;
  serve((url) => {
    if (url !== INTERFACE) return answer("diagnostics_traffic_top_lan");
    poll += 1;
    const body: TrafficAnswer = {
      interfaces: {
        lan: {
          name: "LAN",
          "bytes received": String(1000 * poll),
          "bytes transmitted": String(500 * poll),
        },
      },
      time: 100 + 2 * poll,
    };
    return new Response(JSON.stringify(body), { status: 200 });
  });
  render(<DiagnosticsTraffic />);
  const rx = await screen.findByRole("img", { name: "In (bps)" });
  const tx = screen.getByRole("img", { name: "Out (bps)" });
  await act(() => vi.advanceTimersByTimeAsync(6_000));
  // Four answers after the first, two seconds apart each: 4000 and 2000 bps.
  const points = (chart: HTMLElement) =>
    (chart.querySelector("path")?.getAttribute("d") ?? "").split(/[ML]/)
      .length - 1;
  expect(points(rx)).toBeGreaterThanOrEqual(3);
  expect(points(tx)).toBe(points(rx));
});

test("a quick top answer is asked again after 2 s whatever the interval", async () => {
  window.localStorage.setItem("api.diagnostics.traffic.interval", "10000");
  const asked = serve(recorded);
  render(<DiagnosticsTraffic />);
  await screen.findByRole("img", { name: "Top hosts in (bps)" });
  await act(() => vi.advanceTimersByTimeAsync(100));
  const first = count(asked, TOP);
  // Stock asks again at once and iftop's two seconds pace it; an instant answer waits
  // out those two seconds, not the 10 s interval.
  await act(() => vi.advanceTimersByTimeAsync(10_000));
  expect(count(asked, TOP) - first).toBe(5);
});
