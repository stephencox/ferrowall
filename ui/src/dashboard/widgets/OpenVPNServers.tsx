// www/js/widgets/OpenVPNServers.js: the OpenVPN client instances, each with its state
// (connected/ok green, failed red, otherwise amber, none grey and "Stopped"), its
// description linked to the status page, its peer, and when running its address, time
// connected and transfer, every tick. Stock's "none" message replaces the table for good;
// here a connection that appears later is shown.
import ArrowDownwardIcon from "@mui/icons-material/ArrowDownward";
import ArrowUpwardIcon from "@mui/icons-material/ArrowUpward";
import CircleIcon from "@mui/icons-material/Circle";
import SwapHorizIcon from "@mui/icons-material/SwapHoriz";
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import Stack from "@mui/material/Stack";
import { call } from "../../api";
import { decodeEntities } from "../../html";
import { formatBytes } from "../format";
import { type LeftRow, TableWidget } from "../TableWidget";
import { useWidgetLoad, type WidgetProps, type WidgetType } from "../Widget";
import { keyer } from "../../unique";

type Session = Record<string, unknown>;

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

function colour(status: string): "success" | "error" | "warning" | "disabled" {
  if (status === "") return "disabled";
  if (status === "connected" || status === "ok") return "success";
  return status === "failed" ? "error" : "warning";
}

function OpenVPNServersWidget({ translations, tick }: WidgetProps) {
  const data = useWidgetLoad(tick, "sessions", async () => {
    const found = await call<{ rows?: unknown }>(
      "POST",
      "/api/openvpn/service/search_sessions",
      { type: ["client"] },
    );
    return Array.isArray(found.rows) ? (found.rows as Session[]) : [];
  });
  if (!data) return null;
  if (data.length === 0)
    return (
      <Box>
        <Link href="/ui/openvpn/instances">{translations.noservers}</Link>
      </Box>
    );
  // A row per client instance, by its id.
  const key = keyer();
  const rows: LeftRow[] = data.map((server) => {
    const status = text(server.status);
    const description = text(server.description);
    return {
      key: key(text(server.id)),
      head: (
        <Stack
          direction="row"
          spacing={1}
          sx={{ alignItems: "center", flexWrap: "wrap" }}
        >
          <CircleIcon
            color={colour(status)}
            titleAccess={status || translations.stopped}
            sx={{ fontSize: 11 }}
          />
          <Link
            href={`/ui/openvpn/status#search=${encodeURIComponent(description)}`}
            target="_blank"
            rel="noopener noreferrer"
          >
            {description || translations.client}
          </Link>
          <SwapHorizIcon sx={{ fontSize: 13 }} />
          <span>{text(server.real_address)}</span>
        </Stack>
      ),
      value:
        status === "" ? (
          ""
        ) : (
          <div>
            <div>{text(server.virtual_address)}</div>
            <div>{text(server.connected_since)}</div>
            <Box sx={{ pb: 1 }}>
              <ArrowDownwardIcon sx={{ fontSize: 13 }} />{" "}
              {formatBytes(server.bytes_received, 0)} |{" "}
              <ArrowUpwardIcon sx={{ fontSize: 13 }} />{" "}
              {formatBytes(server.bytes_sent, 0)}
            </Box>
          </div>
        ),
    };
  });
  return <TableWidget rows={rows} />;
}

export const OpenVPNServers: WidgetType = {
  component: OpenVPNServersWidget,
  maxHeight: 650,
};
