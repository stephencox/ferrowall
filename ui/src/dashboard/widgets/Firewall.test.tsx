import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { FakeEventSource, installEventSource } from "../../test/eventSource";
import { renderWidget } from "../../test/widget";
import { Firewall, ruleColor } from "./Firewall";

beforeEach(() => installEventSource());
afterEach(() => vi.unstubAllGlobals());

const NAMES = "/api/diagnostics/interface/get_interface_names";
const STREAM = "/api/diagnostics/firewall/stream_log";
const TRANSLATIONS = {
  title: "Firewall",
  action: "Action",
  time: "Time",
  interface: "Interface",
  source: "Source",
  destination: "Destination",
  port: "Port",
  matchedrule: "Matched rule",
  click: "Click to track this rule in Live View",
  label: "Label",
  count: "Count",
  livelog: "Live Log",
  events: "Events",
  nodata: "Waiting for data",
  colorscheme: "Color scheme",
  contrast: "High contrast",
  semantic: "Semantic groups",
};
const answers = { [NAMES]: { vtnet0: "LAN", lo0: "Loopback" } };

let sequence = 0;
const event = (rid: string, more: Record<string, unknown> = {}) => {
  sequence += 1;
  return {
    __timestamp__: "2026-12-08T10:15:00",
    rid,
    rulenr: "7",
    label: `rule ${rid}`,
    action: "pass",
    interface: "vtnet0",
    src: `10.0.0.${sequence}`,
    dst: "192.0.2.1",
    dstport: "443",
    counter: 1,
    ...more,
  };
};

async function streaming(width = 800, config: Record<string, unknown> = {}) {
  const drawn = renderWidget(Firewall, answers, {
    translations: TRANSLATIONS,
    width,
    config,
  });
  await vi.waitFor(() => expect(FakeEventSource.instances).toHaveLength(1));
  const stream = FakeEventSource.instances[0] as FakeEventSource;
  expect(stream.url).toBe(STREAM);
  act(() => stream.open());
  const send = (...events: unknown[]) =>
    act(() => {
      for (const one of events) stream.message(one);
    });
  return { ...drawn, stream, send };
}

const tables = () => screen.getAllByRole("table");
const bodyRows = (table: HTMLElement) =>
  within(table).getAllByRole("row").slice(1);

test("the live log, newest first, five rows", async () => {
  const { send } = await streaming();
  expect(screen.getByText("Live Log")).toBeVisible();
  send(
    ...["a", "b", "c", "d", "e", "f"].map((rid) => event(rid)),
    event("g", {
      action: "block",
      interface: "em9",
      dstport: undefined,
      label: "",
    }),
  );
  const [log] = tables();
  const rows = bodyRows(log as HTMLElement);
  expect(rows).toHaveLength(5);
  const newest = rows[0] as HTMLElement;
  const cells = within(newest).getAllByRole("cell");
  const time = new Intl.DateTimeFormat(undefined, {
    hour: "numeric",
    minute: "numeric",
  }).format(new Date("2026-12-08T10:15:00"));
  expect(cells.map((cell) => cell.textContent)).toEqual([
    "block",
    time,
    "em9",
    "10.0.0.7",
    "192.0.2.1",
    "",
  ]);
  const link = within(cells[0] as HTMLElement).getByRole("link", {
    name: "block",
  });
  expect(link).toHaveAttribute(
    "href",
    "/ui/diagnostics/firewall/log#field=rid&operator=%3D&value=g",
  );
  expect(link).toHaveAttribute("target", "_blank");
  expect(link).toHaveAttribute(
    "title",
    "Matched rule: @7 — Click to track this rule in Live View",
  );
  const older = within(rows[1] as HTMLElement).getAllByRole("cell");
  expect(older.map((cell) => cell.textContent)).toEqual([
    "pass",
    time,
    "LAN",
    "10.0.0.6",
    "192.0.2.1",
    "443",
  ]);
  expect(
    within(older[0] as HTMLElement).getByRole("link", { name: "pass" }),
  ).toHaveAttribute(
    "title",
    "Matched rule: @7 Label: rule f — Click to track this rule in Live View",
  );
});

test("the events table keeps the five busiest rules", async () => {
  const { send } = await streaming();
  expect(screen.getByText("Events")).toBeVisible();
  send(
    ...[9, 1, 7, 3, 5, 2].map((counter, index) =>
      event(`r${index}`, { counter }),
    ),
  );
  const events = tables()[1] as HTMLElement;
  const read = () =>
    bodyRows(events).map((row) =>
      within(row)
        .getAllByRole("cell")
        .map((cell) => cell.textContent),
    );
  expect(read()).toEqual([
    ["rule r0", "9"],
    ["rule r2", "7"],
    ["rule r4", "5"],
    ["rule r3", "3"],
    ["rule r5", "2"],
  ]);
  send(event("r5", { counter: 8 }));
  expect(read()).toEqual([
    ["rule r0", "9"],
    ["rule r5", "8"],
    ["rule r2", "7"],
    ["rule r4", "5"],
    ["rule r3", "3"],
  ]);
});

test("a rule's label is text", async () => {
  const { send } = await streaming();
  send(event("x", { label: "a&amp;b &lt;x&gt;" }));
  const events = tables()[1] as HTMLElement;
  expect(within(events).getByText("a&b <x>")).toBeVisible();
  expect(events.querySelector("x")).toBeNull();
});

test("narrower, a doughnut of the rules", async () => {
  const opened = vi.fn();
  vi.stubGlobal("open", opened);
  const { send } = await streaming(699);
  expect(screen.queryByRole("table")).toBeNull();
  expect(screen.getByText("Waiting for data...")).toBeVisible();
  send(
    ...Array.from({ length: 12 }, (_, index) =>
      event(`q${index}`, { counter: index + 1 }),
    ),
  );
  const chart = screen.getByRole("group", { name: "Firewall" });
  const slices = chart.querySelectorAll("path");
  expect(slices).toHaveLength(12);
  expect(slices[0]?.querySelector("title")).toHaveTextContent(
    "rule q0 (LAN): 1",
  );
  expect(screen.getAllByText(/^rule q\d+ \(LAN\) \(/)).toHaveLength(10);
  expect(document.querySelectorAll("svg text")).toHaveLength(0);
  await userEvent.click(
    screen.getByRole("button", { name: "rule q3 (LAN): 4" }),
  );
  expect(opened).toHaveBeenCalledWith(
    "/ui/diagnostics/firewall/log#field=rid&operator=%3D&value=q3",
  );
});

test("the colour schemes", () => {
  expect(ruleColor("contrast", "block", "0123456789abcdef", 3)).toBe("#d62728");
  expect(ruleColor("semantic", "block", "0123456789abcdef", 0)).toBe("#b42122");
  expect(ruleColor("semantic", "pass", "fedcba9876543210", 0)).toBe("#217a21");
  expect(Firewall.options?.(TRANSLATIONS)).toEqual({
    colorscheme: {
      title: "Color scheme",
      type: "select",
      options: [
        { value: "contrast", label: "High contrast" },
        { value: "semantic", label: "Semantic groups" },
      ],
      default: "contrast",
    },
  });
});

test("a binat event shows the nat icon", async () => {
  const { send } = await streaming();
  send(event("n", { action: "binat" }));
  const [log] = tables();
  const first = bodyRows(log as HTMLElement)[0] as HTMLElement;
  expect(within(first).getByRole("link", { name: "binat" })).toBeVisible();
  expect(first.textContent).not.toContain("undefined");
});
