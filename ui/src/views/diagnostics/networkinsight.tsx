// views/OPNsense/Diagnostics/networkinsight.volt: Reporting: Insight, over NetFlow's
// locally collected flows. Without local collection only Info says so, with a link to
// NetFlow. Totals: the interfaces' bits per second in and out over the chosen period
// (`networkinsight/timeserie`), the top ports and sources of one interface as pies (a
// click opens Details filtered by the slice; sources optionally named by reverse lookup),
// and its packets and bytes in, out and in all. Details: the flows of chosen UTC days,
// filtered by interface, port and addresses as typed. Export: one aggregate's CSV.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import FormControlLabel from "@mui/material/FormControlLabel";
import Link from "@mui/material/Link";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableFooter from "@mui/material/TableFooter";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import Tabs from "@mui/material/Tabs";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useEffect, useState } from "react";
import { call } from "../../api";
import { PieChart, type Slice } from "../../charts/PieChart";
import { TimeChart, type Series } from "../../charts/TimeChart";
import { Choice } from "../../forms/Choice";
import { byteFormat } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { useRequest } from "../../request";
import { keyer } from "../../unique";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
} from "../../table/stack";

const API = "/api/diagnostics/networkinsight/";

/** The Totals period choices: value, duration (s), resolution (s), label. */
const PERIODS: Array<[string, number, number, string]> = [
  ["2h", 7200, 30, "Last 2 hours, 30 second average"],
  ["8h", 28800, 300, "Last 8 hours, 5 minute average"],
  ["24h", 86400, 300, "Last 24 hours, 5 minute average"],
  ["7d", 604800, 3600, "7 days, 1 hour average"],
  ["14d", 1209600, 3600, "14 days, 1 hour average"],
  ["30d", 2592000, 86400, "30 days, 24 hour average"],
  ["60d", 5184000, 86400, "60 days, 24 hour average"],
  ["90d", 7776000, 86400, "90 days, 24 hour average"],
  ["182d", 15724800, 86400, "182 days, 24 hour average"],
  ["1y", 31536000, 86400, "Last year, 24 hour average"],
];

/** `get_time_select()`: the period up to `now` (ms), its start rounded down to the hour. */
export function timeRange(
  choice: string,
  now: number,
): { from: number; to: number; resolution: number } {
  const [, duration, resolution] = PERIODS.find(
    ([value]) => value === choice,
  ) ??
    PERIODS[0] ?? ["", 7200, 30];
  const to = Math.round(now / 1000);
  return {
    from: Math.floor((to - duration) / 3600) * 3600,
    to,
    resolution,
  };
}

/** The Details and Export dates: the last 62 UTC days, newest first, each from 00:00:00
 * to 23:59:59, labelled `YYYY-MM-DD`. */
export function detailDays(
  now: number,
): Array<{ from: number; to: number; label: string }> {
  const today = new Date(now);
  const begin = Date.UTC(
    today.getUTCFullYear(),
    today.getUTCMonth(),
    today.getUTCDate(),
  );
  const day = 24 * 60 * 60 * 1000;
  return Array.from({ length: 62 }, (_, index) => {
    const from = (begin - day * index) / 1000;
    return {
      from,
      to: Math.trunc((begin + day - 1000 - day * index) / 1000),
      label: new Date(from * 1000).toISOString().slice(0, 10),
    };
  });
}

/** d3's `,.2s`: two significant digits with an SI prefix (the pies' values). */
function si(value: number): string {
  if (value === 0) return "0";
  const prefixes = ["", "k", "M", "G", "T", "P", "E", "Z", "Y"];
  const index = Math.max(
    0,
    Math.min(8, Math.floor(Math.log10(Math.abs(value)) / 3)),
  );
  const scaled = value / 10 ** (index * 3);
  const digits = scaled.toPrecision(2);
  const text = digits.includes("e") ? String(Number(digits)) : digits;
  return `${text}${prefixes[index] ?? ""}`;
}

