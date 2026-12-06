// www/js/widgets/SystemInformation.js: the box's name, versions and update check (asked
// once), then its uptime, load, date and last configuration change, asked every tick.
import Link from "@mui/material/Link";
import type { ReactNode } from "react";
import { decodeEntities } from "../../html";
import { TableWidget } from "../TableWidget";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";

const TIME_FIELDS = ["uptime", "loadavg", "datetime", "config"] as const;

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

function SystemInformationWidget({ translations, tick }: WidgetProps) {
  const info = useWidgetData<Record<string, unknown>>(
    "/api/diagnostics/system/system_information",
    0,
  );
  const time = useWidgetData<Record<string, unknown>>(
    "/api/diagnostics/system/system_time",
    tick,
  );
  if (!info) return null;
  const rows: Array<[ReactNode, ReactNode]> = [];
  // Each answered field with a translation, as stock skips the others.
  for (const [key, value] of Object.entries(info)) {
    const title = translations[key];
    if (title === undefined) continue;
    if (key === "updates") {
      rows.push([
        title,
        <Link href="/ui/core/firmware#checkupdate">{text(value)}</Link>,
      ]);
    } else if (Array.isArray(value)) {
      rows.push([
        title,
        value.map((line, index) => <div key={index}>{text(line)}</div>),
      ]);
    } else {
      rows.push([title, text(value)]);
    }
  }
  for (const key of TIME_FIELDS)
    rows.push([translations[key] ?? key, text(time?.[key])]);
  return <TableWidget rows={rows} />;
}

export const SystemInformation: WidgetType = {
  component: SystemInformationWidget,
};
