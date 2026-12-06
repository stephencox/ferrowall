import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { GaugeWidget, share } from "./GaugeWidget";

test("the gauge draws its segments over the top half, named, with its texts", () => {
  render(
    <GaugeWidget
      label="Memory"
      data={[25, 75]}
      labels={["Used", "Free"]}
      secondary="1 GB / 4 GB"
    />,
  );
  const gauge = screen.getByRole("img", { name: "Memory" });
  const paths = [...gauge.querySelectorAll("path")];
  expect(paths.map((path) => path.querySelector("title")?.textContent)).toEqual(
    ["Used: 25", "Free: 75"],
  );
  expect(paths.map((path) => path.getAttribute("fill"))).toEqual([
    "#D94F00",
    "#E5E5E5",
  ]);
  // From 9 o'clock: the first quarter of the half ends at 45° up-left.
  expect(paths[0]?.getAttribute("d")).toMatch(
    /^M -100\.0 0\.0 A 100 100 0 0 1 -70\.7 -70\.7 /,
  );
  expect(screen.getByText("25.00%")).toBeVisible();
  expect(screen.getByText("1 GB / 4 GB")).toBeVisible();
});

test("the primary text is the first segment's share of the first two", () => {
  expect(share([1, 3, 100])).toBe("25.00%");
  expect(share([0, 0])).toBe("NaN%");
});

test("an empty segment draws nothing", () => {
  render(<GaugeWidget label="Swap" data={[0, 10]} labels={["Used", "Free"]} />);
  expect(
    screen.getByRole("img", { name: "Swap" }).querySelectorAll("path"),
  ).toHaveLength(1);
});
