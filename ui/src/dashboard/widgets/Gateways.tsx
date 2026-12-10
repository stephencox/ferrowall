// www/js/widgets/Gateways.js: each chosen gateway (all, by default: the gateways the box has
// now) with its status as a coloured dot, its name linked to its edit form, "(active)" for
// the default one, its address, and its RTT, RTTd and loss when measured, every tick. No
// gateways links to their page.
import CircleIcon from "@mui/icons-material/Circle";
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import { decodeEntities } from "../../html";
import { type Cells, type LeftRow, TableWidget } from "../TableWidget";
import {
  useWidgetData,
  withDefaults,
  type WidgetOption,
  type WidgetProps,
  type WidgetType,
} from "../Widget";
import { keyer } from "../../unique";

const PATH = "/api/routing/settings/search_gateway";

interface Answer {
  rows?: Array<Record<string, unknown>>;
}

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

function rowsOf(answer: unknown): Array<Record<string, unknown>> {
  const rows = (answer as Answer | undefined)?.rows;
  return Array.isArray(rows) ? rows : [];
}

/** `getWidgetOptions()`: the gateways by name, all chosen by default. */
function options(
  translations: Record<string, string>,
  answer?: unknown,
): Record<string, WidgetOption> {
  const rows = rowsOf(answer);
  return {
    gateways: {
      title: translations.title,
      type: "select_multiple",
      options: rows.map((row) => ({
        value: String(row.uuid),
        label: text(row.name),
      })),
      default: rows.map((row) => String(row.uuid)),
    },
  };
}

/** The dot's colour: offline red, online green, anything else amber. */
function colour(status: string): "error" | "success" | "warning" {
  const lower = status.toLowerCase();
  if (lower.includes("offline")) return "error";
  return lower === "online" ? "success" : "warning";
}

function GatewaysWidget({ config, translations, tick }: WidgetProps) {
  const data = useWidgetData<Answer>(PATH, tick);
  if (!data) return null;
  const rows = rowsOf(data);
  if (rows.length === 0)
    return (
      <Link href="/ui/routing/configuration">{translations.unconfigured}</Link>
    );
  const chosen = withDefaults(config, options(translations, data)).gateways;
  const shown = Array.isArray(chosen) ? chosen.map(String) : [];
  const table: LeftRow[] = [];
  const key = keyer();
  for (const row of rows) {
    const uuid = String(row.uuid);
    if (!shown.includes(uuid)) continue;
    const status = text(row.status);
    const stats: Cells = {};
    for (const [field, label] of [
      ["delay", translations.rtt],
      ["stddev", translations.rttd],
      ["loss", translations.loss],
    ] as const) {
      const value = text(row[field]);
      if (value !== "~")
        stats[field] = (
          <>
            <b>{label}</b>: {value}
          </>
        );
    }
    table.push({
      key: key(uuid),
      head: (
        <div>
          <CircleIcon
            color={colour(status)}
            titleAccess={status}
            sx={{ fontSize: 11, mr: 1 }}
          />
          <Link
            href={`/ui/routing/configuration#edit=${encodeURIComponent(uuid)}`}
            target="_blank"
            rel="noopener noreferrer"
          >
            {text(row.name)}
          </Link>
          {Boolean(row.defaultgw) && <span> ({translations.active})</span>}
          {row.gateway !== undefined && (
            <Box sx={{ my: 0.5, fontSize: 15, fontWeight: 400 }}>
              {text(row.gateway)}
            </Box>
          )}
        </div>
      ),
      lines: stats,
    });
  }
  return <TableWidget rows={table} />;
}

export const Gateways: WidgetType = {
  component: GatewaysWidget,
  options,
  optionsFrom: PATH,
  maxHeight: 650,
};
