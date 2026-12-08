// www/js/widgets/Cpu.js: the CPU's type, then a line per chosen graph (total, interrupt,
// user, system; total by default) from the CPU stream, a point a message, over the last
// 20 s, side by side when the widget is wider than half the grid.
import Box from "@mui/material/Box";
import Stack from "@mui/material/Stack";
import { useState } from "react";
import { TimeChart } from "../../charts/TimeChart";
import { decodeEntities } from "../../html";
import { useEventStream } from "../stream";
import {
  useWidgetData,
  type WidgetOption,
  type WidgetProps,
  type WidgetType,
} from "../Widget";

const GRAPHS = ["total", "intr", "user", "sys"] as const;
type Graph = (typeof GRAPHS)[number];
/** Smoothie's `millisPerPixel: 50` over a widget's width: about 20 s. */
const WINDOW = 20_000;
const HEIGHT = 120;

function options(
  translations: Record<string, string>,
): Record<string, WidgetOption> {
  return {
    graphs: {
      title: translations.graphs,
      type: "select_multiple",
      options: GRAPHS.map((value) => ({
        value,
        label: translations[value] ?? value,
      })),
      default: ["total"],
    },
  };
}

/** The type's answer as jQuery's `text()` sets it: a list joined by commas. */
function typeText(answer: unknown): string {
  if (Array.isArray(answer)) return answer.map(typeText).join(",");
  return typeof answer === "string" || typeof answer === "number"
    ? String(answer)
    : "";
}

function CpuWidget({ config, translations, w, columns }: WidgetProps) {
  const type = useWidgetData<unknown>(
    "/api/diagnostics/cpu_usage/getcputype",
    0,
  );
  const [points, setPoints] = useState<
    Record<Graph, Array<{ x: number; y: number }>>
  >({ total: [], intr: [], user: [], sys: [] });

  useEventStream("/api/diagnostics/cpu_usage/stream", (data) => {
    const found = data as Record<string, unknown>;
    const now = Date.now();
    setPoints((current) => {
      const next = { ...current };
      for (const graph of GRAPHS)
        next[graph] = [
          ...current[graph].filter((point) => point.x >= now - WINDOW * 2),
          { x: now, y: Number(found[graph]) },
        ];
      return next;
    });
  });

  const chosen = Array.isArray(config.graphs) ? config.graphs.map(String) : [];
  return (
    <Box>
      <Box>{decodeEntities(typeText(type))}</Box>
      <Stack
        data-testid="cpu-graphs"
        direction={w * 2 > columns ? "row" : "column"}
        spacing={1}
      >
        {GRAPHS.filter((graph) => chosen.includes(graph)).map((graph) => (
          <Box key={graph} sx={{ flex: 1, minWidth: 0 }}>
            <b>{translations[graph]}</b>
            <TimeChart
              title={translations[graph] ?? graph}
              series={[
                {
                  label: translations[graph] ?? graph,
                  color: "#d94f00",
                  points: points[graph],
                },
              ]}
              logarithmic={false}
              window={WINDOW}
              legend={false}
              readout
              height={HEIGHT}
            />
          </Box>
        ))}
      </Stack>
    </Box>
  );
}

export const Cpu: WidgetType = {
  component: CpuWidget,
  options,
};
