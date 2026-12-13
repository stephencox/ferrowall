// views/OPNsense/TrafficShaper/statistics.volt: Firewall: Shaper: Status. Each pipe
// (`trafficshaper/service/statistics`), its bandwidth (and delay), then its queues (weight,
// parameters), each queue's active flows and rules when asked; a pipe's packets, bytes and
// last access summed over its queues' rules, a queue's with its share of the pipe's.
import AddIcon from "@mui/icons-material/Add";
import CheckBoxOutlineBlankIcon from "@mui/icons-material/CheckBoxOutlineBlank";
import QuestionMarkIcon from "@mui/icons-material/QuestionMark";
import InfoIcon from "@mui/icons-material/InfoOutlined";
import RefreshIcon from "@mui/icons-material/Refresh";
import SwapHorizIcon from "@mui/icons-material/SwapHoriz";
import Box from "@mui/material/Box";
import Checkbox from "@mui/material/Checkbox";
import CircularProgress from "@mui/material/CircularProgress";
import FormControlLabel from "@mui/material/FormControlLabel";
import IconButton from "@mui/material/IconButton";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import Tabs from "@mui/material/Tabs";
import Tooltip from "@mui/material/Tooltip";
import Typography from "@mui/material/Typography";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { call } from "../../api";
import { useTranslations } from "../../i18n";
import {
  type ListCell,
  type ListColumn,
  ListTable,
} from "../../table/ListTable";
import { keyer } from "../../unique";

interface Flow {
  Prot?: string;
  Source?: string;
  Destination?: string;
  pkt?: number;
  bytes?: number;
  drop_pkt?: number;
  drop_bytes?: number;
}

interface Rule {
  description?: string;
  pkts?: number;
  bytes?: number;
  accessed?: string;
  accessed_epoch?: number;
}

/** An item, or one of its rules when they are shown: the list's flat rows. */
type Row =
  | { kind: "item"; key: string; item: Item }
  | { kind: "rule"; key: string; rule: Rule };

interface Item {
  type: string;
  id: string | number;
  description?: string;
  bw?: string;
  delay?: string;
  weight?: string;
  queue_params?: string;
  flows?: Flow[];
  rules?: Rule[];
}

/** `formatSizeUnits()`: G, M and k by thousands, two decimals; a whole number under 1000. */
function formatSizeUnits(value: number | undefined): string {
  const bytes = value ?? 0;
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(2)}G`;
  if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(2)}M`;
  if (bytes >= 1e3) return `${(bytes / 1e3).toFixed(2)}k`;
  if (bytes >= 1) return bytes.toFixed(0);
  return "0";
}

interface Totals {
  pkts: number;
  bytes: number;
  accessed: string;
  epoch: number;
}

/** The rules' packets and bytes summed, and the latest access. */
function sum(rules: Rule[]): Totals {
  const totals: Totals = { pkts: 0, bytes: 0, accessed: "", epoch: 0 };
  for (const rule of rules) {
    totals.pkts += rule.pkts ?? 0;
    totals.bytes += rule.bytes ?? 0;
    if ((rule.accessed_epoch ?? 0) > totals.epoch) {
      totals.epoch = rule.accessed_epoch ?? 0;
      totals.accessed = rule.accessed ?? "";
    }
  }
  return totals;
}

/** Each pipe's totals over its queues' rules, by pipe number. */
function pipeTotals(items: Item[]): Map<string, Totals> {
  const pipes = new Map<string, Totals>();
  for (const item of items) {
    if (item.type === "pipe")
      pipes.set(String(item.id), { pkts: 0, bytes: 0, accessed: "", epoch: 0 });
    const rules = item.rules ?? [];
    if (rules.length === 0) continue;
    const pipe = pipes.get(String(item.id).split(".")[0] ?? "");
    if (!pipe) continue;
    const own = sum(rules);
    pipe.pkts += own.pkts;
    pipe.bytes += own.bytes;
    if (own.epoch > pipe.epoch) {
      pipe.epoch = own.epoch;
      pipe.accessed = own.accessed;
    }
  }
  return pipes;
}

/** A queue's count, with its share of its pipe's. */
function share(own: number, whole: number) {
  if (own <= 0) return null;
  return (
    <>
      {formatSizeUnits(own)}&nbsp;
      <small>{`[ ${((own / whole) * 100).toFixed(2)} %]`}</small>
    </>
  );
}

