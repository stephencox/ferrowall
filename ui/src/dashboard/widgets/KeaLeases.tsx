// www/js/widgets/KeaLeases.js: Kea's v4 and v6 leases together, newest first, under their
// added-up counts, every tick; both off links to Kea's settings. Stock asks each family for
// the leases to show and shows them all, so up to twice as many; here it is that many in
// all. The counts' labels are stock's own English ("Active", "Inactive", "Total").
import { call } from "../../api";
import { type LeftRow, TableWidget } from "../TableWidget";
import { useWidgetLoad, type WidgetProps, type WidgetType } from "../Widget";
import {
  leaseKey,
  leaseOptions,
  leaseRow,
  leasesToShow,
  message,
  type Lease,
} from "./leases";
import { keyer } from "../../unique";

interface Search {
  rows?: unknown;
  stats?: { active?: unknown; inactive?: unknown; total?: unknown };
}

interface Leases {
  enabled: boolean;
  rows: Array<{ lease: Lease; family: "v4" | "v6" }>;
  active: number;
  inactive: number;
  total: number;
}

const number = (value: unknown) => (typeof value === "number" ? value : 0);

async function load(limit: number): Promise<Leases> {
  const [v4, v6] = await Promise.all([
    call<{ dhcpv4?: { general?: { enabled?: unknown } } }>(
      "GET",
      "/api/kea/dhcpv4/get",
    ),
    call<{ dhcpv6?: { general?: { enabled?: unknown } } }>(
      "GET",
      "/api/kea/dhcpv6/get",
    ),
  ]);
  if (
    v4.dhcpv4?.general?.enabled !== "1" &&
    v6.dhcpv6?.general?.enabled !== "1"
  )
    return { enabled: false, rows: [], active: 0, inactive: 0, total: 0 };
  const body = { rowCount: limit, sort: { expire: "desc" } };
  const [leases4, leases6] = await Promise.all([
    call<Search>("POST", "/api/kea/leases4/search", body),
    call<Search>("POST", "/api/kea/leases6/search", body),
  ]);
  const tagged = (found: Search, family: "v4" | "v6") =>
    (Array.isArray(found.rows) ? (found.rows as Lease[]) : []).map((lease) => ({
      lease,
      family,
    }));
  const stat = (key: "active" | "inactive" | "total") =>
    number(leases4.stats?.[key]) + number(leases6.stats?.[key]);
  return {
    enabled: true,
    rows: [...tagged(leases4, "v4"), ...tagged(leases6, "v6")]
      .sort((a, b) => Number(b.lease.expire) - Number(a.lease.expire))
      .slice(0, limit),
    active: stat("active"),
    inactive: stat("inactive"),
    total: stat("total"),
  };
}

function KeaLeasesWidget({ config, translations, tick }: WidgetProps) {
  const limit = leasesToShow(config);
  const data = useWidgetLoad(tick, String(limit), () => load(limit));
  if (!data) return null;
  if (!data.enabled)
    return message(translations.unconfigured, "/ui/kea/dhcp/v4#settings");
  if (data.total === 0)
    return message(translations.noleases, "/ui/kea/dhcp/leases4");
  const notAvailable = translations.notavailable ?? "";
  // The counts' row first; a lease's key is its family, address and MAC.
  const key = keyer();
  const rows: LeftRow[] = [
    {
      key: key("counts"),
      head: (
        <span>{`Active: ${data.active} | Inactive: ${data.inactive} | Total: ${data.total}`}</span>
      ),
      value: "",
    },
    ...data.rows.map(({ lease, family }) =>
      leaseRow(
        lease,
        notAvailable,
        `/ui/kea/dhcp/${family === "v4" ? "leases4" : "leases6"}`,
        key(`${family} ${leaseKey(lease)}`),
      ),
    ),
  ];
  return <TableWidget rows={rows} />;
}

export const KeaLeases: WidgetType = {
  component: KeaLeasesWidget,
  options: leaseOptions,
  maxHeight: 650,
};
