import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import {
  linePath,
  metric,
  scaleY,
  steppedPath,
  TimeChart,
  type Series,
} from "./TimeChart";

const two: Series[] = [
  {
    label: "Total",
    points: [
      { x: 0, y: 0 },
      { x: 600_000, y: 10 },
    ],
  },
  {
    label: "Blocked",
    points: [
      { x: 0, y: 0 },
      { x: 600_000, y: 2 },
    ],
  },
];

test("two known series draw as two lines with a legend", () => {
  render(<TimeChart title="Queries" series={two} logarithmic={false} />);
  const chart = screen.getByRole("img", { name: "Queries" });
  const paths = chart.querySelectorAll("path");
  expect(paths).toHaveLength(2);
  // x runs from the left pad (60) to the width less the right pad (750); y from the
  // bottom (270) up to the top pad (10) at the largest value, 10.
  expect(paths[0]?.getAttribute("d")).toBe("M 60.0 270.0 L 750.0 10.0");
  expect(paths[1]?.getAttribute("d")).toBe("M 60.0 270.0 L 750.0 218.0");
  expect(screen.getByText("Total")).toBeVisible();
  expect(screen.getByText("Blocked")).toBeVisible();
});

test("a log scale puts 0.1 at the bottom and the largest value at the top", () => {
  const y = scaleY(1000, true);
  expect(y(0.1)).toBe(270);
  expect(y(1000)).toBeCloseTo(10);
  expect(y(0)).toBe(270);
});

test("a point without a value is left out of the line", () => {
  const path = linePath(
    [
      { x: 0, y: 1 },
      { x: 1, y: null },
      { x: 2, y: 3 },
    ],
    (time) => time,
    (value) => value,
  );
  expect(path).toBe("M 0.0 1.0 L 2.0 3.0");
});

test("a bubble's click names its series and point; a hidden one draws nothing", async () => {
  const picked = vi.fn();
  const clients: Series[] = [
    {
      label: "lab-host",
      points: [
        { x: 0, y: 4, r: 4, z: "192.0.2.5" },
        { x: 600_000, y: null, r: 0 },
      ],
    },
  ];
  render(
    <TimeChart
      title="Clients"
      series={clients}
      logarithmic={false}
      bubbles
      onPoint={picked}
    />,
  );
  const chart = screen.getByRole("group", { name: "Clients" });
  expect(chart.querySelectorAll("circle")).toHaveLength(1);
  // Each bubble is a button named as its tooltip, by mouse or keyboard.
  const bubble = screen.getByRole("button", {
    name: /^\d\d:\d\d lab-host: 192\.0\.2\.5 \(4\)$/,
  });
  await userEvent.click(bubble);
  expect(picked).toHaveBeenLastCalledWith(clients[0], clients[0]?.points[0]);
  bubble.focus();
  await userEvent.keyboard("{Enter}");
  expect(picked).toHaveBeenCalledTimes(2);
});

/** The chart's svg, its box `width` wide: at 800 (as drawn), client x is chart x. */
function svgOf(name: string, width = 800): SVGSVGElement {
  const svg = screen.getByRole("img", { name }) as unknown as SVGSVGElement;
  svg.getBoundingClientRect = () =>
    ({ left: 0, top: 0, width, height: 300 }) as DOMRect;
  return svg;
}

test("a second axis draws on the right with its own label", () => {
  const series: Series[] = [
    { label: "count", points: [{ x: 0, y: 5 }] },
    { label: "rate", axis: "y1", points: [{ x: 0, y: 40 }] },
  ];
  render(
    <TimeChart
      title="Axes"
      series={series}
      logarithmic={false}
      axisLabels={{ y: "Count", y1: "Rate" }}
    />,
  );
  const chart = screen.getByRole("img", { name: "Axes" });
  expect(screen.getByText("Count")).toBeInTheDocument();
  expect(screen.getByText("Rate")).toBeInTheDocument();
  const ticks = [...chart.querySelectorAll("text")].map((t) => t.textContent);
  // The left axis tops out at the y series' 5, the right one at the y1 series' 40.
  expect(ticks).toContain("5");
  expect(ticks).toContain("40");
  // Both lines reach the top: each is scaled on its own axis.
  const paths = chart.querySelectorAll("path");
  expect(paths[0]?.getAttribute("d")).toBe("M 60.0 10.0");
  expect(paths[1]?.getAttribute("d")).toBe("M 60.0 10.0");
});

