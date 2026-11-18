// views/OPNsense/Core/service.volt: every service `core/service/search` lists, running or
// stopped, each restarted when locked, restarted or stopped when running, and started when
// not; the list again after each.
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import ReplayIcon from "@mui/icons-material/Replay";
import StopIcon from "@mui/icons-material/Stop";
import CircularProgress from "@mui/material/CircularProgress";
import IconButton from "@mui/material/IconButton";
import Tooltip from "@mui/material/Tooltip";
import { useState, type ReactNode } from "react";
import { call } from "../../api";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row } from "../../grid/search";
import { useTranslations } from "../../i18n";

function servicesGrid(t: (text: string) => string): FormGrid {
  const column = (
    id: string,
    label: string,
    sortable = true,
    visible = true,
  ) => ({
    "column-id": id,
    label,
    type: "string",
    visible: visible ? "true" : "false",
    sortable: sortable ? "true" : "false",
    identifier: "false",
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-service",
    fields: [
      { ...column("id", t("ID"), false, false), identifier: "true" },
      { ...column("running", "", false), formatter: "status" },
      column("name", t("Name")),
      column("description", t("Description")),
      column("locked", "", false, false),
      { ...column("commands", "", false), formatter: "commands" },
    ],
  };
}

function Command({
  label,
  icon,
  onClick,
}: {
  label: string;
  icon: ReactNode;
  onClick: () => Promise<void>;
}) {
  const [busy, setBusy] = useState(false);
  return (
    <Tooltip title={label}>
      <IconButton
        size="small"
        aria-label={label}
        disabled={busy}
        onClick={() => {
          setBusy(true);
          void onClick().finally(() => setBusy(false));
        }}
      >
        {busy ? <CircularProgress size={16} /> : icon}
      </IconButton>
    </Tooltip>
  );
}

export function CoreService() {
  const t = useTranslations();
  const [reload, setReload] = useState(0);
  const act = (action: string, row: Row) => async () => {
    try {
      await call<unknown>(
        "POST",
        `/api/core/service/${action}/${shownValue(row, "id")}`,
        {},
      );
    } finally {
      setReload((count) => count + 1);
    }
  };
  const restart = (row: Row) => (
    <Command
      label={t("Restart")}
      icon={<ReplayIcon fontSize="small" />}
      onClick={act("restart", row)}
    />
  );
  const commands = (row: Row) => {
    if (row.locked) return restart(row);
    if (row.running)
      return (
        <>
          {restart(row)}
          <Command
            label={t("Stop")}
            icon={<StopIcon fontSize="small" />}
            onClick={act("stop", row)}
          />
        </>
      );
    return (
      <Command
        label={t("Start")}
        icon={<PlayArrowIcon fontSize="small" />}
        onClick={act("start", row)}
      />
    );
  };
  const status = (row: Row) =>
    row.running ? (
      <Tooltip title={t("Running")}>
        <PlayArrowIcon
          fontSize="small"
          color="success"
          aria-label={t("Running")}
        />
      </Tooltip>
    ) : (
      <Tooltip title={t("Stopped")}>
        <StopIcon fontSize="small" color="error" aria-label={t("Stopped")} />
      </Tooltip>
    );
  return (
    <ModelGrid
      grid={servicesGrid(t)}
      select={false}
      reload={reload}
      formatters={{ status, commands }}
      endpoints={{ search: "/api/core/service/search", get: "" }}
    />
  );
}
