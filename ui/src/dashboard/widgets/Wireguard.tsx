// www/js/widgets/Wireguard.js: the WireGuard peers (online, stale, then offline) under a
// count, each with its state, its interface and name linked to the peer, its allowed IPs,
// and its last handshake and transfer once it has had one, every tick. WireGuard off or no
// peers links to its settings. Stock tests `general.enabled` for truth, and "0" is true in
// JavaScript, so a disabled WireGuard still lists its peers; here "1" is on.
import ArrowDownwardIcon from "@mui/icons-material/ArrowDownward";
import ArrowUpwardIcon from "@mui/icons-material/ArrowUpward";
import CancelIcon from "@mui/icons-material/Cancel";
import CheckCircleIcon from "@mui/icons-material/CheckCircle";
import HelpIcon from "@mui/icons-material/Help";
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import Stack from "@mui/material/Stack";
import { call } from "../../api";
import { decodeEntities } from "../../html";
import { formatBytes } from "../format";
import { type LeftRow, TableWidget } from "../TableWidget";
import { useWidgetLoad, type WidgetProps, type WidgetType } from "../Widget";
import { keyer } from "../../unique";

type Row = Record<string, unknown>;

const RANK: Record<string, number> = { online: 0, stale: 1 };

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

function WireguardWidget({ translations, tick }: WidgetProps) {
  const data = useWidgetLoad(tick, "wireguard", async () => {
    const found = await call<{ general?: { enabled?: unknown } }>(
      "GET",
      "/api/wireguard/general/get",
    );
    if (found.general?.enabled !== "1")
      return { enabled: false, rows: [] as Row[] };
    const shown = await call<{ rows?: unknown }>(
      "GET",
      "/api/wireguard/service/show",
    );
    return {
      enabled: true,
      rows: Array.isArray(shown.rows) ? (shown.rows as Row[]) : [],
    };
  });
  if (!data) return null;
  const error = (message: string | undefined) => (
    <Box>
      <Link href="/ui/wireguard/general">{message}</Link>
    </Box>
  );
  if (!data.enabled) return error(translations.unconfigured);
  if (data.rows.length === 0) return error(translations.notunnels);
  const na = translations.notavailable ?? "";
  const peers = data.rows
    .filter((row) => row.type === "peer")
    .sort(
      (a, b) =>
        (RANK[text(a["peer-status"])] ?? 2) -
        (RANK[text(b["peer-status"])] ?? 2),
    );
  const count = (status: string) =>
    peers.filter((peer) => text(peer["peer-status"]) === status).length;
  const online = count("online");
  const stale = count("stale");
  // The counts' row, then a row per peer: its interface and public key.
  const key = keyer();
  const rows: LeftRow[] = [
    {
      key: key("counts"),
      head: (
        <span>
          {`${translations.online ?? ""}: ${online} | ${translations.stale ?? ""}: ${stale} | ${translations.offline ?? ""}: ${peers.length - online - stale}`}
        </span>
      ),
      value: "",
    },
  ];
  for (const peer of peers) {
    const status = text(peer["peer-status"]);
    const icon =
      status === "online" ? (
        <CheckCircleIcon
          color="success"
          titleAccess={translations.online}
          sx={{ fontSize: 16 }}
        />
      ) : status === "stale" ? (
        <HelpIcon titleAccess={translations.stale} sx={{ fontSize: 16 }} />
      ) : (
        <CancelIcon
          color="error"
          titleAccess={translations.offline}
          sx={{ fontSize: 16 }}
        />
      );
    const name = text(peer.name);
    const handshake = text(peer["latest-handshake-epoch"]);
    const transfer = (value: unknown) => (value ? formatBytes(value) : na);
    rows.push({
      key: key(`peer ${text(peer.if)} ${text(peer["public-key"])}`),
      head: (
        <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
          {icon}
          <Link
            href={`/ui/wireguard/general#peers&search=${encodeURIComponent(name)}`}
            target="_blank"
            rel="noopener noreferrer"
          >
            {`${text(peer.if)} | ${name}`}
          </Link>
        </Stack>
      ),
      value: (
        <div>
          <div>{text(peer["allowed-ips"]) || na}</div>
          {handshake && (
            <>
              <div>{handshake}</div>
              <Box sx={{ pb: 1 }}>
                <ArrowDownwardIcon sx={{ fontSize: 13 }} />{" "}
                {transfer(peer["transfer-rx"])} |{" "}
                <ArrowUpwardIcon sx={{ fontSize: 13 }} />{" "}
                {transfer(peer["transfer-tx"])}
              </Box>
            </>
          )}
        </div>
      ),
    });
  }
  return <TableWidget rows={rows} />;
}

export const Wireguard: WidgetType = {
  component: WireguardWidget,
  maxHeight: 650,
};
