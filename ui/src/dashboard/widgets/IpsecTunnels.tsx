// www/js/widgets/IpsecTunnels.js: the phase 1 tunnels (connected first) under a count, each
// with its addresses linked to its sessions, its install time (or "Phase2 disconnected",
// or "Tunnel defunct" without an IKE id), its bytes, and Connect or Disconnect, every tick.
// An action locks the list until it is done. Stock keys its rows by IKE id, so defunct
// tunnels overwrite each other and gone ones stay; here the rows are each answer's.
import ArrowDownwardIcon from "@mui/icons-material/ArrowDownward";
import ArrowUpwardIcon from "@mui/icons-material/ArrowUpward";
import CloseIcon from "@mui/icons-material/Close";
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import SwapHorizIcon from "@mui/icons-material/SwapHoriz";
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
import { keyer } from "../../unique";

const PHASE1 = "/api/ipsec/sessions/search_phase1";

type Tunnel = Record<string, unknown>;

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

function IpsecTunnelsWidget({ translations, tick }: WidgetProps) {
  const locked = useLocked(tick);
  const data = useWidgetLoad(
    locked.key,
    "tunnels",
    locked.loading(async () => {
      const status = await call<{ enabled?: unknown }>(
        "GET",
        "/api/ipsec/connections/is_enabled",
      );
      if (!status.enabled) return { enabled: false, rows: [] as Tunnel[] };
      const found = await call<{ rows?: unknown }>("GET", PHASE1);
      return {
        enabled: true,
        rows: Array.isArray(found.rows) ? (found.rows as Tunnel[]) : [],
      };
    }),
  );
  if (!data) return null;
  const error = (message: string | undefined) => (
    <Box>
      <Link href="/ui/ipsec/connections">{message}</Link>
    </Box>
  );
  if (!data.enabled) return error(translations.unconfigured);
  if (data.rows.length === 0) return error(translations.notunnels);
  const na = translations.notavailable ?? "";
  const tunnels = [...data.rows].sort(
    (a, b) => Number(b.connected === true) - Number(a.connected === true),
  );
  const online = tunnels.filter((tunnel) => tunnel.connected === true).length;
  const bytes = (value: unknown) =>
    value !== null && value !== undefined && value !== 0
      ? formatBytes(value)
      : na;
  // The counts' row, then a row per tunnel: its phase 1's name.
  const key = keyer();
  const rows: LeftRow[] = [
    {
      key: key("counts"),
      head: (
        <span>
          {`${translations.total ?? ""}: ${tunnels.length} | ${translations.online ?? ""}: ${online} | ${translations.offline ?? ""}: ${tunnels.length - online}`}
        </span>
      ),
      value: "",
    },
  ];
  for (const tunnel of tunnels) {
    const connected = tunnel.connected === true;
    const description = text(tunnel.phase1desc) || na;
    const ikeid = tunnel.ikeid;
    const installTime = tunnel["install-time"];
    const defunct = ikeid === null || ikeid === undefined;
    const action = connected ? "disconnect" : "connect";
    const control = `${action}/${text(ikeid)}`;
    rows.push({
      key: key(`tunnel ${text(tunnel.name)}`),
      head: (
        <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
          <SwapHorizIcon
            color={connected ? "success" : "error"}
            titleAccess={connected ? translations.online : translations.offline}
            sx={{ fontSize: 16 }}
          />
          <b>{description}</b>
        </Stack>
      ),
      value: (
        <div>
          <Stack direction="row" sx={{ alignItems: "center" }}>
            <Link
              href={`/ui/ipsec/sessions#search=${encodeURIComponent(text(tunnel.name))}`}
              target="_blank"
              rel="noopener noreferrer"
            >
              {`${text(tunnel["local-addrs"]) || na} | ${text(tunnel["remote-addrs"]) || na}`}
            </Link>
            {!defunct && (
              <IconButton
                size="small"
                sx={{ ml: "auto" }}
                aria-label={`${translations[action] ?? action}: ${description}`}
                title={translations[action]}
                onClick={() =>
                  void locked.run(control, () =>
                    call(
                      "POST",
                      `/api/ipsec/sessions/${action}/${text(ikeid)}`,
                      {
                        ikeid: text(ikeid),
                      },
                    ),
                  )
                }
              >
                {locked.busy === control ? (
                  <CircularProgress size={13} color="inherit" />
                ) : connected ? (
                  <CloseIcon sx={{ fontSize: 13 }} />
                ) : (
                  <PlayArrowIcon sx={{ fontSize: 13 }} />
                )}
              </IconButton>
            )}
          </Stack>
          <div>
            {defunct
              ? translations.defunct
              : installTime === null || installTime === undefined
                ? translations.nophase2connected
                : `${translations.installtime ?? ""}: ${text(installTime)}s`}
          </div>
          {installTime !== null && (
            <Box sx={{ pb: 1 }}>
              <ArrowDownwardIcon sx={{ fontSize: 13 }} />{" "}
              {bytes(tunnel["bytes-in"])} |{" "}
              <ArrowUpwardIcon sx={{ fontSize: 13 }} />{" "}
              {bytes(tunnel["bytes-out"])}
            </Box>
          )}
        </div>
      ),
    });
  }
  return <TableWidget rows={rows} />;
}

export const IpsecTunnels: WidgetType = {
  component: IpsecTunnelsWidget,
  maxHeight: 650,
};
