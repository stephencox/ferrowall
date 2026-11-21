// What ping.volt and packetcapture.volt share: the settings tab, whose Start saves a new
// job (`set`) and starts it, then shows the Jobs tab; and the Jobs tab, configd's jobs
// (`search_jobs`), each with remove and (re)start or stop, searched again when shown.
import CloseIcon from "@mui/icons-material/Close";
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import StopIcon from "@mui/icons-material/Stop";
import StopCircleOutlinedIcon from "@mui/icons-material/StopCircleOutlined";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import Tooltip from "@mui/material/Tooltip";
import { useState, type ReactNode } from "react";
import { call } from "../../api";
import { useModelForm } from "../../forms/ModelForm";
import type { FormDefinition, GridColumn } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";

export const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

/** A grid column as the volt's `<th>` declares it. */
export function column(
  id: string,
  label: string,
  extra: Partial<GridColumn> = {},
): GridColumn {
  return {
    "column-id": id,
    label,
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: "false",
    ...extra,
  };
}

/** A row's command button, its label as its title. */
export function JobCommand({
  label,
  icon,
  onClick,
}: {
  label: string;
  icon: ReactNode;
  onClick: () => void;
}) {
  return (
    <Tooltip title={label}>
      <IconButton size="small" aria-label={label} onClick={onClick}>
        {icon}
      </IconButton>
    </Tooltip>
  );
}

interface Labels {
  /** The settings tab's caption: Ping, Capture. */
  tab: string;
  remove: string;
  start: string;
  stop: string;
}

export function JobsPage({
  form,
  api,
  labels,
  columns,
  extraCommands,
}: {
  form: string;
  api: string;
  labels: Labels;
  /** The columns between the status and the commands. */
  columns: GridColumn[];
  extraCommands?: (row: Row) => ReactNode;
}) {
  const t = useTranslations();
  const definition = useForm("OPNsense", "Diagnostics", form);
  const [shown, setShown] = useState(0);
  const [reload, setReload] = useState(0);
  const again = () => setReload((count) => count + 1);
  const command = (name: string, row: Row) => {
    void call("POST", `${api}${name}/${text(row.id)}`, {}).finally(again);
  };
  return (
    <Stack spacing={2}>
      <Tabs value={shown} onChange={(_, next: number) => setShown(next)}>
        <Tab label={labels.tab} />
        <Tab label={t("Jobs")} />
      </Tabs>
      {shown === 0 &&
        (definition instanceof Error ? (
          <Alert severity="error">{definition.message}</Alert>
        ) : !definition ? (
          <LinearProgress />
        ) : (
          <JobForm form={definition} api={api} onStarted={() => setShown(1)} />
        ))}
      {shown === 1 && (
        <ModelGrid
          grid={{
            edit_dialog_id: "",
            table_id: "grid-jobs",
            fields: [
              column("status", "", {
                sortable: "false",
                formatter: "status",
                width: "2em",
              }),
              column("id", t("ID"), {
                sortable: "false",
                identifier: "true",
                visible: "false",
              }),
              ...columns,
              column("commands", t("Commands"), {
                sortable: "false",
                formatter: "commands",
                width: "15em",
              }),
            ],
          }}
          select={false}
          reload={reload}
          commands={() => []}
          formatters={{
            status: (row) =>
              row.status === "running" ? (
                <CircularProgress size={14} aria-label="running" />
              ) : (
                <StopCircleOutlinedIcon fontSize="small" aria-label="stopped" />
              ),
          }}
          rowCommands={(row) => (
            <>
              <JobCommand
                label={labels.remove}
                icon={<CloseIcon fontSize="small" />}
                onClick={() => command("remove", row)}
              />
              {row.status === "stopped" && (
                <JobCommand
                  label={labels.start}
                  icon={<PlayArrowIcon fontSize="small" />}
                  onClick={() => command("start", row)}
                />
              )}
              {row.status === "running" && (
                <JobCommand
                  label={labels.stop}
                  icon={<StopIcon fontSize="small" />}
                  onClick={() => command("stop", row)}
                />
              )}
              {extraCommands?.(row)}
            </>
          )}
          endpoints={{ search: `${api}search_jobs`, get: "" }}
        />
      )}
    </Stack>
  );
}

function JobForm({
  form,
  api,
  onStarted,
}: {
  form: FormDefinition;
  api: string;
  onStarted: () => void;
}) {
  const t = useTranslations();
  const settings = useModelForm(form, `${api}get`, `${api}set`);
  const start = async () => {
    const answer = await settings.submit();
    if (answer?.result === "ok") {
      await call("POST", `${api}start/${text(answer.uuid)}`, {});
      onStarted();
    }
  };
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={3}>
        {settings.body}
        <Box>
          <Button
            variant="contained"
            disabled={settings.busy}
            onClick={() => void start()}
            endIcon={settings.busy ? <CircularProgress size={16} /> : undefined}
          >
            {t("Start")}
          </Button>
        </Box>
      </Stack>
    </Paper>
  );
}
