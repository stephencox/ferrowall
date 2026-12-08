// www/js/widgets/Traffic.js: each chosen interface's traffic in and out, in bits per
// second, from the traffic stream (each message the bytes since the last), over the last
// 20 s. The chosen interfaces default to lan and wan; the options list the box's
// interfaces (`traffic/interface`). An interface's first message only starts its clock:
// stock divides by no time at all there and pushes an infinite point.
import Box from "@mui/material/Box";
import Typography from "@mui/material/Typography";
import { useRef, useState } from "react";
import { CLASSIC_TEN, TimeChart, type Series } from "../../charts/TimeChart";
import { decodeEntities } from "../../html";
import { useEventStream } from "../stream";
import {
  withDefaults,
  type WidgetOption,
  type WidgetProps,
  type WidgetType,
} from "../Widget";

/** How long a point is kept (the streaming plugin's `ttl`) and shown (`duration`). */
const TTL = 30_000;
const WINDOW = 20_000;

interface Message {
  time?: unknown;
  interfaces?: Record<string, Record<string, unknown>>;
}

interface Line {
  name: string;
  place: number;
  lastTime: number;
  inbits: Array<{ x: number; y: number }>;
  outbits: Array<{ x: number; y: number }>;
}

function options(
  translations: Record<string, string>,
  answer?: unknown,
): Record<string, WidgetOption> {
  const interfaces = Object.entries(
    (answer as Message | undefined)?.interfaces ?? {},
  );
  return {
    interfaces: {
      title: translations.interfaces,
      type: "select_multiple",
      options: interfaces.map(([key, found]) => ({
        value: key,
        label: decodeEntities(
          typeof found.name === "string" ? found.name : key,
        ),
      })),
      default: interfaces
        .map(([key]) => key)
        .filter((key) => key === "lan" || key === "wan"),
    },
  };
}

function TrafficWidget({ config, translations }: WidgetProps) {
  const [lines, setLines] = useState<Record<string, Line>>({});
  const [last, setLast] = useState<Message>();
  const seen = useRef<Record<string, Line>>({});

  useEventStream("/api/diagnostics/traffic/stream/1", (data) => {
    const message = data as Message;
    const time = Number(message.time);
    const now = Date.now();
    const next: Record<string, Line> = {};
    Object.entries(message.interfaces ?? {}).forEach(([key, found], place) => {
      const before = seen.current[key];
      const line: Line = before
        ? { ...before, place }
        : {
            name: decodeEntities(
              typeof found.name === "string" ? found.name : key,
            ),
            place,
            lastTime: time,
            inbits: [],
            outbits: [],
          };
      const elapsed = time - line.lastTime;
      const keep = (points: Line["inbits"]) =>
        points.filter((point) => point.x >= now - TTL);
      if (elapsed > 0) {
        line.inbits = keep([
          ...line.inbits,
          { x: now, y: Math.round((Number(found.inbytes) / elapsed) * 8) },
        ]);
        line.outbits = keep([
          ...line.outbits,
          { x: now, y: Math.round((Number(found.outbytes) / elapsed) * 8) },
        ]);
      }
      line.lastTime = time;
      next[key] = line;
    });
    seen.current = next;
    setLines(next);
    setLast(message);
  });

  const chosen = withDefaults(config, options(translations, last)).interfaces;
  const shown = Array.isArray(chosen) ? chosen.map(String) : [];
  const chart = (field: "inbits" | "outbits", title: string) => {
    const series: Series[] = Object.entries(lines)
      .filter(([key]) => shown.includes(key))
      .map(([, line]) => ({
        label: line.name,
        color: CLASSIC_TEN[line.place % CLASSIC_TEN.length],
        points: line[field],
      }));
    return (
      <>
        <Typography component="h3" variant="subtitle1">
          {title}
        </Typography>
        <TimeChart
          title={title}
          series={series}
          logarithmic={false}
          window={WINDOW}
          legend={false}
          readout
        />
      </>
    );
  };
  return (
    <Box>
      {chart("inbits", translations.trafficin ?? "Traffic In")}
      {chart("outbits", translations.trafficout ?? "Traffic Out")}
    </Box>
  );
}

export const Traffic: WidgetType = {
  component: TrafficWidget,
  options,
  optionsFrom: "/api/diagnostics/traffic/interface",
};
