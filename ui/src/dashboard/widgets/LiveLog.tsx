// www/js/widgets/LiveLog.js: a log followed live. The sources are the menu's
// `/ui/diagnostics/log/core/<scope>` pages (the sidebar's own walk, as stock walks the drawn
// menu), the default `system` else the first; a summary names the source, threshold, lines
// and filter, then the entries, newest on top, as many as chosen. The backlog comes as
// `message` events until the first `log` or `keepalive`, then only `log` events count. No
// source, an entry that isn't JSON, or a stream closed before any data says "No access".
// Each entry's line is shown as text.
import Box from "@mui/material/Box";
import { useRef, useState, type ReactNode } from "react";
import { decodeEntities } from "../../html";
import { drawnLinks } from "../../shell/menu";
import type { MenuEntry } from "../../shell/types";
import { useEventStream } from "../stream";
import { TableWidget } from "../TableWidget";
import {
  useWidgetData,
  withDefaults,
  type WidgetOption,
  type WidgetProps,
  type WidgetType,
} from "../Widget";

const MENU = "/ferrowall/menu";
const PREFIX = "/ui/diagnostics/log/core/";
const SEVERITIES = [
  "Emergency",
  "Alert",
  "Critical",
  "Error",
  "Warning",
  "Notice",
  "Informational",
  "Debug",
];

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

/** The "Log Files" sections' name, as stock reads it off the `…_LogFiles` link. */
function logFilesLabel(entries: MenuEntry[]): string {
  for (const entry of entries) {
    if (entry.Id === "LogFiles") return entry.VisibleName;
    const found = logFilesLabel(entry.Children);
    if (found) return found;
  }
  return "";
}

/** `_fetchSources()`: each log page's scope, labelled `<top>: <page>` under "Log Files",
 * else `<top>: <section>`. */
export function sourcesOf(answer: unknown): Array<[string, string]> {
  const menu = Array.isArray(answer) ? (answer as MenuEntry[]) : [];
  const label = logFilesLabel(menu);
  const sources = new Map<string, string>();
  for (const { entry, breadcrumb } of drawnLinks(menu)) {
    if (!entry.Url.startsWith(PREFIX)) continue;
    const scope = entry.Url.slice(PREFIX.length).split("/")[0] ?? "";
    const parts = breadcrumb.split(": ");
    const last = parts.length > 2 && parts[parts.length - 2] === label ? 1 : 2;
    sources.set(
      scope,
      `${parts[0] ?? ""}: ${parts[parts.length - last] ?? ""}`,
    );
  }
  return [...sources.entries()];
}

function defaultSource(sources: Array<[string, string]>): string | undefined {
  return sources.some(([key]) => key === "system") ? "system" : sources[0]?.[0];
}

function options(
  translations: Record<string, string>,
  answer?: unknown,
): Record<string, WidgetOption> {
  const sources = sourcesOf(answer);
  return {
    source: {
      title: translations.source,
      type: "select",
      options:
        sources.length > 0
          ? sources.map(([value, label]) => ({ value, label }))
          : [{ value: "", label: translations.nosources ?? "" }],
      default: defaultSource(sources) ?? "",
    },
    severity: {
      title: translations.severity,
      type: "select",
      options: SEVERITIES.map((value) => ({
        value,
        label: translations[`severity${value.toLowerCase()}`] ?? value,
      })),
      default: "Notice",
    },
    lineCount: {
      title: translations.linecount,
      type: "select",
      options: ["5", "10", "25", "50", "100"].map((value) => ({
        value,
        label: value,
      })),
      default: "25",
    },
    searchFilter: {
      title: translations.searchfilter,
      type: "text",
      placeholder: translations.searchfilterplaceholder,
      default: "",
    },
  };
}

function LiveLogWidget({ config, translations }: WidgetProps) {
  const menu = useWidgetData<unknown>(MENU, 0);
  if (menu === undefined) return null;
  const sources = sourcesOf(menu);
  const chosen = withDefaults(config, options(translations, menu));
  const saved = text(chosen.source);
  const source = sources.some(([key]) => key === saved)
    ? saved
    : defaultSource(sources);
  if (source === undefined)
    return (
      <TableWidget
        headerless
        rows={[{ key: "noaccess", cells: { line: translations.noaccess } }]}
      />
    );
  const lineCount = Number.parseInt(text(chosen.lineCount), 10) || 25;
  const severity = SEVERITIES.includes(text(chosen.severity))
    ? text(chosen.severity)
    : "Notice";
  const filter = text(chosen.searchFilter);
  const levels = SEVERITIES.slice(0, SEVERITIES.indexOf(severity) + 1).join(
    ",",
  );
  const path = `${PREFIX.replace("/ui/", "/api/")}${source}/live?offset=${lineCount}&searchPhrase=${encodeURIComponent(filter)}&severity=${encodeURIComponent(levels)}`;
  const summary =
    `${translations.sourcelabel ?? ""}: ${sources.find(([key]) => key === source)?.[1] ?? ""} | ` +
    `${translations.thresholdlabel ?? ""}: ${translations[`severity${severity.toLowerCase()}`] ?? severity} | ` +
    `${translations.lineslabel ?? ""}: ${lineCount}` +
    (filter ? ` | ${translations.filterlabel ?? ""}: ${filter}` : "");
  // A changed source or option starts afresh, as onWidgetOptionsChanged() does.
  return (
    <Following
      key={path}
      path={path}
      summary={summary}
      lineCount={lineCount}
      noAccess={translations.noaccess ?? ""}
    />
  );
}

function Following({
  path,
  summary,
  lineCount,
  noAccess,
}: {
  path: string;
  summary: string;
  lineCount: number;
  noAccess: string;
}) {
  // Each entry keyed by the order it came in, as log lines may repeat.
  const [entries, setEntries] = useState<
    Array<{ key: string; line: ReactNode }>
  >([]);
  const [denied, setDenied] = useState(false);
  const live = useRef(false);
  const received = useRef(0);
  useEventStream(
    denied ? null : path,
    (data, type) => {
      if (type !== "message") live.current = true;
      if (type !== "log" && live.current) return;
      let entry: Record<string, unknown>;
      try {
        entry = JSON.parse(String(data)) as Record<string, unknown>;
      } catch {
        setDenied(true);
        return;
      }
      const meta = [entry.timestamp, entry.severity, entry.process_name]
        .map(text)
        .filter((value) => value !== "" && value !== "null")
        .join(" · ");
      received.current += 1;
      const key = `entry ${received.current}`;
      setEntries((current) =>
        [
          {
            key,
            line: (
              <span>
                <Box
                  component="span"
                  sx={{ fontSize: "0.85em", color: "#888" }}
                >
                  {`${meta} · `}
                </Box>
                <span>{text(entry.line)}</span>
              </span>
            ),
          },
          ...current,
        ].slice(0, lineCount),
      );
    },
    {
      events: ["log", "keepalive"],
      raw: true,
      onClosed: () => {
        if (!live.current) setDenied(true);
      },
    },
  );
  if (denied)
    return (
      <TableWidget
        headerless
        rows={[{ key: "noaccess", cells: { line: noAccess } }]}
      />
    );
  return (
    <TableWidget
      headerless
      rows={[
        {
          key: "summary",
          cells: {
            line: <Box sx={{ textAlign: "center" }}>{summary}</Box>,
          },
        },
        ...entries.map(({ key, line }) => ({ key, cells: { line } })),
      ]}
    />
  );
}

export const LiveLog: WidgetType = {
  component: LiveLogWidget,
  options,
  optionsFrom: MENU,
  maxHeight: 650,
};