/** `grid_totals()`'s figure: by 1024 for bytes, 1000 for packets, two decimals. */
function scaled(value: number, base: number): string {
  const types = ["", "K", "M", "G", "T", "P", "E", "Z", "Y"];
  const index = Math.floor(Math.log(value) / Math.log(base));
  return `${(value / base ** index).toFixed(2)} ${types[index] ?? ""}`;
}

interface Timeserie {
  key: string;
  values: Array<[number, number]>;
  interface?: string;
  direction?: string;
}

type TopRecord = Record<string, string | number | undefined>;

/** A GET with a query, as jQuery's `ajaxGet()` sends one. */
function asked<T>(path: string, query?: URLSearchParams): Promise<T> {
  const text = query?.toString();
  return call<T>("GET", text ? `${path}?${text}` : path);
}

const filterQuery = (fields: string[], values: string[]) =>
  new URLSearchParams({
    filter_field: fields.join(","),
    filter_value: values.join(","),
  });

/** What Details is asked with. */
interface DetailFilter {
  from: string;
  to: string;
  intf: string;
  port: string;
  dst: string;
  src: string;
}

type TabName = "info" | "totals" | "details" | "export";

export function DiagnosticsInsight() {
  const t = useTranslations();
  const [local, setLocal] = useState<boolean>();
  const [tab, setTab] = useState<TabName>("totals");
  // When Totals was last shown: the volt asks it again each time its tab is shown.
  const [shown, setShown] = useState(() => Date.now());
  const [interfaces, setInterfaces] = useState<Array<[string, string]>>([]);
  const [aggregators, setAggregators] = useState<Record<string, number[]>>({});
  // The days as the page was opened (the volt builds its lists once, on startup).
  const [days] = useState(() => detailDays(Date.now()));
  const [filter, setFilter] = useState<DetailFilter>(() => ({
    from: String(days[0]?.from ?? ""),
    to: String(days[0]?.to ?? ""),
    intf: "",
    port: "",
    dst: "",
    src: "",
  }));
  // The filter Details was last asked with (Refresh, Enter or a pie's click).
  const [query, setQuery] = useState<DetailFilter | null>(null);
  useEffect(() => {
    let current = true;
    call<{ local?: number | string }>(
      "GET",
      "/api/diagnostics/netflow/is_enabled",
    ).then(
      (answer) => {
        if (!current) return;
        const on = String(answer.local ?? 0) !== "0";
        setLocal(on);
        if (!on) {
          setTab("info");
          return;
        }
        call<Record<string, string> | never[]>(
          "GET",
          `${API}get_interfaces`,
        ).then(
          (names) => {
            if (!current) return;
            const listed = Object.entries(Array.isArray(names) ? {} : names);
            setInterfaces(listed);
            setFilter((before) => ({ ...before, intf: listed[0]?.[0] ?? "" }));
          },
          () => undefined,
        );
        call<{ aggregators?: Record<string, { resolutions: number[] }> }>(
          "GET",
          `${API}get_metadata`,
        ).then(
          (metadata) => {
            if (!current) return;
            setAggregators(
              Object.fromEntries(
                Object.entries(metadata.aggregators ?? {}).map(
                  ([name, { resolutions }]) => [name, resolutions],
                ),
              ),
            );
          },
          () => undefined,
        );
      },
      () => {
        if (current) setLocal(false);
      },
    );
    return () => {
      current = false;
    };
  }, []);
  if (local === undefined) return <LinearProgress />;
  const openDetails = (next: Partial<DetailFilter>) => {
    const chosen = { ...filter, ...next };
    setFilter(chosen);
    setQuery(chosen);
    setTab("details");
  };
  return (
    <Stack spacing={2}>
      <Tabs
        value={tab}
        onChange={(_, next: TabName) => {
          setTab(next);
          if (next === "totals") setShown(Date.now());
        }}
      >
        {!local && <Tab value="info" label={t("Info")} />}
        <Tab value="totals" label={t("Totals")} />
        <Tab value="details" label={t("Details")} />
        <Tab value="export" label={t("Export")} />
      </Tabs>
      {tab === "info" && (
        <Alert severity="info">
          {t(
            "Local data collection is not enabled at the moment, please configure netflow first",
          )}
          <br />
          <Link href="/ui/diagnostics/netflow">
            {t("Go to netflow configuration")}
          </Link>
        </Alert>
      )}
      {/* Each panel stays mounted (hidden when not shown), keeping its choices. */}
      {local && interfaces.length > 0 && (
        <Box hidden={tab !== "totals"}>
          <Totals
            interfaces={interfaces}
            onDetails={openDetails}
            shown={shown}
          />
        </Box>
      )}
      {local && (
        <Box hidden={tab !== "details"}>
          <Details
            days={days}
            interfaces={interfaces}
            filter={filter}
            onFilter={setFilter}
            query={query}
            onAsk={() => setQuery({ ...filter })}
          />
        </Box>
      )}
      {local && (
        <Box hidden={tab !== "export"}>
          <Export days={days} aggregators={aggregators} />
        </Box>
      )}
    </Stack>
  );
}

