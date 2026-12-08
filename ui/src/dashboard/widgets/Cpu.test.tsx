import { act, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { FakeEventSource, installEventSource } from "../../test/eventSource";
import { renderWidget } from "../../test/widget";
import { Cpu } from "./Cpu";

beforeEach(() => installEventSource());
afterEach(() => vi.unstubAllGlobals());

// The chart as its props: each series's label, colour and values, and the window.
vi.mock("../../charts/TimeChart", async (importOriginal) => {
  const actual =
    await importOriginal<typeof import("../../charts/TimeChart")>();
  return {
    ...actual,
    TimeChart: ({
      title,
      series,
      window: span,
      legend,
      readout,
    }: {
      title: string;
      series: Array<{
        label: string;
        color?: string;
        points: Array<{ y: number | null }>;
      }>;
      window?: number;
      legend?: boolean;
      readout?: boolean;
    }) => (
      <div
        role="img"
        aria-label={title}
        data-window={span}
        data-legend={String(legend ?? true)}
        data-readout={String(readout ?? false)}
      >
        {series.map((one) => (
          <span
            key={one.label}
            data-series={one.label}
            data-color={one.color}
            data-values={one.points.map((point) => point.y).join(",")}
          />
        ))}
      </div>
    ),
  };
});

const TYPE = "/api/diagnostics/cpu_usage/getcputype";
const STREAM = "/api/diagnostics/cpu_usage/stream";
const TRANSLATIONS = {
  title: "CPU",
  total: "Total",
  user: "User",
  sys: "System",
  intr: "Interrupt",
  graphs: "Graphs",
};
const answers = { [TYPE]: ["QEMU Virtual CPU (2 cores, 2 threads)"] };

function streaming(props: Parameters<typeof renderWidget>[2] = {}) {
  const drawn = renderWidget(Cpu, answers, {
    translations: TRANSLATIONS,
    config: { graphs: ["total"] },
    ...props,
  });
  const stream = FakeEventSource.instances[0] as FakeEventSource;
  expect(stream.url).toBe(STREAM);
  act(() => stream.open());
  const send = (...messages: unknown[]) =>
    act(() => {
      for (const one of messages) stream.message(one);
    });
  return { ...drawn, send };
}

const values = (name: string) => {
  const line = screen.getByRole("img", { name }).querySelector("[data-series]");
  return (line?.getAttribute("data-values") ?? "").split(",").map(Number);
};

test("the CPU type and the chosen graphs", async () => {
  const { send } = streaming({
    config: { graphs: ["sys", "total"] },
  });
  expect(
    await screen.findByText("QEMU Virtual CPU (2 cores, 2 threads)"),
  ).toBeVisible();
  send(
    { total: 12, user: 5, nice: 0, sys: 6, intr: 1, idle: 88 },
    { total: 20, user: 9, nice: 0, sys: 10, intr: 1, idle: 80 },
  );
  // Stock's order, whatever the saved order.
  expect(
    screen.getAllByRole("img").map((chart) => chart.getAttribute("aria-label")),
  ).toEqual(["Total", "System"]);
  expect(values("Total")).toEqual([12, 20]);
  expect(values("System")).toEqual([6, 10]);
  expect(screen.getByRole("img", { name: "Total" })).toHaveAttribute(
    "data-window",
    "20000",
  );
  const chart = screen.getByRole("img", { name: "Total" });
  expect(chart).toHaveAttribute("data-legend", "false");
  expect(chart).toHaveAttribute("data-readout", "true");
  const line = screen
    .getByRole("img", { name: "Total" })
    .querySelector("[data-series]");
  expect(line?.getAttribute("data-color")).toBe("#d94f00");
});

test("graphs side by side when wide", () => {
  const { redraw } = streaming({ w: 7, columns: 12 });
  const charts = screen.getByTestId("cpu-graphs");
  expect(charts).toHaveStyle({ flexDirection: "row" });
  redraw({ w: 6 });
  expect(charts).toHaveStyle({ flexDirection: "column" });
});

test("the options", () => {
  expect(Cpu.options?.(TRANSLATIONS)).toEqual({
    graphs: {
      title: "Graphs",
      type: "select_multiple",
      options: [
        { value: "total", label: "Total" },
        { value: "intr", label: "Interrupt" },
        { value: "user", label: "User" },
        { value: "sys", label: "System" },
      ],
      default: ["total"],
    },
  });
});
