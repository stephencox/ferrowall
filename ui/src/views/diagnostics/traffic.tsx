// views/OPNsense/Diagnostics/traffic.volt: Reporting: Traffic. Graph shows each selected
// interface's in and out bits per second (from `diagnostics/traffic/interface`'s counters,
// over the box's own time between answers) for the last 20 s, and the top hosts in and out
// (`diagnostics/traffic/top/<interfaces>`, iftop) as bubbles for the last 40 s; Top talkers
// keeps a row per host with its current, highest and total traffic, dropped after 120 s
// unseen. The counters are asked every interval; the top hosts again as soon as they
// answer (iftop takes two seconds), or after the interval when the call fails. The
// interfaces (a multiple select, as stock's selectpicker), interval and axis tops are kept
// in localStorage under the stock page's keys.
import Box from "@mui/material/Box";
import FormControl from "@mui/material/FormControl";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import NativeSelect from "@mui/material/NativeSelect";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import Tabs from "@mui/material/Tabs";
import Typography from "@mui/material/Typography";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { call } from "../../api";
import { CLASSIC_TEN, TimeChart, type Series } from "../../charts/TimeChart";
import { byteFormat } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/diagnostics/traffic/";
const STORE = "api.diagnostics.traffic.";

/** `interface show traffic` (traffic_stats.php): each interface's counters, and when. */
export interface TrafficAnswer {
  interfaces: Record<string, Record<string, string | number | undefined>>;
  time: number;
}

/** `interface show top` (traffic_top.py): iftop's hosts per interface. */
export type TopAnswer = Record<
  string,
  {
    records: Array<{
      address: string;
      rname?: string;
      rate_in?: string;
      rate_out?: string;
      rate_bits_in?: number;
      rate_bits_out?: number;
      cumulative_bytes_in?: number;
      cumulative_bytes_out?: number;
    }>;
    status?: string;
  }
>;

/** A Top talkers row. */
export interface Talker {
  address: string;
  rname: string;
  intf: string;
  bpsIn: number;
  bpsOut: number;
  maxIn: number;
  maxOut: number;
  rateIn: string;
  rateOut: string;
  maxInText: string;
  maxOutText: string;
  totalIn: number;
  totalOut: number;
  /** In seconds. */
  lastSeen: number;
  seen: string;
}

type Field = "bytes received" | "bytes transmitted";

/** Each interface's bits per second between two answers: the counter's change over the
 * box's time between them, times 8, rounded. An interface the earlier answer hadn't, or
 * no time between them, has none. */
export function rates(
  previous: TrafficAnswer,
  next: TrafficAnswer,
  field: Field,
): Map<string, number> {
  const found = new Map<string, number>();
  const elapsed = next.time - previous.time;
  if (!(elapsed > 0)) return found;
  for (const [name, counters] of Object.entries(next.interfaces)) {
    const before = previous.interfaces[name];
    if (!before) continue;
    const change = Number(counters[field]) - Number(before[field]);
    const rate = Math.round((change / elapsed) * 8);
    if (Number.isFinite(rate)) found.set(name, rate);
  }
  return found;
}

/** `updateTopTable()`: the rows after one answer at `now` (ms). A host is one row (on the
 * interface it was first seen on); its current rates are this answer's, its totals add
 * up, its maxima keep the highest rate; a row not in this answer shows 0b, one unseen for
 * 120 s goes, as do rows of interfaces no longer shown. Sorted by current in + out, then by
 * when last seen. Stock stores the current rate from `rate_bits` + direction (without the
 * underscore: undefined, which jQuery's `.data()` ignores), so its rows only ever sort by
 * when last seen (upstream-php-bugs.md row 122); here the sort reads `rate_bits_in`/`_out`
 * as the code intends. */
