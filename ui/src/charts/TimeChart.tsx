// A chart over time as the stock pages draw theirs with Chart.js, in SVG without a chart
// library: time on x (HH:mm ticks), a linear or logarithmic y from 0, and each series as a
// line (with its legend) or as bubbles a click can pick (the Unbound overview's clients).
import Box from "@mui/material/Box";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";

/** One series: its label and its points, x a time in milliseconds; a bubble's radius
 * (0 hides it) and its own data for the click. */
export interface Series {
  label: string;
  points: TimePoint[];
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

const WIDTH = 800;
const HEIGHT = 300;
const PAD = { left: 60, right: 50, top: 10, bottom: 30 };

/** The y axis: 0 to the largest value, or 0.1 up a log scale. */
export function scaleY(
  max: number,
  logarithmic: boolean,
): (value: number) => number {
  const span = HEIGHT - PAD.top - PAD.bottom;
  if (logarithmic) {
    const low = Math.log10(0.1);
    const high = Math.log10(Math.max(max, 1));
    return (value) =>
      HEIGHT -
      PAD.bottom -
      ((Math.log10(Math.max(value, 0.1)) - low) / (high - low || 1)) * span;
  }
  return (value) => HEIGHT - PAD.bottom - (value / (max || 1)) * span;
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

export function TimeChart({
  series,
  logarithmic,
  bubbles = false,
  title,
  onPoint,
}: {
  series: Series[];
  logarithmic: boolean;
  bubbles?: boolean;
  /** The chart's accessible name. */
  title: string;
  /** A bubble clicked: its series and point. */
  onPoint?: (series: Series, point: TimePoint) => void;
}) {
  const all = series.flatMap((one) => one.points);
  const times = all.map((point) => point.x);
  const first = times.length ? Math.min(...times) : 0;
  const last = times.length ? Math.max(...times) : 1;
  const max = Math.max(0, ...all.map((point) => point.y ?? 0));
  const x = (time: number) =>
    PAD.left +
    ((time - first) / (last - first || 1)) * (WIDTH - PAD.left - PAD.right);
  const y = scaleY(max, logarithmic);
  const ticks = 6;
  const xTicks = Array.from(
    { length: ticks + 1 },
    (_, index) => first + ((last - first) * index) / ticks,
  );
  return (
    <Stack spacing={1}>
      {!bubbles && (
        <Stack direction="row" spacing={2} sx={{ justifyContent: "center" }}>
          {series.map((one, index) => (
            <Stack
              key={one.label}
              direction="row"
              spacing={0.5}
              sx={{ alignItems: "center" }}
            >
              <Box
                sx={{
                  width: 24,
                  height: 4,
                  bgcolor: DARK_TWO[index % DARK_TWO.length],
                }}
              />
              <Typography variant="body2">{one.label}</Typography>
            </Stack>
          ))}
        </Stack>
      )}
      <Box
        component="svg"
        role="img"
        aria-label={title}
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        sx={{ width: "100%", height: HEIGHT }}
      >
        <line
          x1={PAD.left}
          x2={WIDTH - PAD.right}
          y1={HEIGHT - PAD.bottom}
          y2={HEIGHT - PAD.bottom}
          stroke="currentColor"
          strokeOpacity={0.3}
        />
        <text
          x={PAD.left - 8}
          y={HEIGHT - PAD.bottom}
          textAnchor="end"
          fontSize={11}
        >
          0
        </text>
        {max > 0 && (
          <text x={PAD.left - 8} y={y(max)} textAnchor="end" fontSize={11}>
            {Math.round(max).toLocaleString()}
          </text>
        )}
        {times.length > 0 &&
          xTicks.map((time) => (
            <text
              key={time}
              x={x(time)}
              y={HEIGHT - 8}
              textAnchor="middle"
              fontSize={11}
            >
              {clock(time)}
            </text>
          ))}
        {series.map((one, index) => {
          const color = DARK_TWO[index % DARK_TWO.length] ?? "#666666";
          if (!bubbles)
            return (
              <path
                key={one.label}
                d={linePath(one.points, x, y)}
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
                    key={point.x}
                    cx={x(point.x)}
                    cy={y(point.y ?? 0)}
                    r={point.r}
                    fill={`${color}80`}
                    stroke={color}
                    style={{ cursor: onPoint ? "pointer" : undefined }}
                    onClick={() => onPoint?.(one, point)}
                  >
                    <title>{`${clock(point.x)} ${one.label} (${(point.y ?? 0).toLocaleString()})`}</title>
                  </circle>
                ))}
            </g>
          );
        })}
      </Box>
    </Stack>
  );
}
