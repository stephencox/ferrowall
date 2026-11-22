// views/OPNsense/OpenVPN/status.volt: VPN: OpenVPN: Connection Status, the sessions grid
// (`service/search_sessions`, filtered by type, searched for the address's `#search=`) with
// each row's commands, and the routes grid (`service/search_routes`). A client session is
// killed by its address, else (`not_found`) by its common name; an instance that isn't
// running (no status) starts, one that is restarts or stops.
import CloseIcon from "@mui/icons-material/Close";
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import ReplayIcon from "@mui/icons-material/Replay";
import StopIcon from "@mui/icons-material/Stop";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import IconButton from "@mui/material/IconButton";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import TextField from "@mui/material/TextField";
import Tooltip from "@mui/material/Tooltip";
import { useState, type ReactNode } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { hashParam } from "../firewall/rules_common";

const API = "/api/openvpn/service/";

type Column = [id: string, label: string, extra?: Record<string, string>];

function gridOf(id: string, columns: Column[]): FormGrid {
  return {
    edit_dialog_id: "",
    table_id: id,
    fields: columns.map(([column, label, extra]) => ({
      "column-id": column,
      label,
      type: "string",
      visible: "true",
      sortable: "true",
      identifier: "false",
      ...extra,
    })),
  };
}

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

export function OpenVpnStatus() {
  const t = useTranslations();
  const [tab, setTab] = useState(0);
  const [types, setTypes] = useState<string[]>([]);
  const [reload, setReload] = useState(0);
  const [failure, setFailure] = useState<string>();
  const hidden = { visible: "false", sortable: "false" };
  const sessions = gridOf("grid-sessions", [
    ["id", t("ID"), { ...hidden, identifier: "true" }],
    ["type", t("Type")],
    ["description", t("Description")],
    ["common_name", t("Common Name")],
    ["username", t("Username")],
    ["real_address", t("Real Address")],
    ["virtual_address", t("Virtual IPv4 Address")],
    ["virtual_ipv6_address", t("Virtual IPv6 Address")],
    ["connected_since", t("Connected Since")],
    ["bytes_sent", t("Bytes Sent"), { type: "numeric", formatter: "bytes" }],
    [
      "bytes_received",
      t("Bytes Received"),
      { type: "numeric", formatter: "bytes" },
    ],
    ["status", t("Status")],
  ]);
  const routes = gridOf("grid-routes", [
    ["id", t("ID"), hidden],
    ["type", t("Type")],
    ["description", t("Description")],
    ["common_name", t("Common Name")],
    ["real_address", t("Real Address")],
    ["virtual_address", t("Target Network")],
    ["last_ref", t("Last referenced")],
  ]);
  const act = async (work: () => Promise<void>) => {
    try {
      await work();
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    }
    setReload((count) => count + 1);
  };
  const kill = (row: Row) =>
    act(async () => {
      const parts = text(row.id).split("_");
      if (parts.length !== 2) return;
      const params = { server_id: parts[0], session_id: parts[1] };
      const answer = await call<{ status?: string }>(
        "POST",
        `${API}kill_session/`,
        params,
      );
      if (answer.status === "not_found")
        await call<unknown>("POST", `${API}kill_session/`, {
          ...params,
          session_id: text(row.common_name),
        });
    });
  const service = (action: string, row: Row) =>
    act(async () => {
      await call<unknown>(
        "POST",
        `${API}${action}_service/${text(row.id)}`,
        {},
      );
    });
  const button = (label: string, icon: ReactNode, onClick: () => void) => (
    <Tooltip key={label} title={label}>
      <IconButton size="small" aria-label={label} onClick={onClick}>
        {icon}
      </IconButton>
    </Tooltip>
  );
  const commands = (row: Row) => {
    if (row.is_client)
      return button(
        t("Kill"),
        <CloseIcon fontSize="small" />,
        () => void kill(row),
      );
    if (row.status === null || row.status === undefined)
      return button(
        t("Start"),
        <PlayArrowIcon fontSize="small" />,
        () => void service("start", row),
      );
    return (
      <>
        {button(
          t("Restart"),
          <ReplayIcon fontSize="small" />,
          () => void service("restart", row),
        )}
        {button(
          t("Stop"),
          <StopIcon fontSize="small" />,
          () => void service("stop", row),
        )}
      </>
    );
  };
  const filter = (
    <TextField
      select
      size="small"
      label={t("Filter type")}
      value={types}
      sx={{ minWidth: 200 }}
      slotProps={{
        select: { multiple: true, native: true },
        inputLabel: { shrink: true },
      }}
      onChange={(event) => {
        const select = event.target as unknown as HTMLSelectElement;
        setTypes([...select.selectedOptions].map((option) => option.value));
        setReload((count) => count + 1);
      }}
    >
      <option value="server">{t("Server")}</option>
      <option value="client">{t("Client")}</option>
    </TextField>
  );
  return (
    <Stack spacing={2}>
      <Tabs value={tab} onChange={(_, next: number) => setTab(next)}>
        <Tab label={t("Sessions")} />
        <Tab label={t("Routes")} />
      </Tabs>
      {failure && <Alert severity="error">{failure}</Alert>}
      <Box hidden={tab !== 0}>
        <ModelGrid
          grid={sessions}
          select={false}
          commands={() => []}
          rowCommands={commands}
          actions={filter}
          reload={reload}
          initialPhrase={hashParam("search")}
          requestHandler={(request) =>
            types.length > 0 ? { ...request, type: types } : { ...request }
          }
          endpoints={{ search: `${API}search_sessions`, get: "" }}
        />
      </Box>
      <Box hidden={tab !== 1}>
        <ModelGrid
          grid={routes}
          select={false}
          endpoints={{ search: `${API}search_routes`, get: "" }}
        />
      </Box>
    </Stack>
  );
}
