// A chart over time as the stock pages draw theirs with Chart.js, in SVG without a chart
// library: time on x (HH:mm ticks, HH:mm:ss over a short span), a linear or logarithmic y
// from 0 with an optional second axis on the right, and each series as a line (with its
// legend; stacked or stepped when asked) or as bubbles a click can pick (the Unbound
// overview's clients, Traffic's top hosts). Reporting's pages add what Chart.js's realtime,
// zoom and tooltip plugins gave them: a window over the latest points, a fixed top, a
// dragged range, and a readout of every series at the hovered time.
import Box from "@mui/material/Box";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useEffect, useRef, useState, type MouseEvent } from "react";
import { byteFormat } from "../grid/ModelGrid";

/** One series: its label and its points, x a time in milliseconds; a bubble's radius
 * (0 hides it) and its own data for the click. */
export interface Series {
  label: string;
  points: TimePoint[];
  /** The line's colour; the scheme's colour for its place otherwise. */
  color?: string;
  /** The axis it is drawn on: the left (`y`, the default) or the right (`y1`). */
  axis?: "y" | "y1";
  /** Its unit in the readout (`%` without a space). */
  unit?: string;
  /** Its values in the readout through `metric()`. */
  format?: "metric";
}

export interface TimePoint {
  x: number;
  y: number | null;
  r?: number;
  z?: string | null;
}

/** colorschemes' brewer.DarkTwo8, the stock charts' scheme. */
export const DARK_TWO = [
  "#1b9e77",
  "#d95f02",
  "#7570b3",
  "#e7298a",
  "#66a61e",
  "#e6ab02",
  "#a6761d",
  "#666666",
];

/** The width drawn until the svg is measured (and where it can't be). */
const WIDTH = 800;
/** The narrowest drawing: a narrower box scales it down rather than squeeze the plot. */
const MIN_WIDTH = 240;
const HEIGHT = 300;
const PAD = { left: 60, right: 50, top: 10, bottom: 30 };

/** The y axis: 0 to the largest value, or 0.1 up a log scale. */
export function scaleY(
  max: number,
  logarithmic: boolean,
  height = HEIGHT,
): (value: number) => number {
  const span = height - PAD.top - PAD.bottom;
  if (logarithmic) {
    const low = Math.log10(0.1);
    const high = Math.log10(Math.max(max, 1));
    return (value) =>
      height -
      PAD.bottom -
      ((Math.log10(Math.max(value, 0.1)) - low) / (high - low || 1)) * span;
  }
  return (value) => height - PAD.bottom - (value / (max || 1)) * span;
}

/** colorschemes' tableau.Classic10, the Traffic page's scheme. */
export const CLASSIC_TEN = [
  "#1f77b4",
  "#ff7f0e",
  "#2ca02c",
  "#d62728",
  "#9467bd",
  "#8c564b",
  "#e377c2",
  "#7f7f7f",
  "#bcbd22",
  "#17becf",
];

/** `HealthGraph._formatMetricValue()`: from 1000 up `byteFormat(value, 0, true)` (K, M,
 * B...), whole numbers from 1, three decimals below. Stock's `byteFormat()` takes the log
 * of a negative value (NaN); here a negative one keeps its sign. */
export function metric(value: number): string {
  if (value <= -1000) return `-${metric(-value)}`;
  if (Math.abs(value) >= 1000) return byteFormat(value, 0, true).trim();
  if (Math.abs(value) >= 1) return Math.round(value).toString();
  return Number(value.toFixed(3)).toString();
}

/** `HH:mm` of a time in milliseconds, in the browser's zone. */
export function clock(time: number): string {
  const date = new Date(time);
  const two = (part: number) => String(part).padStart(2, "0");
  return `${two(date.getHours())}:${two(date.getMinutes())}`;
}

/** A line through the points that have a value, as an SVG path. */
export function linePath(
  points: TimePoint[],
  x: (time: number) => number,
  y: (value: number) => number,
): string {
  return points
    .filter((point) => point.y !== null)
    .map(
      (point, index) =>
        `${index === 0 ? "M" : "L"} ${x(point.x).toFixed(1)} ${y(point.y ?? 0).toFixed(1)}`,
    )
    .join(" ");
}

