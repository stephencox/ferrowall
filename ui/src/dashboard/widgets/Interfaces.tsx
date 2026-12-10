// www/js/widgets/Interfaces.js: each assigned, enabled interface that isn't virtual, with
// its status (a plug, green when up), its name linked to its page, its media (from 451 px
// wide) and its addresses, every tick.
import PowerIcon from "@mui/icons-material/Power";
import Link from "@mui/material/Link";
import Stack from "@mui/material/Stack";
import { decodeEntities } from "../../html";
import { type Cells, type GridRow, TableWidget } from "../TableWidget";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";
import { keyer } from "../../unique";

interface Overview {
  rows?: Array<Record<string, unknown>>;
}

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

function InterfacesWidget({ tick, width }: WidgetProps) {
  const data = useWidgetData<Overview>(
    "/api/interfaces/overview/interfaces_info",
    tick,
  );
  if (!data) return null;
  const media = width > 450;
  const rows: GridRow[] = [];
  const key = keyer();
  for (const row of data.rows ?? []) {
    const config = row.config;
    if (config === undefined || config === null || row.enabled === false)
      continue;
    if (
      typeof config === "object" &&
      String((config as Record<string, unknown>).virtual) === "1"
    )
      continue;
    const status = text(row.status);
    const cells: Cells = {
      status: (
        <Stack direction="row" spacing={0.5} sx={{ alignItems: "center" }}>
          <PowerIcon
            fontSize="small"
            color={status === "up" ? "success" : "error"}
            titleAccess={status}
          />
          <Link
            href={`/interfaces.php?if=${encodeURIComponent(text(row.identifier))}`}
            sx={{ fontWeight: 600 }}
            underline="hover"
          >
            {text(row.description)}
          </Link>
        </Stack>
      ),
    };
    if (media)
      cells.media = text("media" in row ? row.media : (row.cell_mode ?? ""));
    cells.addresses = (
      <div>
        <div>{text(row.addr4)}</div>
        <div>{text(row.addr6)}</div>
      </div>
    );
    rows.push({ key: key(text(row.identifier)), cells });
  }
  return <TableWidget headerless rows={rows} />;
}

export const Interfaces: WidgetType = {
  component: InterfacesWidget,
  maxHeight: 650,
};
