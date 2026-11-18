// views/OPNsense/Core/hasync_status.volt: the backup firewall's versions
// (`core/hasync_status/version`), a warning when its firmware differs from this one's, and
// its services, each started, restarted or stopped there, or all restarted together. A peer
// that doesn't answer with its firmware is not accessible.
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import ReplayIcon from "@mui/icons-material/Replay";
import StopIcon from "@mui/icons-material/Stop";
import Alert from "@mui/material/Alert";
import CircularProgress from "@mui/material/CircularProgress";
import IconButton from "@mui/material/IconButton";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import Tooltip from "@mui/material/Tooltip";
import Typography from "@mui/material/Typography";
import { useEffect, useState, type ReactNode } from "react";
import { call } from "../../api";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row } from "../../grid/search";
import { useTranslations } from "../../i18n";

interface Version {
  version?: string;
  _my_version?: string;
}

interface Versions {
  response?: { firmware?: Version; base?: Version; kernel?: Version };
}

/** The grid's own columns, as the view declares them. */
function servicesGrid(t: (text: string) => string): FormGrid {
  const column = (id: string, label: string) => ({
    "column-id": id,
    label,
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: "false",
  });
  return {
    edit_dialog_id: "",
    table_id: "grid_services",
    fields: [
      { ...column("uid", t("ID")), visible: "false", identifier: "true" },
      column("name", t("Service")),
      column("description", t("Description")),
      // The view leaves this heading untranslated.
      { ...column("status", "Status"), formatter: "service_status" },
    ],
  };
}

function Action({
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

export function CoreHasyncStatus() {
  const t = useTranslations();
  const [versions, setVersions] = useState<Versions | null>();
  const [reload, setReload] = useState(0);
  useEffect(() => {
    call<Versions>("GET", "/api/core/hasync_status/version").then(
      setVersions,
      () => setVersions(null),
    );
  }, []);

  if (versions === undefined)
    return <Alert severity="info">{t("Loading....")}</Alert>;
  const remote = versions?.response;
  if (!remote?.firmware)
    return (
      <Alert severity="warning">
        {t("The backup firewall is not accessible (check user credentials).")}
      </Alert>
    );

  const act = async (action: string, row: Row) => {
    try {
      await call<unknown>(
        "POST",
        `/api/core/hasync_status/${action}/${shownValue(row, "name")}/${shownValue(row, "id")}`,
        {},
      );
    } finally {
      setReload((count) => count + 1);
    }
  };
  const restartAll = async () => {
    try {
      await call<unknown>("POST", "/api/core/hasync_status/restart_all", {});
    } finally {
      setReload((count) => count + 1);
    }
  };
  const status = (row: Row) =>
    row.status ? (
      <Stack direction="row" sx={{ alignItems: "center" }}>
        <PlayArrowIcon fontSize="small" color="success" />
        <Action
          label={t("Synchronize and Restart")}
          icon={<ReplayIcon fontSize="small" />}
          onClick={() => act("restart", row)}
        />
        {!row.nocheck && (
          <Action
            label={t("Stop")}
            icon={<StopIcon fontSize="small" />}
            onClick={() => act("stop", row)}
          />
        )}
      </Stack>
    ) : (
      <Stack direction="row" sx={{ alignItems: "center" }}>
        <StopIcon fontSize="small" color="error" />
        <Action
          label={t("Start")}
          icon={<PlayArrowIcon fontSize="small" />}
          onClick={() => act("start", row)}
        />
      </Stack>
    );

  return (
    <Stack spacing={2}>
      <Paper variant="outlined">
        <Table size="small">
          <TableHead>
            <TableRow>
              <TableCell colSpan={3}>{t("Backup firewall versions")}</TableCell>
            </TableRow>
            <TableRow>
              <TableCell>{t("Firmware")}</TableCell>
              <TableCell>{t("Base")}</TableCell>
              <TableCell>{t("Kernel")}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            <TableRow>
              <TableCell>{remote.firmware.version}</TableCell>
              <TableCell>{remote.base?.version}</TableCell>
              <TableCell>{remote.kernel?.version}</TableCell>
            </TableRow>
          </TableBody>
        </Table>
      </Paper>
      {remote.firmware.version !== remote.firmware._my_version && (
        <Alert severity="warning">
          {t(
            "Remote version differs from this machines, please update first before using any of the actions below to avoid breakage.",
          )}
        </Alert>
      )}
      <ModelGrid
        grid={servicesGrid(t)}
        select={false}
        reload={reload}
        formatters={{ service_status: status }}
        endpoints={{ search: "/api/core/hasync_status/services/", get: "" }}
        actions={
          <Stack direction="row" sx={{ alignItems: "center" }}>
            <Typography variant="body2">
              {t("Synchronize and reconfigure all")}
            </Typography>
            <Action
              label={t("Synchronize and restart all services")}
              icon={<ReplayIcon fontSize="small" />}
              onClick={restartAll}
            />
          </Stack>
        }
      />
    </Stack>
  );
}
