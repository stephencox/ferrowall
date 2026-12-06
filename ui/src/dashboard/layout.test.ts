import { expect, test } from "vitest";
import { columnsFor, layoutFor, normalize } from "./layout";

// The default dashboard less Announcements, as get_dashboard gives it, with heights a
// page might measure.
const DEFAULT = [
  { id: "systeminformation", x: 0, y: 0, w: 2 },
  { id: "memory", x: 2, y: 0 },
  { id: "disk", x: 3, y: 0 },
  { id: "interfacestatistics", x: 4, y: 0, w: 4 },
  { id: "firewall", x: 8, y: 0, w: 4 },
  { id: "gateways", x: 2, y: 1, w: 2 },
  { id: "interfaces", x: 4, y: 1, w: 4 },
  { id: "services", x: 4, y: 2, w: "4" },
  { id: "traffic", x: 8, y: 1, w: 4 },
  { id: "cpu", x: 0, y: 1, w: 2 },
];
const HEIGHTS: Record<string, number> = {
  systeminformation: 300,
  memory: 180,
  disk: 180,
  interfacestatistics: 250,
  firewall: 290,
  gateways: 160,
  interfaces: 140,
  services: 300,
  traffic: 330,
  cpu: 260,
};
// The gauges may be one column wide (BaseGaugeWidget's minW 1), the rest two.
const MIN_W: Record<string, number> = { memory: 1, disk: 1 };

const placed = (columns: number) =>
  layoutFor(
    DEFAULT.map((entry) => normalize(entry)).map((entry) => ({
      ...entry,
      h: HEIGHTS[entry.id] ?? 100,
      minW: MIN_W[entry.id] ?? 2,
    })),
    columns,
  ).map(({ id, x, y, w }) => [id, x, y, w]);

test("stock's saved places are packed upwards, in their order, as gridstack's float: false packs them", () => {
  expect(placed(12)).toEqual([
    ["systeminformation", 0, 0, 2],
    ["memory", 2, 0, 1],
    ["disk", 3, 0, 1],
    ["interfacestatistics", 4, 0, 4],
    ["firewall", 8, 0, 4],
    ["cpu", 0, 300, 2],
    ["gateways", 2, 180, 2],
    ["interfaces", 4, 250, 4],
    ["traffic", 8, 290, 4],
    ["services", 4, 390, 4],
  ]);
});

test("three columns scale each place and width, at least the widget's minimum", () => {
  expect(placed(3)).toEqual([
    ["systeminformation", 0, 0, 2],
    ["memory", 1, 300, 1],
    ["disk", 1, 480, 1],
    ["interfacestatistics", 1, 660, 2],
    ["firewall", 1, 910, 2],
    ["cpu", 0, 1200, 2],
    ["gateways", 1, 1460, 2],
    ["interfaces", 1, 1620, 2],
    ["traffic", 1, 1760, 2],
    ["services", 1, 2090, 2],
  ]);
});

test("one column lists them in order", () => {
  expect(placed(1).map(([id, x, y, w]) => [id, x, w, y])).toEqual([
    ["systeminformation", 0, 1, 0],
    ["memory", 0, 1, 300],
    ["disk", 0, 1, 480],
    ["interfacestatistics", 0, 1, 660],
    ["firewall", 0, 1, 910],
    ["cpu", 0, 1, 1200],
    ["gateways", 0, 1, 1460],
    ["interfaces", 0, 1, 1620],
    ["traffic", 0, 1, 1760],
    ["services", 0, 1, 2090],
  ]);
});

test("a stock layout normalizes as stock reads it", () => {
  // Legacy entries use the id for the type; sizes may be strings.
  expect(normalize({ id: "memory", x: "2", y: 0, w: "4" })).toEqual({
    id: "memory",
    type: "memory",
    x: 2,
    y: 0,
    w: 4,
    widget: {},
    extra: {},
  });
  // A missing place goes last (gridstack's autoPosition).
  const loose = normalize({
    type: "notes",
    id: "notes-2",
    widget: { note: "n" },
    minW: 2,
  });
  expect(loose).toEqual({
    id: "notes-2",
    type: "notes",
    widget: { note: "n" },
    extra: { minW: 2 },
  });
  const laid = layoutFor(
    [
      { ...loose, h: 50, minW: 2 },
      { ...normalize({ id: "memory", x: 0, y: 0, w: 1 }), h: 100, minW: 1 },
    ],
    12,
  );
  expect(laid.map(({ id, x, y }) => [id, x, y])).toEqual([
    ["memory", 0, 0],
    ["notes-2", 0, 100],
  ]);
});

test("a place past the grid's edge is pulled back in", () => {
  const laid = layoutFor(
    [{ ...normalize({ id: "traffic", x: 11, y: 0, w: 4 }), h: 10, minW: 2 }],
    12,
  );
  expect(laid[0]).toMatchObject({ x: 8, w: 4 });
});

test("the breakpoints are stock's: one column to 500 px, three to 900", () => {
  expect([320, 500, 501, 900, 901, 1600].map(columnsFor)).toEqual([
    1, 1, 3, 3, 12, 12,
  ]);
});

test("a grid's own saved places are not scaled again", () => {
  const laid = layoutFor(
    [
      {
        ...normalize({ id: "memory", x: 2, y: 0, w: 1 }),
        h: 10,
        minW: 1,
        native: true,
      },
    ],
    3,
  );
  expect(laid[0]).toMatchObject({ x: 2, w: 1 });
});
