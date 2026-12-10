// www/js/widgets/Carp.js: each CARP VHID (an interface's `carp` virtual address) with its
// state as a badge (green when MASTER) and its IP aliases on the same VHID, every tick. A
// VHID without a carp entry isn't shown; no virtual addresses links to their page. Stock
// upserts the rows and never drops one; here they are each answer's.
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import { decodeEntities } from "../../html";
import { type Cells, type LeftRow, TableWidget } from "../TableWidget";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";
import { keyer } from "../../unique";

type Vip = Record<string, unknown>;

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

function Badge({ vip, title }: { vip: Vip; title: string }) {
  const master = vip.status === "MASTER";
  return (
    <Box
      component="span"
      title={title}
      data-state={master ? "master" : "other"}
      sx={{
        px: 1,
        mr: 1,
        borderRadius: 8,
        fontSize: "0.75rem",
        color: "common.white",
        bgcolor: master ? "success.main" : "primary.main",
      }}
    >
      {text(vip.status_txt)}
    </Box>
  );
}

function CarpWidget({ translations, tick }: WidgetProps) {
  const data = useWidgetData<{ rows?: Vip[] }>(
    "/api/diagnostics/interface/get_vip_status",
    tick,
  );
  if (!data) return null;
  const rows = Array.isArray(data.rows) ? data.rows : [];
  if (rows.length === 0)
    return <Link href="/ui/interfaces/vip">{translations.unconfigured}</Link>;
  const groups = new Map<string, { primary?: Vip; aliases: Vip[] }>();
  for (const vip of rows) {
    const key = `${text(vip.interface)}_${text(vip.vhid)}`;
    const group = groups.get(key) ?? { aliases: [] };
    if (vip.mode === "carp") group.primary = vip;
    else group.aliases.push(vip);
    groups.set(key, group);
  }
  const table: LeftRow[] = [];
  for (const [key, { primary, aliases }] of groups) {
    if (!primary) continue;
    const title = text(primary.vhid_txt);
    // Each address once on its VHID; a line's key never a bare number.
    const lineKey = keyer();
    const lines: Cells = {
      [lineKey(`carp ${text(primary.subnet)}`)]: (
        <>
          <Badge vip={primary} title={title} />
          {`${text(primary.subnet)} (${translations.carp ?? ""})`}
        </>
      ),
    };
    for (const alias of aliases)
      lines[lineKey(`alias ${text(alias.subnet)}`)] = (
        <>
          <Badge vip={alias} title={title} />
          {`${text(alias.subnet)} (${translations.alias ?? ""})`}
        </>
      );
    table.push({
      key,
      head: (
        <Link
          href={`/ui/interfaces/vip#search=${encodeURIComponent(text(primary.interface))}`}
          target="_blank"
          rel="noopener noreferrer"
        >
          {`${text(primary.interface)} @ VHID ${text(primary.vhid)}`}
        </Link>
      ),
      lines,
    });
  }
  return <TableWidget rows={table} />;
}

export const Carp: WidgetType = { component: CarpWidget, maxHeight: 650 };