/** A stepped line through the points that have a value: each value held until the next. */
export function steppedPath(
  points: TimePoint[],
  x: (time: number) => number,
  y: (value: number) => number,
): string {
  const kept = points.filter((point) => point.y !== null);
  return kept
    .map((point, index) => {
      const here = `${x(point.x).toFixed(1)} ${y(point.y ?? 0).toFixed(1)}`;
      if (index === 0) return `M ${here}`;
      const held = y(kept[index - 1]?.y ?? 0).toFixed(1);
      return `L ${x(point.x).toFixed(1)} ${held} L ${here}`;
    })
    .join(" ");
}

/** `HH:mm:ss` of a time in milliseconds, for a short span. */
function clockSeconds(time: number): string {
  const seconds = String(new Date(time).getSeconds()).padStart(2, "0");
  return `${clock(time)}:${seconds}`;
}

/** Each series's points summed onto those of the series before it on the same axis, at
 * the same time; a point without a value stays without one. */
function stacked(series: Series[]): Series[] {
  const sums = new Map<string, number>();
  return series.map((one) => ({
    ...one,
    points: one.points.map((point) => {
      if (point.y === null) return point;
      const key = `${one.axis ?? "y"} ${point.x}`;
      const total = (sums.get(key) ?? 0) + point.y;
      sums.set(key, total);
      return { ...point, y: total };
    }),
  }));
}

/** A value as the readout shows it. */
function readoutValue(one: Series, value: number): string {
  const text = one.format === "metric" ? metric(value) : value.toLocaleString();
  if (!one.unit) return text;
  return one.unit === "%" ? `${text}%` : `${text} ${one.unit}`;
}

