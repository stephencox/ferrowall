// views/OPNsense/Monit/index.volt: Services: Monit: Settings. The General form
// (`settings/get_general`; the SSL version and verify rows only with SSL on), and the
// alerts, services and tests grids with their dialogs, the volt's own columns; Apply saves
// the General form first (`settings/set`) and reconfigures only when that saved. The
// service dialog shows the rows its type uses, as the volt's ShowHideFields() does; the
// test dialog its path only for an `exec` action.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useEffect, useState } from "react";
import { call } from "../../api";
import { describe, refused } from "../../forms/describe";
import type { Shown } from "../../forms/FormBody";
import { useModelForm } from "../../forms/ModelForm";
import type { FieldValue, FormDefinition, FormGrid } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";

const API = "/api/monit/settings/";
const RECONFIGURE = "/api/monit/service/reconfigure";

/** A select's or text field's value as text. */
function text(value: FieldValue | undefined): string {
  if (Array.isArray(value)) return value.join(",");
  return typeof value === "string" ? value : "";
}

/** The volt's columns: id, label, width, formatter. */
type Column = [string, string, string?, string?];

function grid(
  t: (text: string) => string,
  id: string,
  columns: Column[],
): FormGrid {
  return {
    edit_dialog_id: "",
    table_id: id,
    fields: [
      ...columns.map(([column, label, width, formatter]) => ({
        "column-id": column,
        label: t(label),
        type: "string",
        visible: "true",
        sortable: "true",
        identifier: "false",
        width,
        formatter,
      })),
      {
        "column-id": "uuid",
        label: t("ID"),
        type: "string",
        visible: "false",
        sortable: "true",
        identifier: "true",
      },
    ],
  };
}

/** The rows ShowHideFields(), ShowHideExecField() and ShowHideGeneralFields() leave. */
const shown: Shown = (item, values) => {
  if ("children" in item) return true;
  const type = text(values["service.type"]);
  const filled = (id: string) => text(values[id]) !== "";
  const visible: Record<string, () => boolean> = {
    "service.pidfile": () =>
      type === "process" &&
      (filled("service.pidfile") || !filled("service.match")),
    "service.match": () => type === "process" && !filled("service.pidfile"),
    "service.path": () =>
      !["process", "host", "network", "system"].includes(type),
    "service.timeout": () =>
      !["process", "host", "network", "system"].includes(type),
    "service.address": () =>
      type === "host" ||
      (type === "network" &&
        (filled("service.address") || !filled("service.interface"))),
    "service.interface": () => type === "network" && !filled("service.address"),
    "service.start": () => type !== "system",
    "service.stop": () => type !== "system",
    "service.depends": () => type !== "system",
    "test.path": () => text(values["test.action"]) === "exec",
    "monit.general.sslversion": () => values["monit.general.ssl"] === true,
    "monit.general.sslverify": () => values["monit.general.ssl"] === true,
  };
  return visible[item.id]?.() ?? true;
};

const TABS = ["#general", "#alerts", "#services", "#tests"] as const;

export function MonitSettings() {
  const general = useForm("OPNsense", "Monit", "general");
  const alerts = useForm("OPNsense", "Monit", "alerts");
  const services = useForm("OPNsense", "Monit", "services");
  const tests = useForm("OPNsense", "Monit", "tests");
  const all = [general, alerts, services, tests];
  const failed = all.find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (all.some((found) => !found)) return <LinearProgress />;
  return (
    <SettingsTabs
      general={general as FormDefinition}
      alerts={alerts as FormDefinition}
      services={services as FormDefinition}
      tests={tests as FormDefinition}
    />
  );
}

function SettingsTabs({
  general,
  alerts,
  services,
  tests,
}: Record<"general" | "alerts" | "services" | "tests", FormDefinition>) {
  const t = useTranslations();
  const fromHash = () => {
    const hash = window.location.hash;
    return TABS.find((tab) => tab === hash) ?? "#general";
  };
  const [tab, setTab] = useState<string>(fromHash);
  const [applied, setApplied] = useState(0);
  const [applying, setApplying] = useState(false);
  const [warning, setWarning] = useState<string>();
  const form = useModelForm(general, `${API}get_general`, `${API}set`, shown);
  const [grids] = useState(() => ({
    alerts: grid(t, "grid-alerts", [
      ["enabled", "Enabled", "6em", "rowtoggle"],
      ["recipient", "Recipient", "12em"],
      ["noton", "Not on", "6em", "boolean"],
      ["events", "Events"],
      ["description", "Description"],
    ]),
    services: grid(t, "grid-services", [
      ["enabled", "Enabled", "6em", "rowtoggle"],
      ["name", "Name"],
      ["description", "Description"],
    ]),
    tests: grid(t, "grid-tests", [
      ["name", "Name"],
      ["condition", "Condition"],
      ["action", "Action"],
    ]),
  }));
  useEffect(() => {
    const follow = () => setTab(fromHash());
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  });
  const apply = async () => {
    setWarning(undefined);
    setApplying(true);
    try {
      if (await form.save()) {
        setWarning(refused(await call<unknown>("POST", RECONFIGURE, {})));
        setApplied((count) => count + 1);
      }
    } catch (error: unknown) {
      setWarning(describe(error));
    } finally {
      setApplying(false);
    }
  };
  const endpoints = (kind: string, toggle: boolean) => ({
    search: `${API}search_${kind}/`,
    get: `${API}get_${kind}/`,
    set: `${API}set_${kind}/`,
    add: `${API}add_${kind}/`,
    del: `${API}del_${kind}/`,
    ...(toggle ? { toggle: `${API}toggle_${kind}/` } : {}),
  });
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="monit" refresh={applied} />
      </Stack>
      <Tabs
        value={tab}
        onChange={(_, value: string) => {
          setTab(value);
          window.history.pushState(null, "", value);
        }}
      >
        <Tab value="#general" label={t("General Settings")} />
        <Tab value="#alerts" label={t("Alert Settings")} />
        <Tab value="#services" label={t("Service Settings")} />
        <Tab value="#tests" label={t("Service Tests Settings")} />
      </Tabs>
      {/* Every tab is drawn, as the volt's are: each grid searches on load. */}
      <Paper variant="outlined" sx={{ p: 2 }} hidden={tab !== "#general"}>
        {form.body}
      </Paper>
      <Box hidden={tab !== "#alerts"}>
        <ModelGrid
          grid={grids.alerts}
          dialog={alerts}
          title={`${t("Edit Alert")}  NOTE: For a detailed description see monit(1) section "ALERT MESSAGES".`}
          endpoints={endpoints("alert", true)}
        />
      </Box>
      <Box hidden={tab !== "#services"}>
        <ModelGrid
          grid={grids.services}
          dialog={services}
          title={t("Edit Service")}
          endpoints={endpoints("service", true)}
          shown={shown}
        />
      </Box>
      <Box hidden={tab !== "#tests"}>
        <ModelGrid
          grid={grids.tests}
          dialog={tests}
          title={`${t("Edit Test")}  NOTE: For a detailed description see monit(1) section "SERVICE TESTS".`}
          endpoints={endpoints("test", false)}
          shown={shown}
        />
      </Box>
      {warning && <Alert severity="warning">{warning}</Alert>}
      <Box>
        <Button
          variant="contained"
          disabled={applying || form.busy}
          onClick={() => void apply()}
          endIcon={applying ? <CircularProgress size={16} /> : null}
        >
          {t("Apply")}
        </Button>
      </Box>
    </Stack>
  );
}