export function talkers(
  rows: Talker[],
  answer: TopAnswer,
  now: number,
  shown: string[],
): Talker[] {
  const stamp = Math.trunc(now / 1000);
  const seen = new Date(now).toISOString();
  const next = rows.map((row) => ({ ...row }));
  for (const [intf, { records }] of Object.entries(answer)) {
    for (const item of records ?? []) {
      let row = next.find((each) => each.address === item.address);
      if (!row) {
        row = {
          address: item.address,
          rname: item.rname ?? "",
          intf,
          bpsIn: 0,
          bpsOut: 0,
          maxIn: 0,
          maxOut: 0,
          rateIn: "0b",
          rateOut: "0b",
          maxInText: "0b",
          maxOutText: "0b",
          totalIn: 0,
          totalOut: 0,
          lastSeen: stamp,
          seen,
        };
        next.push(row);
      }
      row.lastSeen = stamp;
      row.seen = seen;
      row.bpsIn = item.rate_bits_in ?? 0;
      row.bpsOut = item.rate_bits_out ?? 0;
      row.rateIn = item.rate_in ?? "";
      row.rateOut = item.rate_out ?? "";
      row.totalIn += item.cumulative_bytes_in ?? 0;
      row.totalOut += item.cumulative_bytes_out ?? 0;
      if (row.maxIn < row.bpsIn) {
        row.maxIn = row.bpsIn;
        row.maxInText = row.rateIn;
      }
      if (row.maxOut < row.bpsOut) {
        row.maxOut = row.bpsOut;
        row.maxOutText = row.rateOut;
      }
    }
  }
  return next
    .filter((row) => row.lastSeen >= stamp - 120 && shown.includes(row.intf))
    .map((row) =>
      row.lastSeen === stamp
        ? row
        : { ...row, bpsIn: 0, bpsOut: 0, rateIn: "0b", rateOut: "0b" },
    )
    .sort((a, b) => {
      const totalA = a.bpsIn + a.bpsOut;
      const totalB = b.bpsIn + b.bpsOut;
      if (totalA === 0 && totalB === 0) return b.lastSeen - a.lastSeen;
      return totalB - totalA;
    });
}

/** The stock page's localStorage, read and written only where the browser lets it. */
function remembered(key: string): string | null {
  try {
    return window.localStorage.getItem(`${STORE}${key}`);
  } catch {
    return null;
  }
}

function remember(key: string, value: string) {
  try {
    window.localStorage.setItem(`${STORE}${key}`, value);
  } catch {
    // A browser without storage keeps the choice for the page's life only.
  }
}

const INTERVALS: Array<[string, string]> = [
  ["500", "500 Milliseconds"],
  ["1000", "1 Second"],
  ["2000", "2 Seconds"],
  ["5000", "5 Seconds"],
  ["10000", "10 Seconds"],
];

const TOPS: Array<[string, string]> = [
  ["10000000", "10 Mbps"],
  ["50000000", "50 Mbps"],
  ["100000000", "100 Mbps"],
  ["250000000", "250 Mbps"],
  ["500000000", "500 Mbps"],
  ["1000000000", "1 Gbps"],
  ["2500000000", "2.5 Gbps"],
  ["5000000000", "5 Gbps"],
  ["10000000000", "10 Gbps"],
  ["25000000000", "25 Gbps"],
  ["50000000000", "50 Gbps"],
  ["100000000000", "100 Gbps"],
];

/** A stored choice when it is one of `options`, else `fallback` (what the stock select
 * shows when the stored value matches none of its options). */
function choice(key: string, options: string[], fallback: string): string {
  const stored = remembered(key);
  return stored !== null && options.includes(stored) ? stored : fallback;
}

/** How long traffic_top.py's iftop listens (`-s 2`), which paces stock's top hosts. */
const IFTOP = 2_000;

/** How long points are kept: the longest window, with room for a late answer. */
const KEEP = 60_000;

function keep<T extends { x: number }>(points: T[], now: number): T[] {
  return points.filter((point) => point.x >= now - KEEP);
}

type Points = Record<string, Array<{ x: number; y: number }>>;
type Bubbles = Record<
  string,
  Array<{ x: number; y: number; r: number; z: string }>
