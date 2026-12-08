import { act, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { CLASSIC_TEN } from "../../charts/TimeChart";
import { FakeEventSource, installEventSource } from "../../test/eventSource";
import { renderWidget } from "../../test/widget";
import { Traffic } from "./Traffic";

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

const STREAM = "/api/diagnostics/traffic/stream/1";
const TRANSLATIONS = {
  title: "Traffic Graph",
  trafficin: "Traffic In",
  trafficout: "Traffic Out",
  interfaces: "Interfaces",
};

const message = (time: number, bytes: Record<string, [number, number]>) => ({
  time,
  interfaces: Object.fromEntries(
    Object.entries(bytes).map(([key, [inbytes, outbytes]]) => [
      key,
      { name: key.toUpperCase(), inbytes, outbytes },
    ]),
  ),
});

/** Each chart's series, by its legend: their colours and points' values. */
function series(name: string) {
  const chart = screen.getByRole("img", { name });
  return [...chart.querySelectorAll("[data-series]")].map((line) => ({
    label: line.getAttribute("data-series"),
    color: line.getAttribute("data-color"),
    values: (line.getAttribute("data-values") ?? "")
      .split(",")
      .filter(Boolean)
      .map(Number),
  }));
}

function streaming(config: Record<string, unknown> = {}) {
  renderWidget(Traffic, {}, { translations: TRANSLATIONS, config });
  const stream = FakeEventSource.instances[0] as FakeEventSource;
  expect(stream.url).toBe(STREAM);
  act(() => stream.open());
  return (...messages: unknown[]) =>
    act(() => {
      for (const one of messages) stream.message(one);
    });
}

test("in and out, per chosen interface", () => {
  const send = streaming();
  send(
    message(100, { lan: [1000, 2000], wan: [10, 20], opt1: [5, 5] }),
    message(102, { lan: [1000, 2000], wan: [10, 20], opt1: [5, 5] }),
    message(103, { lan: [250, 0], wan: [10, 20], opt1: [5, 5] }),
  );
  expect(screen.getByText("Traffic In")).toBeVisible();
  expect(screen.getByText("Traffic Out")).toBeVisible();
  // The first message only starts each interface's clock: 2 s, then 1 s, × 8 bits.
  expect(series("Traffic In")).toEqual([
    { label: "LAN", color: CLASSIC_TEN[0], values: [4000, 2000] },
    { label: "WAN", color: CLASSIC_TEN[1], values: [40, 80] },
  ]);
  expect(series("Traffic Out")).toEqual([
    { label: "LAN", color: CLASSIC_TEN[0], values: [8000, 0] },
    { label: "WAN", color: CLASSIC_TEN[1], values: [80, 160] },
  ]);
  expect(Traffic.optionsFrom).toBe("/api/diagnostics/traffic/interface");
  expect(screen.getByRole("img", { name: "Traffic In" })).toHaveAttribute(
    "data-window",
    "20000",
  );
  // No legend, as stock's; hovering reads every line's value, as its tooltip.
  const chart = screen.getByRole("img", { name: "Traffic In" });
  expect(chart).toHaveAttribute("data-legend", "false");
  expect(chart).toHaveAttribute("data-readout", "true");
});

test("lan and wan by default; the options list every interface", () => {
  const answer = {
    interfaces: {
      lan: { name: "LAN" },
      wan: { name: "WAN" },
      opt1: { name: "DMZ" },
    },
  };
  expect(Traffic.options?.(TRANSLATIONS, answer)).toEqual({
    interfaces: {
      title: "Interfaces",
      type: "select_multiple",
      options: [
        { value: "lan", label: "LAN" },
        { value: "wan", label: "WAN" },
        { value: "opt1", label: "DMZ" },
      ],
      default: ["lan", "wan"],
    },
  });
});

test("a saved choice draws only those", () => {
  const send = streaming({ interfaces: ["opt1"] });
  send(
    message(100, { lan: [1, 1], opt1: [5, 5] }),
    message(101, { lan: [1, 1], opt1: [5, 5] }),
  );
  expect(series("Traffic In")).toEqual([
    { label: "OPT1", color: CLASSIC_TEN[1], values: [40] },
  ]);
});
