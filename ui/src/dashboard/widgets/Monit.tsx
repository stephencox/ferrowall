// www/js/widgets/Monit.js: each Monit service with its state (green for status "0", else
// red) and its type, linked to Monit's status page, every tick; Monit off links to its
// settings. One service comes as an object rather than a list (XML to JSON): it is one
// row, where stock walks the object's fields as services.
import CircleIcon from "@mui/icons-material/Circle";
import DesktopWindowsIcon from "@mui/icons-material/DesktopWindows";
import DnsIcon from "@mui/icons-material/Dns";
import FolderIcon from "@mui/icons-material/Folder";
import InsertDriveFileIcon from "@mui/icons-material/InsertDriveFile";
import PublicIcon from "@mui/icons-material/Public";
import SettingsIcon from "@mui/icons-material/Settings";
import SortIcon from "@mui/icons-material/Sort";
import StorageIcon from "@mui/icons-material/Storage";
import ViewInArIcon from "@mui/icons-material/ViewInAr";
import Link from "@mui/material/Link";
import Stack from "@mui/material/Stack";
import { decodeEntities } from "../../html";
import { type LeftRow, TableWidget } from "../TableWidget";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";
import { keyer } from "../../unique";

/** The service types' keys in Monit's order (0–8), and stock's icon for each. */
const TYPES = [
  ["filesystem", StorageIcon],
  ["directory", FolderIcon],
  ["file", InsertDriveFileIcon],
  ["process", SettingsIcon],
  ["host", DesktopWindowsIcon],
  ["system", DnsIcon],
  ["fifo", SortIcon],
  ["custom", ViewInArIcon],
  ["network", PublicIcon],
] as const;

type Service = Record<string, unknown>;

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

function MonitWidget({ translations, tick }: WidgetProps) {
  const data = useWidgetData<{
    result?: unknown;
    status?: { service?: Service | Service[] };
  }>("/api/monit/status/get/xml", tick);
  if (!data) return null;
  if (data.result !== "ok")
    return <Link href="/ui/monit">{translations.unconfigured}</Link>;
  const found = data.status?.service;
  const services = Array.isArray(found) ? found : found ? [found] : [];
  const key = keyer();
  const rows: LeftRow[] = services.map((service) => {
    const ok = text(service.status) === "0";
    const attributes = service["@attributes"] as
      | Record<string, unknown>
      | undefined;
    const type = TYPES[Number(text(attributes?.type))];
    const TypeIcon = type?.[1] ?? CircleIcon;
    return {
      key: key(text(service.name)),
      head: (
        <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
          <CircleIcon
            color={ok ? "success" : "error"}
            titleAccess={ok ? translations.ok : translations.failed}
            sx={{ fontSize: 11 }}
          />
          <TypeIcon
            titleAccess={type ? translations[type[0]] : undefined}
            sx={{ fontSize: 13 }}
          />
          <Link href="/ui/monit/status">{text(service.name)}</Link>
        </Stack>
      ),
      value: "",
    };
  });
  return <TableWidget rows={rows} />;
}

export const Monit: WidgetType = { component: MonitWidget };
