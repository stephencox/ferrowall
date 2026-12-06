// BaseGaugeWidget.js's gauge: a half doughnut (Chart.js's `rotation: 270`, `circumference:
// 180`, `cutout: '60%'`) of the data's segments in their colours (`#D94F00` then `#E5E5E5`
// by default), each named in its title (`label: value`), the primary text (by default the
// first segment's share of the first two, two decimals) and the secondary text under it.
import Box from "@mui/material/Box";
import Typography from "@mui/material/Typography";
import { arcPath } from "../charts/PieChart";

const RADIUS = 100;
const INNER = 60;

/** `primaryText`'s default: the first segment's share of the first two. */
export function share(data: number[]): string {
  const [first = 0, second = 0] = data;
  return `${((first / (first + second)) * 100).toFixed(2)}%`;
}

export function GaugeWidget({
  label,
  data,
  labels,
  colors = ["#D94F00", "#E5E5E5"],
  primary,
  secondary,
  tooltip = (name, value) => `${name}: ${value}`,
}: {
  /** The gauge's accessible name. */
  label: string;
  data: number[];
  labels: string[];
  colors?: string[];
  primary?: string;
  secondary?: string | false;
  tooltip?: (label: string, value: number) => string;
}) {
  const total = data.reduce((sum, value) => sum + Math.max(value, 0), 0);
  // Each segment from where the ones before it end, over the top from 9 to 3 o'clock.
  const arcs = data.map((value, index) => {
    const before = data
      .slice(0, index)
      .reduce((sum, earlier) => sum + Math.max(earlier, 0), 0);
    const from = -Math.PI / 2 + (total > 0 ? (before / total) * Math.PI : 0);
    const to =
      -Math.PI / 2 +
      (total > 0 ? ((before + Math.max(value, 0)) / total) * Math.PI : 0);
    return { value, index, from, to };
  });
  return (
    <Box sx={{ textAlign: "center" }}>
      <Box
        component="svg"
        role="img"
        aria-label={label}
        viewBox="-105 -105 210 110"
        sx={{ width: "100%", maxWidth: 260 }}
      >
        {arcs
          .filter(({ from, to }) => to > from)
          .map(({ value, index, from, to }) => (
            <path
              key={index}
              d={arcPath(from, to, RADIUS, INNER)}
              fill={colors[index % colors.length]}
            >
              <title>{tooltip(labels[index] ?? "", value)}</title>
            </path>
          ))}
      </Box>
      {data.length > 0 && (
        <Typography sx={{ fontSize: "1.4rem", mt: -1 }}>
          {primary ?? share(data)}
        </Typography>
      )}
      {secondary && (
        <Typography variant="body2" color="text.secondary">
          {secondary}
        </Typography>
      )}
    </Box>
  );
}
