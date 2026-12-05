// views/OPNsense/CaptivePortal/clients.volt: Services: Captive Portal: Sessions. The zones
// (`session/zones`) as a multiple select ("All Zones" when none is chosen) posting
// `selected_zones` with each search; the sessions keyed by session id, the user name before
// any `@`, the addresses one per line ("-" without any), bytes and times as the volt
// formats them; Disconnect asks, then posts the session id to `session/disconnect`.
import LinkOffIcon from "@mui/icons-material/LinkOff";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import IconButton from "@mui/material/IconButton";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useEffect, useState } from "react";
import { call } from "../../api";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";

const X = "/api/captiveportal/session/";

const text = (value: unknown) =>
  typeof value === "string"
    ? value
    : typeof value === "number" || typeof value === "boolean"
      ? String(value)
      : "";

function grid(t: (text: string) => string): FormGrid {
  const column = (
    id: string,
    label: string,
    visible = true,
    formatter?: string,
    key = false,
  ) => ({
    "column-id": id,
    label: t(label),
    type: "string",
    visible: String(visible),
    sortable: "true",
    identifier: String(key),
    formatter,
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-clients",
    fields: [
      column("sessionId", "Session", false, undefined, true),
      column("zoneid", "Zoneid", false),
      column("userName", "Username", true, "userName"),
      column("macAddress", "MAC address"),
      column("ipAddress", "IP Address", true, "ipAddress"),
      column("bytes_in", "Bytes (in)", true, "bytes"),
      column("bytes_out", "Bytes (out)", true, "bytes"),
      column("startTime", "Connected since", true, "datetime"),
      column("last_accessed", "Last accessed", true, "datetime"),
    ],
  };
}

const formatters = {
  /** `username@ip` shown as the user name. */
  userName: (row: Row) => {
    const name = text(row.userName);
    return name.includes("@") ? name.split("@")[0] || name : name;
  },
  /** Each address on its own line, "-" without any. */
  ipAddress: (row: Row) => {
    const ips = Array.isArray(row.ipAddresses) ? row.ipAddresses.map(text) : [];
    if (ips.length === 0)
      return <Typography color="text.secondary">-</Typography>;
    return (
      <span title={ips.join("\n")}>
        {ips.map((ip) => (
          <div key={ip}>{ip}</div>
        ))}
      </span>
    );
  },
};

export function CaptivePortalSessions() {
  const t = useTranslations();
  const [zones, setZones] = useState<[string, string][]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  const [reload, setReload] = useState(0);
  const [disconnecting, setDisconnecting] = useState<string>();
  const [columns] = useState(() => grid(t));
  useEffect(() => {
    void call<Record<string, string> | string[]>("GET", `${X}zones/`).then(
      (answer) =>
        setZones(Object.entries(answer).map(([id, name]) => [id, text(name)])),
      () => undefined,
    );
  }, []);
  const disconnect = async (session: string) => {
    setDisconnecting(undefined);
    await call<unknown>("POST", `${X}disconnect`, { sessionId: session });
    setReload((count) => count + 1);
  };
  return (
    <Stack spacing={2}>
      <ModelGrid
        grid={columns}
        datakey="sessionId"
        reload={reload}
        select={false}
        endpoints={{ search: `${X}search/`, get: "" }}
        formatters={formatters}
        requestHandler={(request) => ({ ...request, selected_zones: chosen })}
        commands={() => []}
        rowCommands={(row: Row) => (
          <IconButton
            size="small"
            aria-label={t("Disconnect")}
            title={t("Disconnect")}
            onClick={() => setDisconnecting(text(row.sessionId))}
          >
            <LinkOffIcon fontSize="small" />
          </IconButton>
        )}
        actions={
          <TextField
            select
            size="small"
            label={t("All Zones")}
            value={chosen}
            slotProps={{
              select: { multiple: true, native: true },
              inputLabel: { shrink: true },
            }}
            onChange={(event) => {
              const select = event.target as unknown as HTMLSelectElement;
              setChosen(
                [...select.selectedOptions].map((option) => option.value),
              );
              setReload((count) => count + 1);
            }}
          >
            {zones.map(([id, name]) => (
              <option key={id} value={id}>
                {name}
              </option>
            ))}
          </TextField>
        }
      />
      <Dialog
        open={disconnecting !== undefined}
        onClose={() => setDisconnecting(undefined)}
      >
        <DialogTitle>{t("Confirm disconnect")}</DialogTitle>
        <DialogContent>
          {t("Do you want to disconnect the selected client?")}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => void disconnect(disconnecting ?? "")}>
            {t("Yes")}
          </Button>
          <Button onClick={() => setDisconnecting(undefined)}>
            {t("Cancel")}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
