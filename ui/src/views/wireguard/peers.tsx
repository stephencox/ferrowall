// general.volt's Peers tab: the peers grid over dialogEditWireguardClient, its PSK with the
// gear that fills it from `client/psk`, and the Instances filter beside the search: its
// choices from `client/list_servers`, fetched after a load while it has none; each change
// searches again with the chosen instances as `servers`.
import QrCodeIcon from "@mui/icons-material/QrCode";
import IconButton from "@mui/material/IconButton";
import Tooltip from "@mui/material/Tooltip";
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import TextField from "@mui/material/TextField";
import { useCallback, useState } from "react";
import { call } from "../../api";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row, SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { generated } from "./keys";

const API = "/api/wireguard/client/";
const FORM = "dialogEditWireguardClient";

const psk = generated("Generate new psk.", `${API}psk`, [
  ["client.psk", "psk"],
]);

interface Listed {
  rows?: { uuid: string; name: string }[];
}

/** The Peers grid; `onOpen` takes a peer with a stored private key to the generator
 * (26.7.10's "Open in peer generator"). */
export function Peers({
  reload,
  onOpen = () => undefined,
}: {
  reload: number;
  onOpen?: (row: Row) => void;
}) {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Wireguard", FORM);
  const grid = useFormGrid("OPNsense", "Wireguard", FORM, FORM);
  const [servers, setServers] = useState<{ uuid: string; name: string }[]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  const [filtered, setFiltered] = useState(0);
  // One handler while the servers chosen stay: a new one is a new search, and an answer
  // can set `servers`.
  const withServers = useCallback(
    (request: SearchRequest) =>
      chosen.length > 0 ? { ...request, servers: chosen } : { ...request },
    [chosen],
  );
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  const listServers = () => {
    if (servers.length > 0) return;
    call<Listed>("GET", `${API}list_servers`).then(
      (answer) => {
        if (answer.rows !== undefined) setServers(answer.rows);
      },
      () => undefined,
    );
  };
  return (
    <ModelGrid
      grid={grid}
      dialog={dialog}
      title={t("Edit peer")}
      reload={reload + filtered}
      renderers={{ "client.psk": psk }}
      requestHandler={withServers}
      onResult={listServers}
      rowCommands={(row) =>
        typeof row.privkey === "string" && row.privkey !== "" ? (
          <Tooltip title={t("Open in peer generator")}>
            <IconButton
              size="small"
              aria-label={t("Open in peer generator")}
              onClick={() => onOpen(row)}
            >
              <QrCodeIcon fontSize="small" />
            </IconButton>
          </Tooltip>
        ) : null
      }
      actions={
        <TextField
          select
          size="small"
          sx={{ width: 200 }}
          value={chosen}
          slotProps={{
            select: { native: true, multiple: true },
            htmlInput: { "aria-label": t("Instances") },
          }}
          onChange={(event) => {
            const target = event.target as unknown as HTMLSelectElement;
            setChosen(
              Array.from(target.selectedOptions, (option) => option.value),
            );
            setFiltered((count) => count + 1);
          }}
        >
          {servers.map((server) => (
            <option key={server.uuid} value={server.uuid}>
              {server.name}
            </option>
          ))}
        </TextField>
      }
      endpoints={{
        search: `${API}search_client`,
        get: `${API}get_client/`,
        set: `${API}set_client/`,
        add: `${API}add_client/`,
        del: `${API}del_client/`,
        toggle: `${API}toggle_client/`,
      }}
    />
  );
}