export function TimeChart({
  series,
  logarithmic,
  bubbles = false,
  title,
  onPoint,
  axisLabels,
  stacked: stack = false,
  stepped = false,
  max: top,
  window: span,
  zoom,
  readout = false,
  height = HEIGHT,
  legend = true,
}: {
  series: Series[];
  logarithmic: boolean;
  bubbles?: boolean;
  /** The chart's accessible name. */
  title: string;
  /** A bubble clicked: its series and point. */
  onPoint?: (series: Series, point: TimePoint) => void;
  /** The axes' titles. */
  axisLabels?: { y?: string; y1?: string };
  /** Series on one axis add up (not on a log scale). */
  stacked?: boolean;
  /** Lines hold each value until the next. */
  stepped?: boolean;
  /** The left axis's top: values above it are drawn at it. */
  max?: number;
  /** Only the last `window` milliseconds are shown. */
  window?: number;
  /** A range dragged across the chart; `range` shows only that part. */
  zoom?: {
    range: [number, number] | null;
    minRange: number;
    onRange: (range: [number, number] | null) => void;
  };
  /** Hovering lists every series's value at the nearest time. */
  readout?: boolean;
  /** Its height in pixels (300 by default): a short strip for the CPU widget's lines. */
  height?: number;
  /** Each series named above the chart (Chart.js's legend; the dashboard's lines have none). */
  legend?: boolean;
}) {
  const svgRef = useRef<SVGSVGElement>(null);
  // Drawn as wide as the svg is, so its text keeps its size and the mouse its place.
  const [width, setWidth] = useState(WIDTH);
  useEffect(() => {
    const element = svgRef.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver((entries) => {
      const found = entries[entries.length - 1]?.contentRect.width;
      if (found) setWidth(Math.max(MIN_WIDTH, Math.round(found)));
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  const dragFrom = useRef<number | null>(null);
  const [hovered, setHovered] = useState<number | null>(null);
  const drawn = stack && !logarithmic ? stacked(series) : series;
  const times = drawn.flatMap((one) => one.points.map((point) => point.x));
  const dataFirst = times.length ? Math.min(...times) : 0;
  const dataLast = times.length ? Math.max(...times) : 1;
  let [first, last] = [dataFirst, dataLast];
  if (span !== undefined) first = Math.max(first, last - span);
  if (zoom?.range) [first, last] = zoom.range;
  const visible = (point: TimePoint) => point.x >= first && point.x <= last;
  const shown = drawn.map((one) => ({
    ...one,
    points: one.points.filter(visible),
  }));
  const axisMax = (axis: "y" | "y1") =>
    Math.max(
      0,
      ...shown
        .filter((one) => (one.axis ?? "y") === axis)
        .flatMap((one) => one.points.map((point) => point.y ?? 0)),
    );
  const leftMax = top ?? axisMax("y");
  const rightMax = axisMax("y1");
  const hasRight = shown.some((one) => one.axis === "y1");
  const plotWidth = width - PAD.left - PAD.right;
  const x = (time: number) =>
    PAD.left + ((time - first) / (last - first || 1)) * plotWidth;
  const scales = {
    y: scaleY(leftMax, logarithmic, height),
    y1: scaleY(rightMax, logarithmic, height),
  };
  const yOf = (one: Series) => {
    const scale = scales[one.axis ?? "y"];
    const limit = (one.axis ?? "y") === "y" ? top : undefined;
    return (value: number) =>
      scale(limit === undefined ? value : Math.min(value, limit));
  };
  // Six time ticks on the 800 px drawing, fewer where a narrower one would crowd them.
  const ticks = Math.max(2, Math.min(6, Math.round(plotWidth / 115)));
  const xTicks = Array.from(
    { length: ticks + 1 },
    (_, index) => first + ((last - first) * index) / ticks,
  );
  const label = last - first < 600_000 ? clockSeconds : clock;
  // A bubble's tooltip, and its button's name.
  const bubbleName = (one: Series, point: TimePoint) =>
    `${label(point.x)} ${one.label}${point.z ? `: ${point.z}` : ""} (${(point.y ?? 0).toLocaleString()})`;
  const colorOf = (one: Series, index: number) =>
    one.color ?? DARK_TWO[index % DARK_TWO.length] ?? "#666666";

  /** The time under a mouse event's x. */
  const timeAt = (event: MouseEvent) => {
    const box = svgRef.current?.getBoundingClientRect();
    if (!box || box.width === 0 || box.height === 0) return null;
    // The viewBox keeps its shape (xMidYMid meet): scaled to fit the box, centered in it.
    const scale = Math.min(box.width / width, box.height / height);
    const left = box.left + (box.width - width * scale) / 2;
    const chartX = (event.clientX - left) / scale;
    return first + ((chartX - PAD.left) / plotWidth) * (last - first || 1);
  };
  const endDrag = (event: MouseEvent) => {
    const to = timeAt(event);
    const from = dragFrom.current;
    dragFrom.current = null;
    if (!zoom || from === null || to === null) return;
    // A click (under 5 px of movement) isn't a drag.
    if ((Math.abs(to - from) / (last - first || 1)) * plotWidth < 5) return;
    let [low, high] = from < to ? [from, to] : [to, from];
    if (high - low < zoom.minRange) {
      const middle = (low + high) / 2;
      [low, high] = [middle - zoom.minRange / 2, middle + zoom.minRange / 2];
    }
    zoom.onRange([Math.round(low), Math.round(high)]);
  };
  const nearest = (() => {
    if (hovered === null) return null;
    const candidates = shown.flatMap((one) =>
      one.points.map((point) => point.x),
    );
    if (!candidates.length) return null;
    return candidates.reduce((best, time) =>
      Math.abs(time - hovered) < Math.abs(best - hovered) ? time : best,
    );
  })();

  return (
    <Stack spacing={1}>
      {!bubbles && legend && (
        <Stack
          direction="row"
          spacing={2}
          useFlexGap
          sx={{ justifyContent: "center", flexWrap: "wrap" }}
        >
          {shown.map((one, index) => (
            <Stack
              key={one.label}
              direction="row"
              spacing={0.5}
              sx={{ alignItems: "center" }}
            >
              <Box
                sx={{ width: 24, height: 4, bgcolor: colorOf(one, index) }}
              />
              <Typography variant="body2">{one.label}</Typography>
            </Stack>
          ))}
        </Stack>
      )}
      <Box
        component="svg"
        ref={svgRef}
        role={bubbles && onPoint ? "group" : "img"}
        aria-label={title}
        viewBox={`0 0 ${width} ${height}`}
        sx={{ width: "100%", height, userSelect: "none" }}
        onMouseDown={(event: MouseEvent) => {
          if (zoom) dragFrom.current = timeAt(event);
        }}
        onMouseUp={endDrag}
        onMouseMove={(event: MouseEvent) => {
          if (readout) setHovered(timeAt(event));
        }}
        onMouseLeave={() => {
          setHovered(null);
          dragFrom.current = null;
        }}
      >
        <line
          x1={PAD.left}
          x2={width - PAD.right}
          y1={height - PAD.bottom}
          y2={height - PAD.bottom}
          stroke="currentColor"
          strokeOpacity={0.3}
        />
        <Axis
          side="left"
          max={leftMax}
          y={scales.y}
          label={axisLabels?.y}
          height={height}
          width={width}
        />
        {hasRight && (
          <Axis
            side="right"
            max={rightMax}
            y={scales.y1}
            label={axisLabels?.y1}
            height={height}
            width={width}
          />
        )}
        {times.length > 0 &&
          xTicks.map((time) => (
            <text
              key={time}
              x={x(time)}
              y={height - 8}
              textAnchor="middle"
              fontSize={11}
              fill="currentColor"
            >
              {label(time)}
            </text>
          ))}
        {nearest !== null && (
          <line
            x1={x(nearest)}
            x2={x(nearest)}
            y1={PAD.top}
            y2={height - PAD.bottom}
            stroke="gray"
          />
        )}
        {shown.map((one, index) => {
          const color = colorOf(one, index);
          const y = yOf(one);
          if (!bubbles)
            return (
              <path
                key={one.label}
                d={(stepped ? steppedPath : linePath)(one.points, x, y)}
                fill="none"
                stroke={color}
                strokeWidth={1.5}
              />
            );
          return (
            <g key={one.label}>
              {one.points
                .filter((point) => point.y !== null && (point.r ?? 0) > 0)
                .map((point) => (
                  <circle
                    key={`${point.x} ${point.z ?? ""}`}
                    cx={x(point.x)}
                    cy={y(point.y ?? 0)}
                    r={point.r}
                    fill={`${color}80`}
                    stroke={color}
                  >
                    <title>{bubbleName(one, point)}</title>
                  </circle>
                ))}
            </g>
          );
        })}
        {bubbles && onPoint && (
          // Each bubble one can act on is a round button over it.
          <foreignObject x={0} y={0} width={width} height={height}>
            <Box sx={{ position: "relative", width, height }}>
              {shown.flatMap((one) => {
                const y = yOf(one);
                return one.points
                  .filter((point) => point.y !== null && (point.r ?? 0) > 0)
                  .map((point) => {
                    const r = point.r ?? 0;
                    const name = bubbleName(one, point);
                    return (
                      <Box
                        component="button"
                        type="button"
                        key={`${one.label} ${point.x} ${point.z ?? ""}`}
                        aria-label={name}
                        title={name}
                        onClick={() => onPoint(one, point)}
                        sx={{
                          position: "absolute",
                          left: x(point.x) - r,
                          top: y(point.y ?? 0) - r,
                          width: 2 * r,
                          height: 2 * r,
                          p: 0,
                          border: 0,
                          borderRadius: "50%",
                          background: "transparent",
                          cursor: "pointer",
                          "&:focus-visible": {
                            outline: "2px solid currentColor",
                          },
                        }}
                      />
                    );
                  });
              })}
            </Box>
          </foreignObject>
        )}
      </Box>
      {nearest !== null && (
        <Stack spacing={0} sx={{ alignItems: "center" }}>
          <Typography variant="caption">{label(nearest)}</Typography>
          {shown.map((one) => {
            const point = one.points.find((each) => each.x === nearest);
            if (!point || point.y === null) return null;
            // A stacked line's own value, not its place on the stack.
            const own =
              series
                .find((each) => each.label === one.label)
                ?.points.find((each) => each.x === nearest)?.y ?? point.y;
            return (
              <Typography key={one.label} variant="body2">
                {`${one.label}: ${readoutValue(one, own)}`}
              </Typography>
            );
          })}
        </Stack>
      )}
    </Stack>
  );
}

/** A y axis's 0 and top ticks and its title, on the left or the right of the plot. */
function Axis({
  side,
  max,
  y,
  label,
  height,
  width,
}: {
  side: "left" | "right";
  max: number;
  y: (value: number) => number;
  label?: string;
  height: number;
  width: number;
}) {
  const left = side === "left";
  const tickX = left ? PAD.left - 8 : width - PAD.right + 8;
  const anchor = left ? "end" : "start";
  const titleX = left ? 12 : width - 8;
  return (
    <>
      <text
        x={tickX}
        y={height - PAD.bottom}
        textAnchor={anchor}
        fontSize={11}
        fill="currentColor"
      >
        0
      </text>
      {max > 0 && (
        <text
          x={tickX}
          y={y(max)}
          textAnchor={anchor}
          fontSize={11}
          fill="currentColor"
        >
          {Math.round(max).toLocaleString()}
        </text>
      )}
      {label && (
        <text
          x={titleX}
          y={height / 2}
          textAnchor="middle"
          fontSize={11}
          fill="currentColor"
          transform={`rotate(${left ? -90 : 90} ${titleX} ${height / 2})`}
        >
          {label}
        </text>
      )}
    </>
  );
}
