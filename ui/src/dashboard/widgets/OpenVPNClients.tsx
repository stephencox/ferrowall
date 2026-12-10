// www/js/widgets/OpenVPNClients.js: the OpenVPN servers' connected clients (busiest first),
// each with its state, common name, addresses, time connected and transfer, and Kill, every
// tick. A kill not found by session id is retried by common name; it locks the list until
// it is done. Stock sorts by the two byte counts' strings joined ("90" + "10"), and its
// "none" message replaces the table for good; here the counts are added and connections
// that appear later are shown.
import ArrowDownwardIcon from "@mui/icons-material/ArrowDownward";
import ArrowUpwardIcon from "@mui/icons-material/ArrowUpward";
import CircleIcon from "@mui/icons-material/Circle";
import CloseIcon from "@mui/icons-material/Close";
import Box from "@mui/material/Box";
import CircularProgress from "@mui/material/CircularProgress";
import IconButton from "@mui/material/IconButton";
import Link from "@mui/material/Link";
import Stack from "@mui/material/Stack";
import { call } from "../../api";
import { decodeEntities } from "../../html";
import { formatBytes } from "../format";
import { type LeftRow, TableWidget } from "../TableWidget";
import { useWidgetLoad, type WidgetProps, type WidgetType } from "../Widget";
import { useLocked } from "./locked";

const KILL = "/api/openvpn/service/kill_session";

type Session = Record<string, unknown>;

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

const total = (session: Session) =>
  Number(session.bytes_received) + Number(session.bytes_sent);

function OpenVPNClientsWidget({ translations, tick }: WidgetProps) {
  const locked = useLocked(tick);
  const data = useWidgetLoad(
    locked.key,
    "sessions",
    locked.loading(async () => {
      const found = await call<{ rows?: unknown }>(
        "POST",
        "/api/openvpn/service/search_sessions",
        { type: ["server"] },
      );
      return Array.isArray(found.rows) ? (found.rows as Session[]) : [];
    }),
  );
  if (!data) return null;
  if (data.length === 0)
    return (
      <Box>
        <Link href="/ui/openvpn/instances">{translations.noclients}</Link>
      </Box>
    );
  const servers = new Map<
    string,
    { description: string; clients: Session[] }
  >();
  for (const session of data) {
    const id = text(session.id).split("_")[0] ?? "";
    const server = servers.get(id) ?? {
      description: text(session.description),
      clients: [],
    };
    if (session.is_client === true) server.clients.push(session);
    else server.description = text(session.description);
    servers.set(id, server);
  }
  const kill = (client: Session) => {
    const [serverId = "", sessionId = ""] = text(client.id).split("_");
    return async () => {
      const answer = await call<{ status?: unknown }>("POST", KILL, {
        server_id: serverId,
        session_id: sessionId,
      });
      if (answer.status === "not_found")
        await call("POST", KILL, {
          server_id: serverId,
          session_id: text(client.common_name),
        });
    };
  };
  // A row per server, by its id (a map's keys, so unique).
  const rows: LeftRow[] = [...servers].map(([id, server]) => ({
    key: `server ${id}`,
    head: (
      <div>
        {`${translations.server ?? ""} ${server.description}`}
        <Box sx={{ py: 0.5, fontSize: 12 }}>
          {`${translations.clients ?? ""}: ${server.clients.length}`}
        </Box>
      </div>
    ),
    value: (
      <div>
        {[...server.clients]
          .sort((a, b) => total(b) - total(a))
          .map((client) => {
            const status = text(client.status);
            const name = text(client.common_name);
            const control = `kill/${text(client.id)}`;
            return (
              <Box key={text(client.id)}>
                <Stack
                  direction="row"
                  spacing={1}
                  sx={{ alignItems: "center" }}
                >
                  <CircleIcon
                    color={
                      status === ""
                        ? "disabled"
                        : status === "failed"
                          ? "error"
                          : "success"
                    }
                    titleAccess={status}
                    sx={{ fontSize: 11 }}
                  />
                  <Link
                    href={`/ui/openvpn/status#search=${encodeURIComponent(name)}`}
                    target="_blank"
                    rel="noopener noreferrer"
                  >
                    {name}
                  </Link>
                  <IconButton
                    size="small"
                    sx={{ ml: "auto" }}
                    aria-label={`${translations.kill ?? ""}: ${name}`}
                    title={translations.kill}
                    onClick={() => void locked.run(control, kill(client))}
                  >
                    {locked.busy === control ? (
                      <CircularProgress size={13} color="inherit" />
                    ) : (
                      <CloseIcon sx={{ fontSize: 13 }} />
                    )}
                  </IconButton>
                </Stack>
                <div>
                  {[
                    client.real_address,
                    client.virtual_address,
                    client.virtual_ipv6_address,
                  ]
                    .map(text)
                    .filter(Boolean)
                    .join(" | ")}
                </div>
                <div>{text(client.connected_since)}</div>
                <Box sx={{ pb: 1 }}>
                  <ArrowDownwardIcon sx={{ fontSize: 13 }} />{" "}
                  {formatBytes(client.bytes_received, 0)} |{" "}
                  <ArrowUpwardIcon sx={{ fontSize: 13 }} />{" "}
                  {formatBytes(client.bytes_sent, 0)}
                </Box>
              </Box>
            );
          })}
      </div>
    ),
  }));
  return <TableWidget rows={rows} />;
}

export const OpenVPNClients: WidgetType = {
  component: OpenVPNClientsWidget,
  maxHeight: 650,
};