test("stacked series add up", () => {
  const series: Series[] = [
    {
      label: "a",
      points: [
        { x: 0, y: 1 },
        { x: 1000, y: 1 },
      ],
    },
    {
      label: "b",
      points: [
        { x: 0, y: 2 },
        { x: 1000, y: 2 },
      ],
    },
  ];
  const { unmount } = render(
    <TimeChart title="Stack" series={series} logarithmic={false} stacked />,
  );
  let paths = screen
    .getByRole("img", { name: "Stack" })
    .querySelectorAll("path");
  // The top of the stack is 3, the axis's top; a sits at 1 of 3.
  expect(paths[1]?.getAttribute("d")).toBe("M 60.0 10.0 L 750.0 10.0");
  expect(paths[0]?.getAttribute("d")).toBe("M 60.0 183.3 L 750.0 183.3");
  unmount();
  render(<TimeChart title="Log" series={series} logarithmic stacked />);
  paths = screen.getByRole("img", { name: "Log" }).querySelectorAll("path");
  // On a log scale nothing stacks: b's 2 is the top.
  expect(paths[1]?.getAttribute("d")).toBe("M 60.0 10.0 L 750.0 10.0");
});

test("a stepped line holds each value until the next", () => {
  expect(
    steppedPath(
      [
        { x: 0, y: 1 },
        { x: 10, y: 3 },
        { x: 20, y: null },
        { x: 30, y: 2 },
      ],
      (time) => time,
      (value) => value,
    ),
  ).toBe("M 0.0 1.0 L 10.0 1.0 L 10.0 3.0 L 30.0 3.0 L 30.0 2.0");
});

test("max fixes the axis's top and window keeps the last part", () => {
  const series: Series[] = [
    {
      label: "in",
      points: [
        { x: 0, y: 100 },
        { x: 10_000, y: 50 },
        { x: 20_000, y: 500 },
      ],
    },
  ];
  render(
    <TimeChart
      title="Live"
      series={series}
      logarithmic={false}
      max={100}
      window={10_000}
    />,
  );
  const chart = screen.getByRole("img", { name: "Live" });
  // Only the last 10 s (10 000 to 20 000) are drawn; 500 is clipped to the top, 100.
  expect(chart.querySelector("path")?.getAttribute("d")).toBe(
    "M 60.0 140.0 L 750.0 10.0",
  );
});

test("dragging selects a range, narrower ones widen to minRange", () => {
  const onRange = vi.fn();
  const series: Series[] = [
    {
      label: "load",
      points: [
        { x: 0, y: 1 },
        { x: 690_000, y: 2 },
      ],
    },
  ];
  const { rerender } = render(
    <TimeChart
      title="Zoom"
      series={series}
      logarithmic={false}
      zoom={{ range: null, minRange: 100_000, onRange }}
    />,
  );
  // The plot runs from x 60 (time 0) to 750 (690 000): one unit is 1000 ms.
  let svg = svgOf("Zoom");
  fireEvent.mouseDown(svg, { clientX: 160 });
  fireEvent.mouseUp(svg, { clientX: 460 });
  expect(onRange).toHaveBeenLastCalledWith([100_000, 400_000]);
  fireEvent.mouseDown(svg, { clientX: 400 });
  fireEvent.mouseUp(svg, { clientX: 420 });
  expect(onRange).toHaveBeenLastCalledWith([300_000, 400_000]);
  rerender(
    <TimeChart
      title="Zoom"
      series={series}
      logarithmic={false}
      zoom={{ range: [100_000, 400_000], minRange: 100_000, onRange }}
    />,
  );
  svg = svgOf("Zoom");
  // Neither point is inside the range: nothing is drawn.
  expect(svg.querySelector("path")?.getAttribute("d")).toBe("");
});

test("in a box wider than the drawing, the mouse picks the time under it", () => {
  // The drawing keeps its shape (800 by 300), centered in a 1600 px box: it starts at 400.
  const onRange = vi.fn();
  const series: Series[] = [
    {
      label: "a",
      points: [
        { x: 0, y: 1 },
        { x: 690_000, y: 2 },
      ],
    },
  ];
  render(
    <TimeChart
      title="Wide"
      series={series}
      logarithmic={false}
      zoom={{ range: null, minRange: 100_000, onRange }}
    />,
  );
  const svg = svgOf("Wide", 1600);
  fireEvent.mouseDown(svg, { clientX: 400 + 160 });
  fireEvent.mouseUp(svg, { clientX: 400 + 460 });
  expect(onRange).toHaveBeenLastCalledWith([100_000, 400_000]);
});