/** The Totals tab. */
function Totals({
  interfaces,
  onDetails,
  shown,
}: {
  interfaces: Array<[string, string]>;
  onDetails: (filter: Partial<DetailFilter>) => void;
  /** When the tab was last shown (ms): everything is asked again up to then. */
  shown: number;
}) {
  const t = useTranslations();
  const [period, setPeriod] = useState("2h");
  const [intf, setIntf] = useState(interfaces[0]?.[0] ?? "");
  const [lookup, setLookup] = useState(false);
  const [series, setSeries] = useState<Timeserie[]>([]);
  const [ports, setPorts] = useState<TopRecord[]>([]);
  const [sources, setSources] = useState<TopRecord[]>([]);
  const [names, setNames] = useState<Record<string, string>>({});
  const [totals, setTotals] = useState<Record<string, string[]>>({});
  // One clock read per choice, so every call of it asks the same period.
  const [picked, setPicked] = useState(() => Date.now());
  const now = Math.max(picked, shown);
  const range = timeRange(period, now);
  const times = `${range.from}/${range.to}`;
  // Each read is asked again, up to then, whenever the tab is shown.
  const [seriesRead] = useRequest({
    times,
    resolution: range.resolution,
    shown,
  });
  const [topRead] = useRequest({ times, intf, shown });

  useEffect(() => {
    let current = true;
    asked<Timeserie[]>(
      `${API}timeserie/FlowInterfaceTotals/bps/${seriesRead.times}/${seriesRead.resolution}/if,direction`,
    ).then(
      (data) => {
        if (current) setSeries(Array.isArray(data) ? data : []);
      },
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [seriesRead]);

  useEffect(() => {
    let current = true;
    const { times, intf } = topRead;
    const query = filterQuery(["if"], [intf]);
    asked<TopRecord[]>(
      `${API}top/FlowDstPortTotals/${times}/dst_port,protocol/octets/25/`,
      query,
    ).then(
      (data) => {
        if (current) setPorts(Array.isArray(data) ? data : []);
      },
      () => undefined,
    );
    asked<TopRecord[]>(
      `${API}top/FlowSourceAddrTotals/${times}/src_addr/octets/25/`,
      query,
    ).then(
      (data) => {
        if (current) setSources(Array.isArray(data) ? data : []);
      },
      () => undefined,
    );
    for (const measure of ["octets", "packets"]) {
      asked<TopRecord[]>(
        `${API}top/FlowInterfaceTotals/${times}/direction/${measure}/25/`,
        query,
      ).then(
        (data) => {
          if (!current) return;
          const base = measure === "octets" ? 1024 : 1000;
          let inbound = "0";
          let outbound = "0";
          let total = 0;
          for (const item of Array.isArray(data) ? data : []) {
            const value = Number(item.total ?? 0);
            if (item.direction === "in") inbound = scaled(value, base);
            else outbound = scaled(value, base);
            total += value;
          }
          const all = total > 0 ? scaled(total, base) : "0";
          setTotals((before) => ({
            ...before,
            [measure]: [inbound, outbound, all],
          }));
        },
        () => undefined,
      );
    }
    return () => {
      current = false;
    };
  }, [topRead]);

  useEffect(() => {
    if (!lookup) return;
    let current = true;
    const query = new URLSearchParams();
    for (const item of sources)
      if (item.src_addr) query.append("address[]", String(item.src_addr));
    asked<Record<string, string>>(
      "/api/diagnostics/dns/reverse_lookup",
      query,
    ).then(
      (found) => {
        if (current) setNames(found && !Array.isArray(found) ? found : {});
      },
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [lookup, sources]);

  const lines = (direction: string): Series[] =>
    series
      .filter((item) => item.direction === direction)
      .map((item) => ({
        label: item.interface ?? "-",
        points: item.values.map(([x, y]) => ({ x, y: Math.trunc(y) })),
      }));
  const portSlices: Slice[] = ports.map((item) => ({
    label: String(item.label ?? ""),
    value: Number(item.total ?? 0),
  }));
  const sourceLabel = (item: TopRecord) => {
    const address = String(item.src_addr ?? "");
    if (lookup && names[address]) return names[address] ?? address;
    return address === "" ? "(other)" : address;
  };
  const sourceSlices: Slice[] = sources.map((item) => ({
    label: sourceLabel(item),
    value: Number(item.total ?? 0),
  }));
  const row = (name: string, measure: string) => {
    const [inbound, outbound, all] = totals[measure] ?? ["0", "0", "0"];
    return (
      <TableRow>
        <TableCell>{name}</TableCell>
        <TableCell>{inbound}</TableCell>
        <TableCell>{outbound}</TableCell>
        <TableCell>{all}</TableCell>
      </TableRow>
    );
  };
  return (
    <Stack spacing={2}>
      <Box>
        <Choice
          label={t("Time range")}
          value={period}
          options={PERIODS.map(([value, , , text]) => [value, t(text)])}
          onChange={(value) => {
            setPeriod(value);
            setPicked(Date.now());
          }}
        />
      </Box>
      <Paper variant="outlined" sx={{ p: 2 }}>
        <Typography variant="h6" component="h2">
          {t("Interface totals (bits/sec)")}
        </Typography>
        <Typography variant="caption">{t("IN")}</Typography>
        <TimeChart
          title={t("IN")}
          series={lines("in")}
          logarithmic={false}
          stepped
          readout
        />
        <Typography variant="caption">{t("OUT")}</Typography>
        <TimeChart
          title={t("OUT")}
          series={lines("out")}
          logarithmic={false}
          stepped
          readout
        />
      </Paper>
      <Paper variant="outlined" sx={{ p: 2 }}>
        <Stack spacing={2}>
          <Typography variant="h6" component="h2">
            {t("Top usage ports / sources (bytes)")}
          </Typography>
          <Stack direction="row" spacing={2} sx={{ alignItems: "flex-end" }}>
            <Choice
              label={t("Interface")}
              value={intf}
              options={interfaces}
              onChange={setIntf}
            />
            <FormControlLabel
              control={
                <Checkbox
                  checked={lookup}
                  onChange={(event) => setLookup(event.target.checked)}
                />
              }
              label={t("Reverse lookup")}
            />
          </Stack>
          <Stack direction="row" sx={{ flexWrap: "wrap", gap: 2 }}>
            <Box sx={{ flex: "1 1 300px" }}>
              <PieChart
                title={t("Top usage ports")}
                slices={portSlices}
                format={si}
                empty={t("No data")}
                onSlice={(slice) => {
                  const item = ports[portSlices.indexOf(slice)];
                  const port = String(item?.dst_port ?? "");
                  if (port !== "") onDetails({ intf, port, src: "", dst: "" });
                }}
              />
            </Box>
            <Box sx={{ flex: "1 1 300px" }}>
              <PieChart
                title={t("Top usage sources")}
                slices={sourceSlices}
                format={si}
                empty={t("No data")}
                onSlice={(slice) => {
                  const item = sources[sourceSlices.indexOf(slice)];
                  const address = String(item?.src_addr ?? "");
                  if (address !== "")
                    onDetails({ intf, port: "", dst: "", src: address });
                }}
              />
            </Box>
          </Stack>
          <Typography variant="caption">
            {t("click on pie for details")}
          </Typography>
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell />
                <TableCell>{t("In")}</TableCell>
                <TableCell>{t("Out")}</TableCell>
                <TableCell>{t("Total")}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {row(t("Packets"), "packets")}
              {row(t("Bytes"), "octets")}
            </TableBody>
          </Table>
        </Stack>
      </Paper>
    </Stack>
  );
}

/** The Details tab, asking with each new `query`. */
function Details({
  days,
  interfaces,
  filter,
  onFilter,
  query,
  onAsk,
}: {
  days: Array<{ from: number; to: number; label: string }>;
  interfaces: Array<[string, string]>;
  filter: DetailFilter;
  onFilter: (filter: DetailFilter) => void;
  query: DetailFilter | null;
  onAsk: () => void;
}) {
  const t = useTranslations();
  const [rows, setRows] = useState<TopRecord[]>([]);
  useEffect(() => {
    if (!query) return;
    let current = true;
    // grid_details(): each non-empty filter in this order, its value as typed.
    const fields: string[] = [];
    const values: string[] = [];
    for (const [field, value] of [
      ["if", query.intf],
      ["service_port", query.port],
      ["src_addr", query.src],
      ["dst_addr", query.dst],
    ] as const) {
      if (value !== "") {
        fields.push(field);
        values.push(value);
      }
    }
    asked<TopRecord[]>(
      `${API}top/FlowSourceAddrDetails/${query.from}/${query.to}/service_port,protocol,if,src_addr,dst_addr/octets/100/`,
      filterQuery(fields, values),
    ).then(
      (data) => {
        if (current) setRows(Array.isArray(data) ? data : []);
      },
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [query]);
  const total = rows.reduce((sum, item) => sum + Number(item.total ?? 0), 0);
  // A flow is its service, source and destination.
  const rowKey = keyer();
  const set = (key: keyof DetailFilter) => (value: string) =>
    onFilter({ ...filter, [key]: value });
  const text = (key: "port" | "dst" | "src", label: string) => (
    <TextField
      size="small"
      label={label}
      value={filter[key]}
      onChange={(event) => set(key)(event.target.value)}
      onKeyDown={(event) => {
        if (event.key === "Enter") onAsk();
      }}
    />
  );
  return (
    <Stack spacing={2}>
      <Stack
        direction="row"
        spacing={2}
        sx={{ flexWrap: "wrap", alignItems: "flex-end", rowGap: 2 }}
      >
        <Choice
          label={t("Date from")}
          value={filter.from}
          options={days.map((day) => [String(day.from), day.label])}
          onChange={(value) => {
            const index = days.findIndex((day) => String(day.from) === value);
            const toIndex = days.findIndex(
              (day) => String(day.to) === filter.to,
            );
            // A "to" older than the new "from" moves with it, as the volt's change does.
            const to =
              toIndex > index
                ? String(days[index]?.to ?? filter.to)
                : filter.to;
            onFilter({ ...filter, from: value, to });
          }}
        />
        <Choice
          label={t("Date to")}
          value={filter.to}
          options={days.map((day) => [String(day.to), day.label])}
          onChange={set("to")}
        />
        <Choice
          label={t("Interface")}
          value={filter.intf}
          options={interfaces}
          onChange={set("intf")}
        />
        {text("port", t("(dst) Port"))}
        {text("dst", t("(dst) Address"))}
        {text("src", t("(src) Address"))}
        <Button variant="outlined" onClick={onAsk}>
          {t("Refresh")}
        </Button>
      </Stack>
      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell>{t("Service")}</TableCell>
            <TableCell>{t("Source")}</TableCell>
            <TableCell>{t("Destination")}</TableCell>
            <TableCell>{t("Bytes")}</TableCell>
            <TableCell>{t("Last seen")}</TableCell>
            <TableCell>%</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {rows.map((item) => {
            const share =
              total > 0 ? (Number(item.total ?? 0) / total) * 100 : 0;
            return (
              <TableRow
                key={rowKey(
                  `${String(item.label ?? "")} ${String(item.src_addr ?? "")} ${String(item.dst_addr ?? "")}`,
                )}
              >
                <TableCell>{String(item.label ?? "")}</TableCell>
                <TableCell>{String(item.src_addr ?? "")}</TableCell>
                <TableCell>{String(item.dst_addr ?? "")}</TableCell>
                <TableCell>{byteFormat(Number(item.total ?? 0), 0)}</TableCell>
                <TableCell>{String(item.last_seen_str ?? "")}</TableCell>
                <TableCell>
                  <Box
                    sx={{
                      bgcolor: "warning.light",
                      minWidth: "2em",
                      width: `${Math.trunc(share)}%`,
                      px: 0.5,
                    }}
                  >
                    {`${share.toFixed(2)} %`}
                  </Box>
                </TableCell>
              </TableRow>
            );
          })}
        </TableBody>
        <TableFooter>
          <TableRow>
            <TableCell colSpan={3}>{t("Total (selection)")}</TableCell>
            <TableCell>{byteFormat(total, 0)}</TableCell>
          </TableRow>
        </TableFooter>
      </Table>
    </Stack>
  );
}

/** The Export tab: a collection, its resolutions, the dates, and the download. */
function Export({
  days,
  aggregators,
}: {
  days: Array<{ from: number; to: number; label: string }>;
  aggregators: Record<string, number[]>;
}) {
  const t = useTranslations();
  const names = Object.keys(aggregators);
  const [collection, setCollection] = useState(names[0] ?? "");
  const chosen = collection || (names[0] ?? "");
  const resolutions = (aggregators[chosen] ?? []).map(String);
  const [resolution, setResolution] = useState("");
  const shown = resolutions.includes(resolution)
    ? resolution
    : (resolutions[0] ?? "");
  const [from, setFrom] = useState(String(days[0]?.from ?? ""));
  const [to, setTo] = useState(String(days[0]?.to ?? ""));
  return (
    <Table size="small" sx={{ ...STACKED_TABLE, maxWidth: 600 }}>
      <TableHead sx={{ display: { xs: "none", md: "table-header-group" } }}>
        <TableRow>
          <TableCell>{t("Attribute")}</TableCell>
          <TableCell>{t("Value")}</TableCell>
        </TableRow>
      </TableHead>
      <TableBody sx={STACKED_BODY}>
        <TableRow sx={STACKED_ROW}>
          <TableCell sx={stackedLabel()}>{t("Collection")}</TableCell>
          <TableCell sx={STACKED_CELL}>
            <Choice
              label={t("Collection")}
              value={chosen}
              options={names.map((name) => [name, name])}
              onChange={(value) => {
                setCollection(value);
                setResolution("");
              }}
            />
          </TableCell>
        </TableRow>
        <TableRow sx={STACKED_ROW}>
          <TableCell sx={stackedLabel()}>{t("Resolution (seconds)")}</TableCell>
          <TableCell sx={STACKED_CELL}>
            <Choice
              label={t("Resolution (seconds)")}
              value={shown}
              options={resolutions.map((value) => [value, value])}
              onChange={setResolution}
            />
          </TableCell>
        </TableRow>
        <TableRow sx={STACKED_ROW}>
          <TableCell sx={stackedLabel()}>{t("From date")}</TableCell>
          <TableCell sx={STACKED_CELL}>
            <Choice
              label={t("From date")}
              value={from}
              options={days.map((day) => [String(day.from), day.label])}
              onChange={setFrom}
            />
          </TableCell>
        </TableRow>
        <TableRow sx={STACKED_ROW}>
          <TableCell sx={stackedLabel()}>{t("To date")}</TableCell>
          <TableCell sx={STACKED_CELL}>
            <Choice
              label={t("To date")}
              value={to}
              options={days.map((day) => [String(day.to), day.label])}
              onChange={setTo}
            />
          </TableCell>
        </TableRow>
        <TableRow sx={STACKED_ROW}>
          <TableCell sx={{ display: { xs: "none", md: "table-cell" } }} />
          <TableCell>
            <Button
              size="small"
              variant="outlined"
              onClick={() =>
                window.location.assign(
                  `${API}export/${chosen}/${from}/${to}/${shown}`,
                )
              }
            >
              {t("Export")}
            </Button>
          </TableCell>
        </TableRow>
      </TableBody>
    </Table>
  );
}
