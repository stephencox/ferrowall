// views/OPNsense/Syslog/index.volt: the Local tab's settings form, the Remote tab's
// destinations grid, and the Statistics tab's counters (`syslog/service/stats`, searched,
// never edited, fetched at load and again each time the tab is shown). Apply (base_apply_button.volt)
// saves the local form first and reconfigures only when that worked, then signals the
// service widget; it is hidden on the Statistics tab (data-exclude-scope). Reset Log Files
// asks before `syslog/service/reset`.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useId, useState, type ReactNode } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import type { Shown } from "../../forms/FormBody";
import { useModelForm } from "../../forms/ModelForm";
import type { FormDefinition, FormGrid } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";

const TABS = ["tab_local", "tab_remote", "tab_statistics"];

/** The statistics table's own columns, as the view declares them. */
function statisticsGrid(t: (text: string) => string): FormGrid {
  const column = (id: string, type = "string") => ({
    "column-id": id,
    label: t(id),
    type,
    visible: "true",
    sortable: "true",
    identifier: "false",
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-statistics",
    fields: [
      { ...column("#"), visible: "false", identifier: "true" },
      column("SourceName"),
      column("SourceId"),
      column("SourceInstance"),
      column("State"),
      column("Type"),
      column("Number", "numeric"),
      column("Description"),
    ],
  };
}

/** The change handler on `destination.transport`: a `transport_type` field shows only
 * when its style names the chosen transport. */
const byTransport: Shown = (field, values) => {
  const classes = typeof field.style === "string" ? field.style.split(" ") : [];
  if (!classes.includes("transport_type")) return true;
  const transport = values["destination.transport"];
  const chosen = Array.isArray(transport) ? transport[0] : transport;
  return classes.includes(`transport_type_${String(chosen)}`);
};

function Local({
  form,
  onApplied,
  hidden,
  extra,
}: {
  form: FormDefinition;
  onApplied: () => void;
  hidden: { local: boolean; bar: boolean };
  extra: ReactNode;
}) {
  const t = useTranslations();
  const local = useModelForm(
    form,
    "/api/syslog/settings/get",
    "/api/syslog/settings/set",
  );
  const [applying, setApplying] = useState(false);
  const [failure, setFailure] = useState<string>();
  const apply = async () => {
    setApplying(true);
    setFailure(undefined);
    try {
      if (!(await local.save())) return;
      const answer = await call<{ status?: string; status_msg?: string }>(
        "POST",
        "/api/syslog/service/reconfigure",
        {},
      );
      const status = String(answer.status ?? "")
        .toLowerCase()
        .trim();
      if (status !== "" && status !== "ok")
        setFailure(answer.status_msg ?? answer.status);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setApplying(false);
      onApplied();
    }
  };
  return (
    <>
      <Paper variant="outlined" sx={{ p: 2 }} hidden={hidden.local}>
        <Stack spacing={3}>{local.body}</Stack>
      </Paper>
      {extra}
      {!hidden.bar && (
        <Stack spacing={1}>
          {failure && (
            <Alert severity="warning" title={t("Error reconfiguring service.")}>
              {failure}
            </Alert>
          )}
          <Stack direction="row" spacing={1}>
            <Button
              variant="contained"
              disabled={applying || local.busy}
              onClick={() => void apply()}
              endIcon={applying ? <CircularProgress size={16} /> : null}
            >
              {t("Apply")}
            </Button>
            <ResetLogs />
          </Stack>
        </Stack>
      )}
    </>
  );
}

function ResetLogs() {
  const t = useTranslations();
  const titleId = useId();
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();
  const reset = async () => {
    setAsking(false);
    setBusy(true);
    setFailure(undefined);
    try {
      const answer = await call<{ status?: string }>(
        "POST",
        "/api/syslog/service/reset",
        {},
      );
      if (answer.status !== "ok") setFailure(answer.status ?? "");
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Button
        variant="contained"
        disabled={busy}
        onClick={() => setAsking(true)}
        endIcon={busy ? <CircularProgress size={16} /> : null}
      >
        {t("Reset Log Files")}
      </Button>
      {failure !== undefined && (
        <Alert severity="warning" onClose={() => setFailure(undefined)}>
          {t("Error resetting Syslog")}: {failure}
        </Alert>
      )}
      <Dialog open={asking} aria-labelledby={titleId}>
        <DialogTitle id={titleId}>{t("Syslog")}</DialogTitle>
        <DialogContent>
          {t(
            "Do you really want to reset the log files? This will erase all local log data.",
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAsking(false)}>{t("No")}</Button>
          <Button
            color="error"
            variant="contained"
            onClick={() => void reset()}
          >
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}

export function SyslogIndex({ tab }: { tab: string }) {
  const t = useTranslations();
  // getUrlHash(): a hash naming a tab before its `&` opens on that tab.
  const named = TABS.indexOf(tab.split("&")[0] ?? "");
  const [shown, setShown] = useState(named === -1 ? 0 : named);
  const [applied, setApplied] = useState(0);
  // The grid is built at load and reloaded each time its tab is shown.
  const [statistics, setStatistics] = useState(0);
  const local = useForm("OPNsense", "Syslog", "local");
  const dialog = useForm("OPNsense", "Syslog", "dialogDestination");
  const grid = useFormGrid(
    "OPNsense",
    "Syslog",
    "dialogDestination",
    "dialogDestination",
  );
  const failed = [local, dialog, grid].find((found) => found instanceof Error);
  const ready =
    local && dialog && grid && !failed
      ? {
          local: local as FormDefinition,
          dialog: dialog as FormDefinition,
          grid: grid as FormGrid,
        }
      : undefined;
  const remote = ready && (
    <Box hidden={shown !== 1}>
      <ModelGrid
        grid={ready.grid}
        dialog={ready.dialog}
        title={t("Edit destination")}
        shown={byTransport}
        endpoints={{
          search: "/api/syslog/settings/search_destinations",
          get: "/api/syslog/settings/get_destination/",
          set: "/api/syslog/settings/set_destination/",
          add: "/api/syslog/settings/add_destination/",
          del: "/api/syslog/settings/del_destination/",
          toggle: "/api/syslog/settings/toggle_destination/",
        }}
      />
    </Box>
  );
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="syslog" refresh={applied} />
      </Stack>
      <Tabs
        value={shown}
        onChange={(_, next: number) => {
          setShown(next);
          if (next === 2) setStatistics((count) => count + 1);
        }}
      >
        <Tab label={t("Local")} />
        <Tab label={t("Remote")} />
        <Tab label={t("Statistics")} />
      </Tabs>
      {failed instanceof Error && (
        <Alert severity="error">{failed.message}</Alert>
      )}
      {!ready ? (
        !failed && <LinearProgress />
      ) : (
        <Local
          form={ready.local}
          onApplied={() => setApplied((count) => count + 1)}
          hidden={{ local: shown !== 0, bar: shown === 2 }}
          extra={
            <>
              {remote}
              <Box hidden={shown !== 2}>
                <ModelGrid
                  key={statistics}
                  grid={statisticsGrid(t)}
                  endpoints={{ search: "/api/syslog/service/stats/", get: "" }}
                />
              </Box>
            </>
          }
        />
      )}
    </Stack>
  );
}
