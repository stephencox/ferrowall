// A donut as Insight's nv.d3 pieChart draws its top ports and sources, in SVG without a
// chart library: each slice its share of the ring from 12 o'clock clockwise, its percentage
// on the ring when it is at least 5 % (`labelType("percent")`, `labelThreshold(.05)`),
// named with its value in its title and in the legend, and picked by a click.
import Box from "@mui/material/Box";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { DARK_TWO } from "./TimeChart";

export interface Slice {
  label: string;
  value: number;
  color?: string;
}

const RADIUS = 100;
const INNER = 50;
/** Half the drawing's width: the view box runs from -HALF to HALF both ways. */
const HALF = 110;

/** A coordinate as the paths write it: one decimal, never `-0.0`. */
function at(value: number): string {
  return (Math.abs(value) < 0.05 ? 0 : value).toFixed(1);
}

function point(angle: number, radius: number, centre: number): string {
  return `${at(centre + radius * Math.sin(angle))} ${at(centre - radius * Math.cos(angle))}`;
}

/** The ring between `inner` and `radius` from `start` to `end` (radians, from 12 o'clock
 * clockwise), around (`centre`, `centre`), the origin by default. A whole ring is drawn as
 * two halves: an arc from a point to itself draws nothing. */
export function arcPath(
  start: number,
  end: number,
  radius: number,
  inner: number,
  centre = 0,
): string {
  if (end - start >= 2 * Math.PI - 1e-9) {
    const middle = start + Math.PI;
    return [
      `M ${point(start, radius, centre)}`,
      `A ${radius} ${radius} 0 0 1 ${point(middle, radius, centre)}`,
      `A ${radius} ${radius} 0 0 1 ${point(start, radius, centre)}`,
      `L ${point(start, inner, centre)}`,
      `A ${inner} ${inner} 0 0 0 ${point(middle, inner, centre)}`,
      `A ${inner} ${inner} 0 0 0 ${point(start, inner, centre)}`,
      "Z",
    ].join(" ");
  }
  const large = end - start > Math.PI ? 1 : 0;
  return [
    `M ${point(start, radius, centre)}`,
    `A ${radius} ${radius} 0 ${large} 1 ${point(end, radius, centre)}`,
    `L ${point(end, inner, centre)}`,
    `A ${inner} ${inner} 0 ${large} 0 ${point(start, inner, centre)}`,
    "Z",
  ].join(" ");
}

export function PieChart({
  title,
  slices,
  format,
  onSlice,
  empty,
  legendLimit,
  percentages = true,
}: {
  /** The chart's accessible name. */
  title: string;
  slices: Slice[];
  format: (value: number) => string;
  /** A slice clicked. */
  onSlice?: (slice: Slice) => void;
  /** What shows when there is nothing to draw. */
  empty: string;
  /** The legend names only this many slices, the largest (Chart.js's legend filters). */
  legendLimit?: number;
  /** Each slice of 5 % or more shows its share on the ring (nv.d3's labels; Chart.js's
   * doughnuts draw none). */
  percentages?: boolean;
}) {
  const shown = slices.filter((slice) => slice.value > 0);
  const total = shown.reduce((sum, slice) => sum + slice.value, 0);
  if (total <= 0)
    return <Typography color="text.secondary">{empty}</Typography>;
  const colorOf = (slice: Slice, index: number) =>
    slice.color ?? DARK_TWO[index % DARK_TWO.length] ?? "#666666";
  // Each slice starts where the ones before it end.
  const arcs = shown.map((slice, index) => {
    const before = shown
      .slice(0, index)
      .reduce((sum, earlier) => sum + earlier.value, 0);
    return {
      slice,
      index,
      start: (before / total) * 2 * Math.PI,
      end: ((before + slice.value) / total) * 2 * Math.PI,
    };
  });
  const named =
    legendLimit === undefined
      ? arcs
      : [...arcs]
          .sort((a, b) => b.slice.value - a.slice.value || a.index - b.index)
          .slice(0, legendLimit)
          .sort((a, b) => a.index - b.index);
  return (
    <Stack spacing={1} sx={{ alignItems: "center" }}>
      <Box
        component="svg"
        role={onSlice ? "group" : "img"}
        aria-label={title}
        viewBox={`${-HALF} ${-HALF} ${2 * HALF} ${2 * HALF}`}
        sx={{ width: "100%", maxWidth: 300, height: 300 }}
      >
        {arcs.map(({ slice, index, start: from, end }) => (
          <path
            key={`${slice.label} ${index}`}
            d={arcPath(from, end, RADIUS, INNER)}
            fill={colorOf(slice, index)}
            stroke="#fff"
          >
            <title>{`${slice.label}: ${format(slice.value)}`}</title>
          </path>
        ))}
        {arcs
          .filter(
            ({ start: from, end }) =>
              percentages && end - from >= 0.05 * 2 * Math.PI,
          )
          .map(({ slice, index, start: from, end }) => {
            const middle = (from + end) / 2;
            const distance = (RADIUS + INNER) / 2;
            return (
              <text
                key={`label ${slice.label} ${index}`}
                x={at(distance * Math.sin(middle))}
                y={at(-distance * Math.cos(middle))}
                textAnchor="middle"
                dominantBaseline="middle"
                fontSize={9}
                pointerEvents="none"
              >
                {`${Math.round(((end - from) / (2 * Math.PI)) * 100)}%`}
              </text>
            );
          })}
        {onSlice && (
          // Each slice one can act on is a button over it, cut to its shape.
          <foreignObject x={-HALF} y={-HALF} width={2 * HALF} height={2 * HALF}>
            <Box
              sx={{ position: "relative", width: 2 * HALF, height: 2 * HALF }}
            >
              {arcs.map(({ slice, index, start: from, end }) => {
                const name = `${slice.label}: ${format(slice.value)}`;
                return (
                  <Box
                    component="button"
                    type="button"
                    key={`button ${slice.label} ${index}`}
                    aria-label={name}
                    title={name}
                    onClick={() => onSlice(slice)}
                    sx={{
                      position: "absolute",
                      inset: 0,
                      width: 2 * HALF,
                      height: 2 * HALF,
                      p: 0,
                      border: 0,
                      background: "transparent",
                      cursor: "pointer",
                      clipPath: `path("${arcPath(from, end, RADIUS, INNER, HALF)}")`,
                      "&:focus-visible": {
                        outline: "none",
                        background: "rgba(0, 0, 0, 0.25)",
                      },
                    }}
                  />
                );
              })}
            </Box>
          </foreignObject>
        )}
      </Box>
      <Stack
        direction="row"
        sx={{ flexWrap: "wrap", justifyContent: "center", columnGap: 2 }}
      >
        {named.map(({ slice, index }) => (
          <Stack
            key={`legend ${slice.label} ${index}`}
            direction="row"
            spacing={0.5}
            sx={{ alignItems: "center" }}
          >
            <Box
              sx={{ width: 12, height: 12, bgcolor: colorOf(slice, index) }}
            />
            <Typography variant="body2">
              {`${slice.label} (${format(slice.value)})`}
            </Typography>
          </Stack>
        ))}
      </Stack>
    </Stack>
  );
}
