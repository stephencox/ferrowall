// views/OPNsense/Diagnostics/fw_stats.volt: Firewall: Log Files: Overview. The log counted
// by a field (`firewall/stats?group_by=`), a tab each, the page's hash picking one (#action
// at first, each pick put in the history): a donut of the counts, each slice of 5% or more
// labelled with its share, a legend, and the counts in a table headed by the tab's name.
import Box from "@mui/material/Box";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import Typography from "@mui/material/Typography";
import { useEffect, useState } from "react";
import { call } from "../../api";
import { useTranslations } from "../../i18n";
import { peek } from "../../lastData";
import { ListTable } from "../../table/ListTable";

const API = "/api/diagnostics/firewall/";

interface Count {
  label: string | number;
  value: number;
}

/** nvd3's category colors, as the stock donut uses them. */
const COLORS = [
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
  "#aec7e8",
];

/** A donut slice from `start` to `end` (fractions of the circle). */
function arc(start: number, end: number, outer: number, inner: number): string {
  const point = (share: number, radius: number) => {
    const angle = share * 2 * Math.PI - Math.PI / 2;
    return `${(radius * Math.cos(angle)).toFixed(3)} ${(radius * Math.sin(angle)).toFixed(3)}`;
  };
  // A whole circle is drawn as two halves.
  if (end - start >= 1)
    return `${arc(0, 0.5, outer, inner)} ${arc(0.5, 1, outer, inner)}`;
  const large = end - start > 0.5 ? 1 : 0;
  return [
    `M ${point(start, outer)}`,
    `A ${outer} ${outer} 0 ${large} 1 ${point(end, outer)}`,
    `L ${point(end, inner)}`,
    `A ${inner} ${inner} 0 ${large} 0 ${point(start, inner)}`,
    "Z",
  ].join(" ");
}

/** The counts kept from this session's last answer for `group`. */
function kept(group: string): Count[] | undefined {
  const found = peek<Count[] | null>("GET", `${API}stats?group_by=${group}`);
  return Array.isArray(found) ? found : undefined;
}

/** nvd3's pieChart: donut (ratio .35), percent labels over .05, the legend beside it. */
function Donut({ counts }: { counts: Count[] }) {
  const total = counts.reduce((sum, count) => sum + count.value, 0);
  const outer = 180;
  const inner = outer * 0.35;
  // Each slice's start and end, as shares of the whole.
  const bounds: [number, number][] = [];
  for (const count of counts) {
    const start = bounds.at(-1)?.[1] ?? 0;
    bounds.push([start, start + (total > 0 ? count.value / total : 0)]);
  }
  const slices = counts.map((count, index) => {
    const [start, end] = bounds[index] ?? [0, 0];
    const share = end - start;
    const middle = (start + end) / 2;
    const angle = middle * 2 * Math.PI - Math.PI / 2;
    const radius = (outer + inner) / 2;
    return (
      <g key={String(count.label)}>
        <path
          d={arc(start, end, outer, inner)}
          fill={COLORS[index % COLORS.length]}
          aria-label={`${String(count.label)}: ${String(count.value)}`}
        />
        {share >= 0.05 && (
          <text
            x={radius * Math.cos(angle)}
            y={radius * Math.sin(angle)}
            textAnchor="middle"
            dominantBaseline="middle"
            fontSize={12}
          >
            {`${String(Math.round(share * 100))}%`}
          </text>
        )}
      </g>
    );
  });
  return (
    <Stack direction="row" spacing={2} sx={{ alignItems: "center" }}>
      <Box component="svg" viewBox="-190 -190 380 380" sx={{ height: 400 }}>
        {slices}
      </Box>
      <Stack spacing={0.5}>
        {counts.map((count, index) => (
          <Stack
            key={String(count.label)}
            direction="row"
            spacing={1}
            sx={{ alignItems: "center" }}
          >
            <Box
              sx={{
                width: 12,
                height: 12,
                borderRadius: "50%",
                bgcolor: COLORS[index % COLORS.length],
              }}
            />
            <Typography variant="body2">{String(count.label)}</Typography>
          </Stack>
        ))}
      </Stack>
    </Stack>
  );
}

export function DiagnosticsFwStats() {
  const t = useTranslations();
  const tabs: [string, string][] = [
    ["action", t("Actions")],
    ["interface", t("Interfaces")],
    ["protoname", t("Protocols")],
    ["src", t("Source IPs")],
    ["dst", t("Destination IPs")],
    ["srcport", t("Source Ports")],
    ["dstport", t("Destination Ports")],
  ];
  const fromHash = () => {
    const hash = window.location.hash.slice(1);
    return tabs.some(([key]) => key === hash) ? hash : "action";
  };
  const [tab, setTab] = useState(fromHash);
  // A tab seen before this session shows its last counts at once, marked as updating, until
  // the fresh ones replace them.
  const [counts, setCounts] = useState<Count[]>(() => kept(tab) ?? []);
  const [refreshing, setRefreshing] = useState(() => kept(tab) !== undefined);
  useEffect(() => {
    const changed = () => setTab(fromHash());
    window.addEventListener("hashchange", changed);
    return () => window.removeEventListener("hashchange", changed);
  });
  const [asked, setAsked] = useState(tab);
  if (tab !== asked) {
    setAsked(tab);
    const found = kept(tab);
    if (found) setCounts(found);
    setRefreshing(found !== undefined);
  }
  useEffect(() => {
    let current = true;
    // Kept counts shown give way to the failure: none rather than old ones as if fresh.
    const showingKept = kept(tab) !== undefined;
    call<Count[] | null>("GET", `${API}stats?group_by=${tab}`).then(
      (found) => {
        if (!current) return;
        setCounts(Array.isArray(found) ? found : []);
        setRefreshing(false);
      },
      () => {
        if (!current) return;
        if (showingKept) setCounts([]);
        setRefreshing(false);
      },
    );
    return () => {
      current = false;
    };
  }, [tab]);
  const heading = tabs.find(([key]) => key === tab)?.[1] ?? "";
  return (
    <Stack spacing={2}>
      <Tabs
        value={tab}
        variant="scrollable"
        onChange={(_, value: string) => {
          setTab(value);
          window.history.pushState(null, "", `#${value}`);
        }}
      >
        {tabs.map(([key, caption]) => (
          <Tab key={key} value={key} label={caption} />
        ))}
      </Tabs>
      <Paper sx={{ p: 2, position: "relative" }}>
        {refreshing && (
          <LinearProgress
            aria-label={t("Updating")}
            sx={{ position: "absolute", top: 0, left: 0, right: 0, height: 2 }}
          />
        )}
        <Donut counts={counts} />
        <ListTable
          size="small"
          rows={counts}
          rowKey={(count) => String(count.label)}
          columns={[
            {
              id: "label",
              header: heading,
              cell: (count) => String(count.label),
            },
            { id: "value", header: "#", cell: (count) => count.value },
          ]}
        />
      </Paper>
    </Stack>
  );
}