>;

export function DiagnosticsTraffic() {
  const t = useTranslations();
  const id = useId();
  const [tab, setTab] = useState<"graph" | "toptalkers">("graph");
  const [initial, setInitial] = useState<TrafficAnswer | null>(null);
  const [selected, setSelected] = useState<string[]>(() => {
    const stored = remembered("interface");
    return stored === null ? ["lan", "wan"] : stored.split(",");
  });
  const [interval, setIntervalChoice] = useState(() =>
    choice(
      "interval",
      INTERVALS.map(([value]) => value),
      "2000",
    ),
  );
  const tops = TOPS.map(([value]) => value);
  const [maxIn, setMaxIn] = useState(() => choice("max_in_bps", tops, ""));
  const [maxOut, setMaxOut] = useState(() => choice("max_out_bps", tops, ""));
  const [rx, setRx] = useState<Points>({});
  const [tx, setTx] = useState<Points>({});
  const [topIn, setTopIn] = useState<Bubbles>({});
  const [topOut, setTopOut] = useState<Bubbles>({});
  const [rows, setRows] = useState<Talker[]>([]);
  const alive = useRef(true);
  const last = useRef<TrafficAnswer | null>(null);
  // The choices as the pollers read them between renders.
  const selectedRef = useRef(selected);
  const intervalRef = useRef(interval);
  useEffect(() => {
    selectedRef.current = selected;
    intervalRef.current = interval;
  }, [selected, interval]);
  // The top hosts' call on its way, which any new round waits for.
  const topPending = useRef<Promise<void> | null>(null);

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  // The first answer names the interfaces; the counters' first rates come from the next.
  useEffect(() => {
    call<TrafficAnswer>("GET", `${API}interface`).then(
      (data) => {
        if (!alive.current || !data?.interfaces) return;
        last.current = data;
        // Only the box's interfaces can be selected: a stored or default one it hasn't
        // (`wan` on a box without one) isn't.
        setSelected((chosen) =>
          chosen.filter((name) => name in data.interfaces),
        );
        setInitial(data);
      },
      () => undefined,
    );
  }, []);

  // The counters, every interval.
  useEffect(() => {
    if (!initial) return;
    const period = Number(interval);
    let timer: ReturnType<typeof setTimeout> | undefined;
    const poll = () => {
      call<TrafficAnswer>("GET", `${API}interface`).then(
        (data) => {
          if (!alive.current || !data?.interfaces || !last.current) return;
          // Both rates from this answer and the one before, worked out before any update:
          // React runs the updaters later, when `last` already holds this answer.
          const previous = last.current;
          last.current = data;
          const now = Date.now();
          const add = (found: Map<string, number>) => (points: Points) => {
            const next: Points = {};
            for (const name of Object.keys(data.interfaces)) {
              const rate = found.get(name);
              const kept = keep(points[name] ?? [], now);
              next[name] =
                rate === undefined ? kept : [...kept, { x: now, y: rate }];
            }
            return next;
          };
          setRx(add(rates(previous, data, "bytes received")));
          setTx(add(rates(previous, data, "bytes transmitted")));
        },
        () => undefined,
      );
      timer = setTimeout(poll, period);
    };
    poll();
    return () => {
      if (timer !== undefined) clearTimeout(timer);
    };
  }, [initial, interval]);

  // The top hosts: again as soon as they answer (stock asks at once; iftop's two seconds
  // pace it, so a quicker answer waits out the rest of those two seconds, or of a shorter
  // interval), after the interval when the call fails; never two at once (a new round
  // waits for the call on its way), and not while no interface is selected.
  const asking = selected.length > 0 && initial !== null;
  useEffect(() => {
    if (!asking) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const poll = () => {
      if (stopped || !alive.current) return;
      if (topPending.current) {
        void topPending.current.then(poll);
        return;
      }
      const shown = selectedRef.current;
      if (!shown.length) return;
      const started = Date.now();
      const answered = (data: TopAnswer) => {
        if (stopped || !alive.current) return;
        const now = Date.now();
        const add = (field: "in" | "out") => (points: Bubbles) => {
          const next: Bubbles = {};
          for (const [name, bubbles] of Object.entries(points))
            next[name] = keep(bubbles, now);
          for (const [name, { records }] of Object.entries(data ?? {}))
            next[name] = [
              ...(next[name] ?? []),
              ...(records ?? []).map((record) => ({
                x: now,
                y: record[`rate_bits_${field}`] ?? 0,
                r: 4,
                z: record.address,
              })),
            ];
          return next;
        };
        setTopIn(add("in"));
        setTopOut(add("out"));
        setRows((before) =>
          talkers(before, data ?? {}, now, selectedRef.current),
        );
        const pace = Math.min(Number(intervalRef.current), IFTOP);
        const rest = pace - (now - started);
        if (rest > 0) timer = setTimeout(poll, rest);
        else poll();
      };
      const failed = () => {
        if (!stopped && alive.current)
          timer = setTimeout(poll, Number(intervalRef.current));
      };
      topPending.current = call<TopAnswer>(
        "GET",
        `${API}top/${shown.join(",")}`,
      ).then(
        (data) => {
          topPending.current = null;
          answered(data);
        },
        () => {
          topPending.current = null;
          failed();
        },
      );
    };
    poll();
    return () => {
      stopped = true;
      if (timer !== undefined) clearTimeout(timer);
    };
  }, [asking]);

  if (!initial) return <LinearProgress />;

  const names = Object.keys(initial.interfaces);
  const color = (name: string) =>
    CLASSIC_TEN[names.indexOf(name) % CLASSIC_TEN.length];
  const label = (name: string) =>
    String(initial.interfaces[name]?.name ?? name);
  const lines = (points: Points): Series[] =>
    names
      .filter((name) => selected.includes(name))
      .map((name) => ({
        label: label(name),
        color: color(name),
        points: points[name] ?? [],
      }));
  const bubbles = (points: Bubbles): Series[] =>
    names
      .filter((name) => selected.includes(name))
      .map((name) => ({
        label: label(name),
        color: color(name),
        points: points[name] ?? [],
      }));
  const choose = (next: string[]) => {
    setSelected(next);
    remember("interface", next.join(","));
    setRows((before) => before.filter((row) => next.includes(row.intf)));
  };
  const select = (
    key: string,
    name: string,
    value: string,
    onChange: (value: string) => void,
    options: Array<[string, string]>,
  ) => (
    <FormControl size="small" sx={{ minWidth: 160 }}>
      <InputLabel variant="standard" htmlFor={`${id}-${key}`}>
        {name}
      </InputLabel>
      <NativeSelect
        id={`${id}-${key}`}
        value={value}
        onChange={(event) => {
          onChange(event.target.value);
          remember(key, event.target.value);
        }}
      >
        {options.map(([option, text]) => (
          <option key={option} value={option}>
            {text}
          </option>
        ))}
      </NativeSelect>
    </FormControl>
  );
  const chartBox = (child: ReactNode) => (
    <Box sx={{ flex: "1 1 400px", minWidth: 0 }}>{child}</Box>
  );
  const top = (value: string) => (value === "" ? undefined : Number(value));

  return (
    <Stack spacing={2}>
      <Stack
        direction="row"
        spacing={2}
        sx={{ flexWrap: "wrap", alignItems: "flex-end" }}
      >
        <Tabs value={tab} onChange={(_, value) => setTab(value as typeof tab)}>
          <Tab value="graph" label={t("Graph")} />
          <Tab value="toptalkers" label={t("Top talkers")} />
        </Tabs>
        <Box sx={{ flexGrow: 1 }} />
        {select(
          "interval",
          t("Interval"),
          interval,
          setIntervalChoice,
          INTERVALS.map(([value, text]) => {
            const [count, unit] = text.split(" ");
            return [value, `${count} ${t(unit ?? "")}`];
          }),
        )}
        {select("max_in_bps", t("Max in"), maxIn, setMaxIn, [
          ["", t("Auto in")],
          ...TOPS,
        ])}
        {select("max_out_bps", t("Max out"), maxOut, setMaxOut, [
          ["", t("Auto out")],
          ...TOPS,
        ])}
        <FormControl size="small" sx={{ minWidth: 160 }}>
          <InputLabel variant="standard" shrink htmlFor={`${id}-interfaces`}>
            {t("Interfaces")}
          </InputLabel>
          <NativeSelect
            id={`${id}-interfaces`}
            value={selected}
            onChange={(event) =>
              choose(
                Array.from(
                  event.target.selectedOptions,
                  (option) => option.value,
                ),
              )
            }
            inputProps={{ multiple: true, size: Math.min(names.length, 4) }}
          >
            {names.map((name) => (
              <option
                key={name}
                value={name}
                style={{ borderLeft: `6px solid ${color(name)}` }}
              >
                {label(name)}
              </option>
            ))}
          </NativeSelect>
        </FormControl>
      </Stack>
      {tab === "graph" && (
        <Stack spacing={2}>
          <Stack direction="row" sx={{ flexWrap: "wrap", gap: 2 }}>
            {chartBox(
              <TimeChart
                title={t("In (bps)")}
                series={lines(rx)}
                logarithmic={false}
                window={20_000}
                max={top(maxIn)}
              />,
            )}
            {chartBox(
              <TimeChart
                title={t("Out (bps)")}
                series={lines(tx)}
                logarithmic={false}
                window={20_000}
                max={top(maxOut)}
              />,
            )}
          </Stack>
          <Stack direction="row" sx={{ flexWrap: "wrap", gap: 2 }}>
            {chartBox(
              <TimeChart
                title={t("Top hosts in (bps)")}
                series={bubbles(topIn)}
                logarithmic={false}
                bubbles
                window={40_000}
              />,
            )}
            {chartBox(
              <TimeChart
                title={t("Top hosts out (bps)")}
                series={bubbles(topOut)}
                logarithmic={false}
                bubbles
                window={40_000}
              />,
            )}
          </Stack>
        </Stack>
      )}
      {tab === "toptalkers" && (
        <Paper variant="outlined" sx={{ overflowX: "auto" }}>
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell />
                <TableCell>{t("Address")}</TableCell>
                <TableCell>{t("In (bps)")}</TableCell>
                <TableCell>{t("Out (bps)")}</TableCell>
                <TableCell>{t("In max(bps)")}</TableCell>
                <TableCell>{t("Out max(bps)")}</TableCell>
                <TableCell>{t("Total In")}</TableCell>
                <TableCell>{t("Total Out")}</TableCell>
                <TableCell>{t("Timestamp")}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.map((row) => (
                <TableRow key={row.address}>
                  <TableCell>
                    <Box
                      component="span"
                      sx={{
                        px: 1,
                        py: 0.25,
                        borderRadius: 1,
                        color: "#fff",
                        bgcolor: color(row.intf),
                      }}
                    >
                      {label(row.intf)}
                    </Box>
                  </TableCell>
                  <TableCell>
                    {row.rname ? (
                      <>
                        {row.rname}{" "}
                        <Typography component="small" variant="body2">
                          ({row.address})
                        </Typography>
                      </>
                    ) : (
                      row.address
                    )}
                  </TableCell>
                  <TableCell>{row.rateIn}</TableCell>
                  <TableCell>{row.rateOut}</TableCell>
                  <TableCell>{row.maxInText}</TableCell>
                  <TableCell>{row.maxOutText}</TableCell>
                  <TableCell>{byteFormat(row.totalIn, 0)}</TableCell>
                  <TableCell>{byteFormat(row.totalOut, 0)}</TableCell>
                  <TableCell>{row.seen}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Paper>
      )}
    </Stack>
  );
}
