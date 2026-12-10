import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { arcPath, PieChart, type Slice } from "./PieChart";

const format = (value: number) => `${value} B`;

const slices = (chart: HTMLElement) =>
  [...chart.querySelectorAll("path")].map((path) => path.getAttribute("d"));

test("slices take their share of the circle", () => {
  // A quarter from 12 o'clock, clockwise: outer arc out, inner arc back.
  expect(arcPath(0, Math.PI / 2, 100, 50)).toBe(
    "M 0.0 -100.0 A 100 100 0 0 1 100.0 0.0 L 50.0 0.0 A 50 50 0 0 0 0.0 -50.0 Z",
  );
  // More than half a circle takes the large arc.
  expect(arcPath(0, (3 * Math.PI) / 2, 100, 50)).toContain("A 100 100 0 1 1");
  render(
    <PieChart
      title="Ports"
      slices={[
        { label: "https", value: 1 },
        { label: "smtp", value: 1 },
        { label: "domain", value: 2 },
      ]}
      format={format}
      empty="No data"
    />,
  );
  const drawn = slices(screen.getByRole("img", { name: "Ports" }));
  expect(drawn).toEqual([
    arcPath(0, Math.PI / 2, 100, 50),
    arcPath(Math.PI / 2, Math.PI, 100, 50),
    arcPath(Math.PI, 2 * Math.PI, 100, 50),
  ]);
});

test("each slice is named in the legend and its title, a click picks it", async () => {
  const picked = vi.fn();
  const two: Slice[] = [
    { label: "10.0.3.10", value: 1890000 },
    { label: "192.0.2.80", value: 1800000 },
  ];
  render(
    <PieChart
      title="Sources"
      slices={two}
      format={format}
      onSlice={picked}
      empty="No data"
    />,
  );
  expect(screen.getByText("10.0.3.10 (1890000 B)")).toBeInTheDocument();
  const chart = screen.getByRole("group", { name: "Sources" });
  const second = chart.querySelectorAll("path")[1] as SVGPathElement;
  expect(second.querySelector("title")).toHaveTextContent(
    "192.0.2.80: 1800000 B",
  );
  await userEvent.click(
    screen.getByRole("button", { name: "192.0.2.80: 1800000 B" }),
  );
  expect(picked).toHaveBeenCalledWith(two[1]);
});

test("an empty pie draws nothing and says so", () => {
  const { rerender } = render(
    <PieChart title="Ports" slices={[]} format={format} empty="No data" />,
  );
  expect(screen.getByText("No data")).toBeInTheDocument();
  expect(document.querySelectorAll("path")).toHaveLength(0);
  rerender(
    <PieChart
      title="Ports"
      slices={[{ label: "https", value: 0 }]}
      format={format}
      empty="No data"
    />,
  );
  expect(screen.getByText("No data")).toBeInTheDocument();
  expect(document.querySelectorAll("path")).toHaveLength(0);
});

test("one slice is a whole ring", () => {
  render(
    <PieChart
      title="Ports"
      slices={[{ label: "https", value: 5 }]}
      format={format}
      empty="No data"
    />,
  );
  const [ring] = slices(screen.getByRole("img", { name: "Ports" }));
  // Two half arcs outside and two inside: an arc from a point to itself draws nothing.
  expect(ring?.match(/ A /g)).toHaveLength(4);
});

test("slices of at least 5 % show their share on the ring", () => {
  render(
    <PieChart
      title="Ports"
      slices={[
        { label: "https", value: 1 },
        { label: "smtp", value: 3 },
        { label: "tiny", value: 0.1 },
      ]}
      format={format}
      empty="No data"
    />,
  );
  const ring = [...document.querySelectorAll("svg text")].map(
    (label) => label.textContent,
  );
  // nv.d3's labelType("percent") with labelThreshold(.05): whole percents.
  expect(ring).toEqual(["24%", "73%"]);
});

test("the legend can be limited", () => {
  render(
    <PieChart
      title="Rules"
      slices={Array.from({ length: 12 }, (_, index) => ({
        label: `rule ${index}`,
        value: index + 1,
      }))}
      format={format}
      empty="No data"
      legendLimit={10}
    />,
  );
  // The ten largest, in the slices' order: rules 2 to 11.
  const named = screen
    .getAllByText(/^rule \d+ \(/)
    .map((label) => label.textContent);
  expect(named).toEqual(
    Array.from({ length: 10 }, (_, index) => {
      const rule = index + 2;
      return `rule ${rule} (${rule + 1} B)`;
    }),
  );
  // Every slice is still drawn.
  expect(
    screen.getByRole("img", { name: "Rules" }).querySelectorAll("path"),
  ).toHaveLength(12);
});

test("percentages can be left off", () => {
  render(
    <PieChart
      title="Ports"
      slices={[
        { label: "https", value: 1 },
        { label: "smtp", value: 3 },
      ]}
      format={format}
      empty="No data"
      percentages={false}
    />,
  );
  expect(document.querySelectorAll("svg text")).toHaveLength(0);
});

test("with an action, each slice is a button named as its tooltip, by mouse or keyboard", async () => {
  const picked = vi.fn();
  const parts: Slice[] = [
    { label: "https", value: 3 },
    { label: "ssh", value: 1 },
  ];
  render(
    <PieChart
      title="Ports"
      slices={parts}
      format={format}
      onSlice={picked}
      empty="No data"
    />,
  );
  // A chart one can act on is a group of controls, not a picture.
  expect(screen.queryByRole("img", { name: "Ports" })).toBeNull();
  expect(screen.getByRole("group", { name: "Ports" })).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "ssh: 1 B" }));
  expect(picked).toHaveBeenLastCalledWith(parts[1]);
  screen.getByRole("button", { name: "https: 3 B" }).focus();
  await userEvent.keyboard("{Enter}");
  expect(picked).toHaveBeenLastCalledWith(parts[0]);
  expect(picked).toHaveBeenCalledTimes(2);
});

test("without an action, the chart is a picture with no buttons", () => {
  render(
    <PieChart
      title="Ports"
      slices={[{ label: "https", value: 3 }]}
      format={format}
      empty="No data"
    />,
  );
  expect(screen.getByRole("img", { name: "Ports" })).toBeInTheDocument();
  expect(screen.queryAllByRole("button")).toHaveLength(0);
});
