// www/js/widgets/Firewall.js: the firewall log as it streams. From 700 px wide two tables,
// the live log (the newest five events: action, time, interface, source, destination,
// port) and the events (the five busiest rules by their counters); narrower a doughnut of
// every rule seen by its counter, its legend naming the ten busiest. Each event links to
// the rule's log; colours follow the chosen scheme. Everything shown is the stream's text.
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import RemoveCircleIcon from "@mui/icons-material/RemoveCircle";
import SwapHorizIcon from "@mui/icons-material/SwapHoriz";
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import { useRef, useState, type ReactNode } from "react";
import { CLASSIC_TEN } from "../../charts/TimeChart";
import { PieChart, type Slice } from "../../charts/PieChart";
import { decodeEntities } from "../../html";
import { useEventStream } from "../stream";
import { TableWidget } from "../TableWidget";
import {
  useWidgetData,
  type WidgetOption,
  type WidgetProps,
  type WidgetType,
} from "../Widget";

const ROTATION = 5;
const LEGEND = 10;
const ACTION_COLOR: Record<string, number> = {
  block: 3,
  pass: 2,
  rdr: 0,
  nat: 0,
  binat: 0,
};
const DEFAULT_COLOR = 7;

/** `_shadeColor()`: lighter towards white for a positive factor, darker for a negative. */
function shade(hex: string, factor: number): string {
  const channel = (at: number) => {
    const value = parseInt(hex.slice(at, at + 2), 16);
    const moved = Math.round(
      value + (factor > 0 ? 255 - value : value) * factor,
    );
    return Math.min(255, Math.max(0, moved));
  };
  const packed =
    (1 << 24) + (channel(1) << 16) + (channel(3) << 8) + channel(5);
  return `#${packed.toString(16).slice(1)}`;
}

/** `_getColor()`: by the rule's place (contrast), or the action's colour shaded by the
 * rule's id (semantic). */
export function ruleColor(
  scheme: "contrast" | "semantic",
  action: string,
  rid: string,
  index: number,
): string {
  if (scheme === "semantic") {
    const base =
      CLASSIC_TEN[ACTION_COLOR[action] ?? DEFAULT_COLOR] ?? "#7f7f7f";
    const hash = parseInt(rid.slice(0, 8), 16);
    return shade(base, ((hash % 10) - 5) * 0.08);
  }
  return CLASSIC_TEN[index % CLASSIC_TEN.length] ?? "#1f77b4";
}

function options(
  translations: Record<string, string>,
): Record<string, WidgetOption> {
  return {
    colorscheme: {
      title: translations.colorscheme,
      type: "select",
      options: [
        { value: "contrast", label: translations.contrast ?? "contrast" },
        { value: "semantic", label: translations.semantic ?? "semantic" },
      ],
      default: "contrast",
    },
  };
}

interface Event {
  /** The order it came in: its row's key, as two events may be alike. */
  key: string;
  time: string;
  action: string;
  rid: string;
  rulenr: string;
  label: string;
  iface: string;
  src: string;
  dst: string;
  port: string;
}

interface Rule {
  rid: string;
  label: string;
  count: number;
  action: string;
  iface: string;
}

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

function ruleLink(rid: string): string {
  return `/ui/diagnostics/firewall/log#${new URLSearchParams({
    field: "rid",
    operator: "=",
    value: rid,
  }).toString()}`;
}

function icon(action: string): ReactNode {
  if (action === "pass")
    return (
      <PlayArrowIcon color="success" fontSize="small" titleAccess={action} />
    );
  if (action === "block")
    return (
      <RemoveCircleIcon color="error" fontSize="small" titleAccess={action} />
    );
  // rdr, nat, and binat (which stock leaves without an icon, printing `undefined`).
  return <SwapHorizIcon color="info" fontSize="small" titleAccess={action} />;
}