export function TrafficShaperStatistics() {
  const t = useTranslations();
  const [items, setItems] = useState<Item[]>();
  const [showRules, setShowRules] = useState(false);
  const [showFlows, setShowFlows] = useState(false);
  const load = useCallback(() => {
    void call<{ status?: string; items?: Item[] }>(
      "GET",
      "/api/trafficshaper/service/statistics",
    ).then(
      (found) => {
        if (found.status === "ok") setItems(found.items ?? []);
      },
      () => undefined,
    );
  }, []);
  useEffect(load, [load]);
  const totals = pipeTotals(items ?? []);

  /** An item's row: its icon, number, description, bandwidth or weight, and counts. */
  const itemCells = (item: Item): ReactNode[] => {
    const id = String(item.id);
    const pipe = totals.get(id.split(".")[0] ?? "");
    let icon = <QuestionMarkIcon fontSize="small" />;
    let property: ReactNode = null;
    let counts: ReactNode[] = [null, null, ""];
    if (item.type === "pipe") {
      icon = <CheckBoxOutlineBlankIcon fontSize="small" />;
      property = (
        <>
          {item.bw}
          {item.delay !== "0" && (
            <>
              {" "}
              <Tooltip title={`${t("Delay  (ms):")} ${item.delay ?? ""}`}>
                <InfoIcon fontSize="inherit" />
              </Tooltip>
            </>
          )}
        </>
      );
      if (pipe)
        counts = [
          pipe.pkts > 0 ? formatSizeUnits(pipe.pkts) : null,
          pipe.bytes > 0 ? formatSizeUnits(pipe.bytes) : null,
          pipe.accessed,
        ];
    } else if (item.type === "queue") {
      icon = <AddIcon fontSize="small" />;
      property = (
        <>
          {item.weight}{" "}
          <Tooltip title={item.queue_params ?? ""}>
            <InfoIcon fontSize="inherit" />
          </Tooltip>
        </>
      );
      const rules = item.rules ?? [];
      if (pipe && rules.length > 0) {
        const own = sum(rules);
        counts = [
          share(own.pkts, pipe.pkts),
          share(own.bytes, pipe.bytes),
          own.accessed,
        ];
      }
    }
    return [icon, id, item.description, property, ...counts];
  };

  const ruleCells = (rule: Rule): ReactNode[] => [
    <SwapHorizIcon key="icon" fontSize="small" />,
    null,
    rule.description,
    null,
    formatSizeUnits(rule.pkts),
    formatSizeUnits(rule.bytes),
    rule.accessed,
  ];

  const headings = [
    t("Proto"),
    t("Source"),
    t("Destination"),
    t("Pkt"),
    t("Bytes"),
    t("Drop Pkt"),
    t("Drop Bytes"),
  ];
  const flowValues = (flow: Flow) => [
    flow.Prot,
    flow.Source,
    flow.Destination,
    formatSizeUnits(flow.pkt),
    formatSizeUnits(flow.bytes),
    formatSizeUnits(flow.drop_pkt),
    formatSizeUnits(flow.drop_bytes),
  ];
  // A flow is its protocol, source and destination (a repeat numbered).
  const flowKeyOf = (flow: Flow, flowKey: (text: string) => string) =>
    flowKey(`${flow.Prot} ${flow.Source} ${flow.Destination}`);

  /** The flows as stock's nested table: desktop only, as the row's own two cells. */
  const flowCells = (item: Item): ListCell[] | undefined => {
    if (!showFlows || (item.flows ?? []).length === 0) return undefined;
    const flowKey = keyer();
    return [
      { node: null, props: { colSpan: 3 } },
      {
        props: { colSpan: 4 },
        node: (
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell colSpan={7}>{t("Current Activity")}</TableCell>
              </TableRow>
              <TableRow>
                {headings.map((heading) => (
                  <TableCell key={heading}>{heading}</TableCell>
                ))}
              </TableRow>
            </TableHead>
            <TableBody>
              {(item.flows ?? []).map((flow) => (
                <TableRow key={flowKeyOf(flow, flowKey)}>
                  {flowValues(flow).map((value, at) => (
                    <TableCell key={headings[at]}>{value}</TableCell>
                  ))}
                </TableRow>
              ))}
            </TableBody>
          </Table>
        ),
      },
    ];
  };

  /** The flows on a card: each as "header: value" lines. */
  const flowLines = (item: Item): ReactNode => {
    if (!showFlows || (item.flows ?? []).length === 0) return undefined;
    const flowKey = keyer();
    return (
      <Stack spacing={1} useFlexGap sx={{ mt: 1 }}>
        <Typography variant="subtitle2">{t("Current Activity")}</Typography>
        {(item.flows ?? []).map((flow) => (
          <Box
            key={flowKeyOf(flow, flowKey)}
            sx={{ minWidth: 0, overflowWrap: "anywhere" }}
          >
            {flowValues(flow).map((value, at) => (
              <Typography key={headings[at]} variant="body2">
                {`${headings[at]}: ${String(value ?? "")}`}
              </Typography>
            ))}
          </Box>
        ))}
      </Stack>
    );
  };

  // A pipe or queue is its id (a repeat numbered), then its rules when asked; a rule is
  // its description (a repeat numbered).
  const itemKey = keyer();
  const rows: Row[] = (items ?? []).flatMap((item) => {
    const ruleKey = keyer();
    const key = itemKey(String(item.id));
    return [
      { kind: "item" as const, key, item },
      ...(showRules ? (item.rules ?? []) : []).map((rule) => ({
        kind: "rule" as const,
        key: `${key} rule ${ruleKey(rule.description ?? "")}`,
        rule,
      })),
    ];
  });
  const cellsOf = (row: Row) =>
    row.kind === "item" ? itemCells(row.item) : ruleCells(row.rule);
  const columns = (
    [
      { id: "icon", header: null, headerProps: { sx: { width: 40 } } },
      { id: "id", header: t("#"), card: "labelled" },
      { id: "description", header: t("Description"), card: "title" },
      { id: "bandwidth", header: t("Bandwidth"), card: "labelled" },
      { id: "packets", header: t("Packets"), card: "labelled" },
      { id: "bytes", header: t("Bytes"), card: "labelled" },
      { id: "accessed", header: t("Accessed"), card: "labelled" },
    ] as const
  ).map(
    (column, at): ListColumn<Row> => ({
      ...column,
      cell: (row) => cellsOf(row)[at],
    }),
  );

  return (
    <Stack spacing={2}>
      <Tabs value={0}>
        <Tab label={t("Current Activity")} />
      </Tabs>
      <Stack direction="row" spacing={1} sx={{ justifyContent: "flex-end" }}>
        <Stack>
          <FormControlLabel
            control={
              <Checkbox
                checked={showRules}
                onChange={(event) => setShowRules(event.target.checked)}
              />
            }
            label={t("Show rules")}
          />
          <FormControlLabel
            control={
              <Checkbox
                checked={showFlows}
                onChange={(event) => setShowFlows(event.target.checked)}
              />
            }
            label={t("Show active flows")}
          />
        </Stack>
        <Box>
          <IconButton aria-label={t("Refresh")} onClick={load}>
            <RefreshIcon />
          </IconButton>
        </Box>
      </Stack>
      <ListTable
        size="small"
        columns={columns}
        rows={rows}
        rowKey={(row) => row.key}
        rowProps={(row) =>
          row.kind === "item" && row.item.type === "pipe"
            ? { sx: { bgcolor: "rgba(73, 173, 255, 0.1)" } }
            : {}
        }
        isChild={(row) => row.kind === "rule" || row.item.type === "queue"}
        detail={(row) =>
          row.kind === "item" ? flowLines(row.item) : undefined
        }
        detailCells={(row) =>
          row.kind === "item" ? flowCells(row.item) : undefined
        }
        empty={
          items === undefined ? (
            <>
              <CircularProgress size={12} /> {t("Loading")}
            </>
          ) : undefined
        }
        footer={[
          [{ node: <strong>{t("Legend")}</strong>, props: { colSpan: 7 } }],
          ...(
            [
              [
                <CheckBoxOutlineBlankIcon key="pipe" fontSize="small" />,
                t("Pipe"),
              ],
              [<AddIcon key="queue" fontSize="small" />, t("Queue")],
              [<SwapHorizIcon key="rule" fontSize="small" />, t("Rule")],
            ] as const
          ).map(([icon, label]) => [
            { node: icon },
            { node: label },
            { node: null, props: { colSpan: 5 } },
          ]),
        ]}
      />
    </Stack>
  );
}
