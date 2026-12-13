// views/OPNsense/Unbound/stats.volt: Services: Unbound DNS: Statistics. `diagnostics/stats`
// as the volt draws it: "Total" and each "Thread N" (total first) as a table of the
// counters it names, then "Times"; again every 10 seconds while Auto refresh is ticked.
import Box from "@mui/material/Box";
import Checkbox from "@mui/material/Checkbox";
import FormControlLabel from "@mui/material/FormControlLabel";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import Typography from "@mui/material/Typography";
import { useEffect, useState } from "react";
import { call } from "../../api";
import { useTranslations } from "../../i18n";
import { UnboundService } from "./shared";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
} from "../../table/stack";

/** A description, or the descriptions of a nested part, by the stats' own keys. */
type Descriptions = { [key: string]: string | Descriptions };

const THREAD: Descriptions = {
  recursion: {
    time: {
      avg: "Recursion time (average)",
      median: "Recursion time (median)",
    },
  },
  tcpusage: "TCP usage",
  num: {
    queries_ip_ratelimited: "IP ratelimited queries",
    recursivereplies: "Recursive replies",
    cachemiss: "Cache misses",
    cachehits: "Cache hits",
    expired: "Serve expired",
    prefetch: "Prefetch",
    queries: "Queries",
  },
  requestlist: {
    avg: "Request queue avg",
    max: "Request queue max",
    overwritten: "Request queue overwritten",
    exceeded: "Request queue exceeded",
    current: {
      all: "Request queue size (all)",
      user: "Request queue size (client)",
    },
  },
};

const TIME: Descriptions = { now: "Now", up: "Uptime", elapsed: "Elapsed" };

type Data = { [key: string]: unknown };

/** A counter as `td.innerHTML = value` writes it. */
function shown(value: unknown): string {
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean")
    return String(value);
  return value === undefined ? "undefined" : JSON.stringify(value);
}

/** `writeDescs()`: a row per description, in the descriptions' order. */
export function described(
  data: unknown,
  descriptions: Descriptions,
  t: (text: string) => string,
): [string, string][] {
  const values = (data ?? {}) as Data;
  return Object.entries(descriptions).flatMap(([key, description]) =>
    typeof description === "string"
      ? [[`${t(description)}:`, shown(values[key])]]
      : described(values[key], description, t),
  );
}

/** The stats' parts in the volt's order: total and time first, the rest as sent. */
export function ordered(keys: string[]): string[] {
  const rank = (key: string) => {
    const at = ["total", "time"].indexOf(key);
    return at > -1 ? at : 999;
  };
  return [...keys].sort((a, b) => rank(a) - rank(b));
}

function Part({ title, rows }: { title: string; rows: [string, string][] }) {
  return (
    <Box>
      <Typography variant="h5" component="h2">
        {title}
      </Typography>
      <Table
        size="small"
        sx={{ ...STACKED_TABLE, width: { xs: "100%", md: "auto" } }}
      >
        <TableBody sx={STACKED_BODY}>
          {rows.map(([label, value]) => (
            <TableRow key={label} sx={STACKED_ROW}>
              <TableCell component="th" sx={stackedLabel()}>
                {label}
              </TableCell>
              <TableCell sx={STACKED_CELL}>{value}</TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Box>
  );
}

/** `diagnostics/stats`' counters, or nothing when it failed. */
function update(setStats: (data: Data | undefined) => void) {
  return call<{ data?: Data }>("GET", "/api/unbound/diagnostics/stats").then(
    (answer) => setStats(answer.data),
    () => undefined,
  );
}

export function UnboundStats() {
  const t = useTranslations();
  const [auto, setAuto] = useState(true);
  const [stats, setStats] = useState<Data>();
  // The first fetch, then one every 10 seconds while Auto refresh is ticked.
  useEffect(() => {
    void update(setStats);
  }, []);
  useEffect(() => {
    if (!auto) return;
    const timer = setInterval(() => void update(setStats), 10000);
    return () => clearInterval(timer);
  }, [auto]);
  const keys = stats ? ordered(Object.keys(stats)) : [];
  return (
    <Stack spacing={2}>
      <UnboundService />
      <Paper variant="outlined" sx={{ p: 2 }}>
        <FormControlLabel
          control={
            <Checkbox
              checked={auto}
              onChange={(event) => setAuto(event.target.checked)}
            />
          }
          label={t("Auto refresh")}
        />
        <Stack direction="row" sx={{ flexWrap: "wrap", columnGap: 2.5 }}>
          {keys
            .filter((key) => key === "total" || key.startsWith("thread"))
            .map((key) => (
              <Part
                key={key}
                title={key === "total" ? "Total" : `Thread ${key.slice(6)}`}
                rows={described(stats?.[key], THREAD, t)}
              />
            ))}
          {keys
            .filter((key) => key === "time")
            .map((key) => (
              <Part
                key={key}
                title="Times"
                rows={described(stats?.[key], TIME, t)}
              />
            ))}
        </Stack>
      </Paper>
    </Stack>
  );
}