function FirewallWidget({ config, translations, width }: WidgetProps) {
  const names = useWidgetData<Record<string, unknown>>(
    "/api/diagnostics/interface/get_interface_names",
    0,
  );
  const [events, setEvents] = useState<Event[]>([]);
  const [rules, setRules] = useState<Rule[]>([]);
  const received = useRef(0);
  const nameOf = (device: string) =>
    names && typeof names[device] === "string" ? text(names[device]) : device;

  useEventStream(
    names ? "/api/diagnostics/firewall/stream_log" : null,
    (data) => {
      if (!data || typeof data !== "object") return;
      const found = data as Record<string, unknown>;
      const rid = text(found.rid);
      const label = text(found.label ?? "");
      const action = text(found.action);
      const iface = nameOf(text(found.interface));
      const count = Number(found.counter);
      received.current += 1;
      const key = `event ${received.current}`;
      setEvents((current) =>
        [
          {
            key,
            time: new Intl.DateTimeFormat(undefined, {
              hour: "numeric",
              minute: "numeric",
            }).format(new Date(text(found.__timestamp__))),
            action,
            rid,
            rulenr: text(found.rulenr),
            label,
            iface,
            src: text(found.src),
            dst: text(found.dst),
            port: text(found.dstport ?? ""),
          },
          ...current,
        ].slice(0, ROTATION),
      );
      setRules((current) => {
        const at = current.findIndex((rule) => rule.rid === rid);
        if (at === -1)
          return [...current, { rid, label, count, action, iface }];
        const changed = [...current];
        changed[at] = { ...(current[at] as Rule), count };
        return changed;
      });
    },
  );

  const scheme = config.colorscheme === "semantic" ? "semantic" : "contrast";
  const linked = (
    rule: { rid: string; action: string },
    title: string,
    body: ReactNode,
  ) => (
    <Link
      href={ruleLink(rule.rid)}
      target="_blank"
      rel="noopener"
      title={title}
    >
      {body}
    </Link>
  );
  const titled = (event: Event) =>
    `${translations.matchedrule ?? ""}: @${event.rulenr}${
      event.label.length > 0 ? ` Label: ${event.label}` : ""
    } — ${translations.click ?? ""}`;

  if (width < 700) {
    const slices: Slice[] = rules.map((rule, index) => ({
      label: rule.iface ? `${rule.label} (${rule.iface})` : rule.label,
      value: rule.count,
      color: ruleColor(scheme, rule.action, rule.rid, index),
    }));
    return (
      <PieChart
        title={translations.title ?? "Firewall"}
        slices={slices}
        format={(value) => String(value)}
        empty={`${translations.nodata ?? ""}...`}
        legendLimit={LEGEND}
        percentages={false}
        onSlice={(slice) => {
          const rule = rules[slices.indexOf(slice)];
          if (rule) window.open(ruleLink(rule.rid));
        }}
      />
    );
  }

  const busiest = rules
    .map((rule, order) => ({ rule, order }))
    .sort((a, b) => b.rule.count - a.rule.count || a.order - b.order)
    .slice(0, ROTATION)
    .map(({ rule }) => rule);
  return (
    <Box>
      <b>{translations.livelog}</b>
      <TableWidget
        header={{
          action: translations.action,
          time: translations.time,
          interface: translations.interface,
          source: translations.source,
          destination: translations.destination,
          port: translations.port,
        }}
        rows={events.map((event) => ({
          key: event.key,
          cells: {
            action: linked(event, titled(event), icon(event.action)),
            time: event.time,
            interface: event.iface,
            source: event.src,
            destination: event.dst,
            port: event.port,
          },
        }))}
      />
      <Box sx={{ mt: 4 }}>
        <b>{translations.events}</b>
      </Box>
      <TableWidget
        header={{ label: translations.label, count: translations.count }}
        // A rule's id: its events are counted on one row each.
        rows={busiest.map((rule) => ({
          key: rule.rid,
          cells: {
            label: linked(
              rule,
              rule.label,
              <Box sx={{ textAlign: "left" }}>{rule.label}</Box>,
            ),
            count: String(rule.count),
          },
        }))}
      />
    </Box>
  );
}

export const Firewall: WidgetType = {
  component: FirewallWidget,
  options,
};
