// views/OPNsense/Wireguard/diagnostics.volt: VPN: WireGuard: Status. The records of
// `wireguard/service/show`, searched, never selected: a status icon (Online for an
// interface up or a peer seen in the last 300 seconds, Stale for a peer seen before that,
// else Offline), the handshake's date (hidden) and age in seconds, and the byte counters
// as byteFormat() prints them when above 0. The Type filter beside the search sends the
// chosen types as `type` and searches again.
import CheckCircleIcon from "@mui/icons-material/CheckCircle";
import CancelIcon from "@mui/icons-material/Cancel";
import HelpIcon from "@mui/icons-material/Help";
import TextField from "@mui/material/TextField";
import Tooltip from "@mui/material/Tooltip";
import { useState } from "react";
import { byteFormat, ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { gridOf, text } from "../ipsec/grid";

/** The volt's `status` formatter. */
function Status({ row }: { row: Row }) {
  const t = useTranslations();
  const [title, icon] =
    row.type === "peer" && row["peer-status"] === "stale"
      ? [t("Stale"), <HelpIcon key="stale" fontSize="small" />]
      : (row.type === "interface" && row.status === "up") ||
          (row.type === "peer" && row["peer-status"] === "online")
        ? [
            t("Online"),
            <CheckCircleIcon key="on" fontSize="small" color="success" />,
          ]
        : [
            t("Offline"),
            <CancelIcon key="off" fontSize="small" color="error" />,
          ];
  return (
    <Tooltip title={title}>
      <span role="img" aria-label={title}>
        {icon}
      </span>
    </Tooltip>
  );
}

export function WireguardDiagnostics() {
  const t = useTranslations();
  const [types, setTypes] = useState<string[]>([]);
  const [reload, setReload] = useState(0);
  return (
    <ModelGrid
      grid={gridOf("grid-sessions", [
        ["status", t("Status"), { formatter: "status" }],
        ["if", t("Device")],
        ["type", t("Type")],
        [
          "public-key",
          t("Public key"),
          { identifier: "true", visible: "false" },
        ],
        ["name", t("Name")],
        ["endpoint", t("Port / Endpoint")],
        [
          "latest-handshake-epoch",
          t("Handshake"),
          { formatter: "epoch", type: "numeric", visible: "false" },
        ],
        [
          "latest-handshake-age",
          t("Handshake Age"),
          { formatter: "seconds", type: "numeric" },
        ],
        ["transfer-tx", t("Sent"), { formatter: "bytes", type: "numeric" }],
        ["transfer-rx", t("Received"), { formatter: "bytes", type: "numeric" }],
      ])}
      endpoints={{ search: "/api/wireguard/service/show", get: "" }}
      select={false}
      reload={reload}
      requestHandler={(request) =>
        types.length > 0 ? { ...request, type: types } : { ...request }
      }
      formatters={{
        status: (row) => <Status row={row} />,
        bytes: (row, column) => {
          const value = row[column["column-id"]];
          return typeof value === "number" && value > 0
            ? byteFormat(value, 2)
            : text(value);
        },
        epoch: (row, column) => text(row[column["column-id"]]),
        seconds: (row, column) => {
          const value = row[column["column-id"]];
          return value === null || value === undefined ? "" : `${text(value)}s`;
        },
      }}
      actions={
        <TextField
          select
          size="small"
          sx={{ width: 200 }}
          value={types}
          slotProps={{
            select: { native: true, multiple: true },
            htmlInput: { "aria-label": t("Type") },
          }}
          onChange={(event) => {
            const target = event.target as unknown as HTMLSelectElement;
            setTypes(
              Array.from(target.selectedOptions, (option) => option.value),
            );
            setReload((count) => count + 1);
          }}
        >
          <option value="interface">{t("Instance")}</option>
          <option value="peer">{t("Peer")}</option>
        </TextField>
      }
    />
  );
}
