import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { linePath, scaleY, TimeChart, type Series } from "./TimeChart";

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
  const circles = screen
    .getByRole("img", { name: "Clients" })
    .querySelectorAll("circle");
  expect(circles).toHaveLength(1);
  const first = circles[0];
  if (!first) throw new Error("no bubble");
  await userEvent.click(first);
  expect(picked).toHaveBeenCalledWith(clients[0], clients[0]?.points[0]);
});
