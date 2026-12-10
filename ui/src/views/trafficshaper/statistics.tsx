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
import TableFooter from "@mui/material/TableFooter";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import Tabs from "@mui/material/Tabs";
import Tooltip from "@mui/material/Tooltip";
import { Fragment, useCallback, useEffect, useState } from "react";
import { call } from "../../api";
import { useTranslations } from "../../i18n";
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

  const row = (item: Item) => {
    const id = String(item.id);
    const pipe = totals.get(id.split(".")[0] ?? "");
    let icon = <QuestionMarkIcon fontSize="small" />;
    let property: React.ReactNode = null;
    let counts: React.ReactNode[] = [null, null, ""];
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
    return (
      <TableRow
        sx={
          item.type === "pipe"
            ? { bgcolor: "rgba(73, 173, 255, 0.1)" }
            : undefined
        }
      >
        <TableCell>{icon}</TableCell>
        <TableCell>{id}</TableCell>
        <TableCell>{item.description}</TableCell>
        <TableCell>{property}</TableCell>
        <TableCell>{counts[0]}</TableCell>
        <TableCell>{counts[1]}</TableCell>
        <TableCell>{counts[2]}</TableCell>
      </TableRow>
    );
  };

  const flows = (item: Item) => {
    // A flow is its protocol, source and destination.
    const flowKey = keyer();
    return (
      <TableRow>
        <TableCell colSpan={3} />
        <TableCell colSpan={4}>
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell colSpan={7}>{t("Current Activity")}</TableCell>
              </TableRow>
              <TableRow>
                {[
                  t("Proto"),
                  t("Source"),
                  t("Destination"),
                  t("Pkt"),
                  t("Bytes"),
                  t("Drop Pkt"),
                  t("Drop Bytes"),
                ].map((heading) => (
                  <TableCell key={heading}>{heading}</TableCell>
                ))}
              </TableRow>
            </TableHead>
            <TableBody>
              {(item.flows ?? []).map((flow) => (
                <TableRow
                  key={flowKey(
                    `${flow.Prot} ${flow.Source} ${flow.Destination}`,
                  )}
                >
                  <TableCell>{flow.Prot}</TableCell>
                  <TableCell>{flow.Source}</TableCell>
                  <TableCell>{flow.Destination}</TableCell>
                  <TableCell>{formatSizeUnits(flow.pkt)}</TableCell>
                  <TableCell>{formatSizeUnits(flow.bytes)}</TableCell>
                  <TableCell>{formatSizeUnits(flow.drop_pkt)}</TableCell>
                  <TableCell>{formatSizeUnits(flow.drop_bytes)}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </TableCell>
      </TableRow>
    );
  };

  // A pipe or queue is its id (a repeat numbered).
  const itemKey = keyer();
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
      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell sx={{ width: 40 }} />
            <TableCell>{t("#")}</TableCell>
            <TableCell>{t("Description")}</TableCell>
            <TableCell>{t("Bandwidth")}</TableCell>
            <TableCell>{t("Packets")}</TableCell>
            <TableCell>{t("Bytes")}</TableCell>
            <TableCell>{t("Accessed")}</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {items === undefined && (
            <TableRow>
              <TableCell colSpan={7}>
                <CircularProgress size={12} /> {t("Loading")}
              </TableCell>
            </TableRow>
          )}
          {(items ?? []).map((item) => {
            // A rule is its description (a repeat numbered).
            const ruleKey = keyer();
            return (
              <Fragment key={itemKey(String(item.id))}>
                {row(item)}
                {showFlows && (item.flows ?? []).length > 0 && flows(item)}
                {showRules &&
                  (item.rules ?? []).map((rule) => (
                    <TableRow key={ruleKey(rule.description ?? "")}>
                      <TableCell>
                        <SwapHorizIcon fontSize="small" />
                      </TableCell>
                      <TableCell />
                      <TableCell>{rule.description}</TableCell>
                      <TableCell />
                      <TableCell>{formatSizeUnits(rule.pkts)}</TableCell>
                      <TableCell>{formatSizeUnits(rule.bytes)}</TableCell>
                      <TableCell>{rule.accessed}</TableCell>
                    </TableRow>
                  ))}
              </Fragment>
            );
          })}
        </TableBody>
        <TableFooter>
          <TableRow>
            <TableCell colSpan={7}>
              <strong>{t("Legend")}</strong>
            </TableCell>
          </TableRow>
          {(
            [
              [
                <CheckBoxOutlineBlankIcon key="pipe" fontSize="small" />,
                t("Pipe"),
              ],
              [<AddIcon key="queue" fontSize="small" />, t("Queue")],
              [<SwapHorizIcon key="rule" fontSize="small" />, t("Rule")],
            ] as const
          ).map(([icon, label]) => (
            <TableRow key={label}>
              <TableCell>{icon}</TableCell>
              <TableCell>{label}</TableCell>
              <TableCell colSpan={5} />
            </TableRow>
          ))}
        </TableFooter>
      </Table>
    </Stack>
  );
}
