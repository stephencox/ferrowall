// www/js/widgets/DnsmasqLeases.js: the pool's use as a bar (leases of `lease_max`, 1000 when
// empty), then the newest leases (as many as chosen, 2 by default), every tick. Dnsmasq off
// or no leases links to its settings or leases.
import Box from "@mui/material/Box";
import LinearProgress from "@mui/material/LinearProgress";
import type { ReactNode } from "react";
import { call } from "../../api";
import { TableWidget } from "../TableWidget";
import { useWidgetLoad, type WidgetProps, type WidgetType } from "../Widget";
import {
  leaseOptions,
  leaseRow,
  leasesToShow,
  message,
  text,
  type Lease,
} from "./leases";

function DnsmasqLeasesWidget({ config, translations, tick }: WidgetProps) {
  const limit = leasesToShow(config);
  const data = useWidgetLoad(tick, String(limit), async () => {
    const settings = await call<{
      dnsmasq?: { enable?: unknown; dhcp?: { lease_max?: unknown } };
    }>("GET", "/api/dnsmasq/settings/get");
    if (settings.dnsmasq?.enable !== "1")
      return { enabled: false, max: 0, total: 0, rows: [] as Lease[] };
    const leases = await call<{ rows?: unknown; total?: unknown }>(
      "POST",
      "/api/dnsmasq/leases/search",
      { rowCount: Math.max(1, limit), sort: { expire: "desc" } },
    );
    const rows = Array.isArray(leases.rows) ? (leases.rows as Lease[]) : [];
    const rawMax = text(settings.dnsmasq.dhcp?.lease_max).trim();
    return {
      enabled: true,
      max: rawMax === "" ? 1000 : Number.parseInt(rawMax, 10),
      total:
        typeof leases.total === "number" && Number.isFinite(leases.total)
          ? leases.total
          : rows.length,
      rows,
    };
  });
  if (!data) return null;
  if (!data.enabled)
    return message(translations.unconfigured, "/ui/dnsmasq/settings#general");
  if (data.total === 0)
    return message(translations.noleases, "/ui/dnsmasq/leases");
  const used = Math.min(data.total, data.max);
  const percent = Math.max(
    0,
    Math.min(100, Math.round((used / (data.max || 1)) * 100)),
  );
  const notAvailable = translations.notavailable ?? "";
  const rows: Array<[ReactNode, ReactNode]> = data.rows.map((lease) =>
    leaseRow(lease, notAvailable, "/ui/dnsmasq/leases"),
  );
  return (
    <Box>
      <Box sx={{ position: "relative", my: 0.5 }}>
        <LinearProgress
          variant="determinate"
          value={percent}
          sx={{ height: 18, borderRadius: 1 }}
        />
        <Box
          sx={{
            position: "absolute",
            inset: 0,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontWeight: "bold",
            fontSize: "0.8rem",
          }}
        >
          {`${percent}% (${used} / ${data.max} ${translations.leases ?? ""})`}
        </Box>
      </Box>
      <TableWidget rows={rows} />
    </Box>
  );
}

export const DnsmasqLeases: WidgetType = {
  component: DnsmasqLeasesWidget,
  options: leaseOptions,
  maxHeight: 650,
};
