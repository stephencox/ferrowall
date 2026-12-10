// www/js/widgets/IpsecLeases.js: the IPsec pools' users (online first) with their state and
// their addresses, under a count of users online and offline, every 4 s. IPsec off or no
// leases links to the connections.
import PersonIcon from "@mui/icons-material/Person";
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import { call } from "../../api";
import { decodeEntities } from "../../html";
import { type GridRow, TableWidget } from "../TableWidget";
import { useWidgetLoad, type WidgetProps, type WidgetType } from "../Widget";
import { keyer } from "../../unique";

interface Lease {
  user?: unknown;
  address?: unknown;
  online?: unknown;
}

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

function IpsecLeasesWidget({ translations, tick }: WidgetProps) {
  const data = useWidgetLoad(tick, "leases", async () => {
    const status = await call<{ enabled?: unknown }>(
      "GET",
      "/api/ipsec/connections/is_enabled",
    );
    if (!status.enabled) return { enabled: false, leases: [] as Lease[] };
    const pools = await call<{ leases?: unknown }>(
      "GET",
      "/api/ipsec/leases/pools",
    );
    return {
      enabled: true,
      leases: Array.isArray(pools.leases) ? (pools.leases as Lease[]) : [],
    };
  });
  if (!data) return null;
  const error = (message: string | undefined) => (
    <Box>
      <Link href="/ui/ipsec/connections">{message}</Link>
    </Box>
  );
  if (!data.enabled) return error(translations.unconfigured);
  if (data.leases.length === 0) return error(translations.noleases);
  const users = new Map<string, { addresses: string[]; online: boolean }>();
  for (const lease of data.leases) {
    const user = text(lease.user);
    const entry = users.get(user) ?? { addresses: [], online: false };
    entry.addresses.push(text(lease.address));
    if (lease.online === true) entry.online = true;
    users.set(user, entry);
  }
  const sorted = [...users.entries()].sort(
    ([, a], [, b]) => Number(b.online) - Number(a.online),
  );
  const online = sorted.filter(([, entry]) => entry.online).length;
  // The counts' row, then a row per user (the users are unique: a map's keys).
  const rows: GridRow[] = [
    {
      key: "counts",
      cells: {
        user: (
          <span>
            {`${translations.users ?? ""}: ${sorted.length} | ${translations.online ?? ""}: ${online} | ${translations.offline ?? ""}: ${sorted.length - online}`}
          </span>
        ),
      },
    },
    ...sorted.map(([user, entry]) => {
      const addressKey = keyer();
      return {
        key: `user ${user}`,
        cells: {
          user: (
            <div>
              <PersonIcon
                color={entry.online ? "success" : "error"}
                titleAccess={
                  entry.online ? translations.online : translations.offline
                }
                sx={{ fontSize: 14, mr: 1, verticalAlign: "middle" }}
              />
              <b>{user}</b>
              <Box sx={{ my: 0.5 }}>
                {entry.addresses.map((address) => (
                  <div key={addressKey(address)}>{address}</div>
                ))}
              </Box>
            </div>
          ),
        },
      };
    }),
  ];
  return <TableWidget headerless rows={rows} />;
}

export const IpsecLeases: WidgetType = {
  component: IpsecLeasesWidget,
  tickTimeout: 4,
  maxHeight: 650,
};