test("the chart draws as wide as its box", () => {
  // The svg measured 1490 px wide: the plot runs from x 60 to 1430, 2 px a second here.
  class Observer {
    constructor(private readonly report: ResizeObserverCallback) {}
    observe(target: Element) {
      this.report(
        [
          {
            target,
            contentRect: { width: 1490 },
          } as unknown as ResizeObserverEntry,
        ],
        this,
      );
    }
    disconnect() {}
    unobserve() {}
  }
  vi.stubGlobal("ResizeObserver", Observer);
  const onRange = vi.fn();
  const series: Series[] = [
    {
      label: "a",
      points: [
        { x: 0, y: 1 },
        { x: 690_000, y: 2 },
      ],
    },
  ];
  render(
    <TimeChart
      title="Full"
      series={series}
      logarithmic={false}
      zoom={{ range: null, minRange: 100_000, onRange }}
    />,
  );
  const svg = svgOf("Full", 1490);
  expect(svg).toHaveAttribute("viewBox", "0 0 1490 300");
  fireEvent.mouseDown(svg, { clientX: 260 });
  fireEvent.mouseUp(svg, { clientX: 860 });
  expect(onRange).toHaveBeenLastCalledWith([100_000, 400_000]);
});

test("the readout lists every series at the hovered time", () => {
  const series: Series[] = [
    {
      label: "user",
      unit: "%",
      points: [
        { x: 0, y: 12 },
        { x: 690_000, y: 30 },
      ],
    },
    {
      label: "traffic",
      unit: "bytes",
      format: "metric",
      points: [
        { x: 0, y: 1500 },
        { x: 690_000, y: 2 },
      ],
    },
  ];
  render(
    <TimeChart title="Read" series={series} logarithmic={false} readout />,
  );
  const svg = svgOf("Read");
  fireEvent.mouseMove(svg, { clientX: 70 });
  expect(screen.getByText("user: 12%")).toBeInTheDocument();
  expect(screen.getByText("traffic: 2 K bytes")).toBeInTheDocument();
  fireEvent.mouseLeave(svg);
  expect(screen.queryByText("user: 12%")).toBeNull();
});

test("metric() reads as HealthGraph's", () => {
  expect(metric(999)).toBe("999");
  expect(metric(0.12345)).toBe("0.123");
  expect(metric(1.6)).toBe("2");
  // byteFormat(1500, 0, true).trim(): 1.5 K rounded.
  expect(metric(1500)).toBe("2 K");
  expect(metric(2_500_000)).toBe("3 M");
  // Stock's byteFormat() takes the log of a negative (NaN); ferrowall keeps the sign.
  expect(metric(-2500)).toBe("-3 K");
});

test("a chart can be shorter", () => {
  render(
    <TimeChart
      title="Short"
      series={[
        {
          label: "cpu",
          points: [
            { x: 0, y: 0 },
            { x: 1000, y: 10 },
          ],
        },
      ]}
      logarithmic={false}
      height={120}
    />,
  );
  const chart = screen.getByRole("img", { name: "Short" });
  expect(chart).toHaveAttribute("viewBox", "0 0 800 120");
  // The plot's bottom (the x axis) moves up with it: 120 less the 30 px of time labels.
  expect(chart.querySelector("line")).toHaveAttribute("y1", "90");
  expect(scaleY(10, false, 120)(10)).toBe(10);
});

test("the legend can be left off", () => {
  render(
    <TimeChart
      title="Quiet"
      series={[
        {
          label: "lan-series",
          points: [
            { x: 0, y: 1 },
            { x: 1000, y: 2 },
          ],
        },
      ]}
      logarithmic={false}
      legend={false}
    />,
  );
  expect(screen.getByRole("img", { name: "Quiet" })).toBeInTheDocument();
  expect(screen.queryByText("lan-series")).toBeNull();
});

test("the axis text takes the page's text colour, so it reads in dark mode too", () => {
  const series: Series[] = [
    {
      label: "count",
      points: [
        { x: 0, y: 5 },
        { x: 60, y: 7 },
      ],
    },
    { label: "rate", axis: "y1", points: [{ x: 0, y: 40 }] },
  ];
  render(
    <TimeChart
      title="Axes"
      series={series}
      logarithmic={false}
      axisLabels={{ y: "Count", y1: "Rate" }}
    />,
  );
  const texts = [
    ...screen.getByRole("img", { name: "Axes" }).querySelectorAll("text"),
  ];
  expect(texts.length).toBeGreaterThan(4);
  for (const text of texts)
    expect(text).toHaveAttribute("fill", "currentColor");
});

test("a long legend wraps instead of running past the chart", () => {
  render(<TimeChart title="Queries" series={two} logarithmic={false} />);
  const legend = screen.getByText("Total").closest("div")?.parentElement;
  if (!legend) throw new Error("no legend");
  const style = getComputedStyle(legend);
  expect(style.flexWrap).toBe("wrap");
  // Gaps, not margins: margins between wrapped rows would misplace them.
  expect(style.columnGap).not.toBe("");
  expect(style.columnGap).not.toBe("normal");
});
