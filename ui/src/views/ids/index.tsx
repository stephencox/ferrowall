// views/OPNsense/IDS/index.volt: Services: Intrusion Detection: Administration. The policy
// advice (`check_policy_rule`) above the tabs, chosen by hash:
// - Settings: the general form (the mode's own rows, the custom detect profile's), Apply
//   saving it first, then `service/reconfigure`; a Schedule link to the update cron job;
// - Download: the installable rulesets (each edited or toggled by filename), the rulesets'
//   properties with Save, and "Download & Update Rules";
// - Rules: the installed rules, filtered by action, status and metadata (each property's
//   values joined by commas), each rule's details from `get_rule_info` with its metadata
//   rows, Alert and Drop for the selected rules, Apply reloading them;
// - User defined: their grid and dialog, Apply reloading the rules;
// - Alerts: a log chosen (a rotated one by its sequence), deleted, searched; each alert's
//   info with its rule's configured action, changed through `set_rule`.
// Like the volt, each tab asks for its data once it is shown; the settings form at once.
import DeleteIcon from "@mui/icons-material/Delete";
import RefreshIcon from "@mui/icons-material/Refresh";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControlLabel from "@mui/material/FormControlLabel";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import Tabs from "@mui/material/Tabs";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { call } from "../../api";
import { ActionBar } from "../../forms/ActionBar";
import { describe, refused } from "../../forms/describe";
import type { FieldRenderer, Shown } from "../../forms/FormBody";
import { useModelForm } from "../../forms/ModelForm";
import type { FormDefinition, FormGrid } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row, type SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";
import { keyer } from "../../unique";
import { ServiceControl } from "../../service/ServiceControl";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
} from "../../table/stack";

const S = "/api/ids/settings/";
const V = "/api/ids/service/";

const TABS = [
  "#settings",
  "#download_settings",
  "#rules",
  "#userrules",
  "#alerts",
] as const;

type Column = [string, string, string?];

/** A grid of the volt's own columns: id, label, formatter; `identifier` names the key. */
function grid(
  t: (text: string) => string,
  id: string,
  columns: Column[],
  identifier: string,
  hidden: string[] = [],
  sortable = true,
): FormGrid {
  return {
    edit_dialog_id: "",
    table_id: id,
    fields: columns.map(([column, label, formatter]) => ({
      "column-id": column,
      label: t(label),
      type: "string",
      visible: hidden.includes(column) ? "false" : "true",
      sortable:
        sortable && !["enabled", "edit", "info", "commands"].includes(column)
          ? "true"
          : "false",
      identifier: column === identifier ? "true" : "false",
      formatter,
    })),
  };
}

/** The settings form's rows by its mode and detect profile (the volt's `ids_mode_*` and
 * `detect_custom` classes). */
const settingsShown: Shown = (item, values) => {
  if ("children" in item) return true;
  const style = String(item.style || "").split(/\s+/);
  const mode = values["ids.general.mode"];
  const modeText = Array.isArray(mode) ? (mode[0] ?? "") : String(mode ?? "");
  if (style.includes("ids_mode") && !style.includes(`ids_mode_${modeText}`))
    return false;
  if (style.includes("detect_custom")) {
    const profile = values["ids.general.detect.Profile"];
    const chosen = Array.isArray(profile)
      ? (profile[0] ?? "")
      : String(profile ?? "");
    return chosen === "custom";
  }
  return true;
};

/** An answer's value as text: a scalar as itself, anything else as JSON. */
function text(value: unknown): string {
  if (value === undefined || value === null) return "";
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean")
    return String(value);
  return JSON.stringify(value);
}

/** The policy advice's text with its link, as the controller writes it. */
function advice(message: string): ReactNode {
  const found = /^(.*)<a href='([^']+)'>(.*)<\/a>(.*)$/s.exec(message);
  if (!found) return message;
  return (
    <>
      {found[1]}
      <Link href={found[2]}>{found[3]}</Link>
      {found[4]}
    </>
  );
}

export function Ids() {
  const general = useForm("OPNsense", "IDS", "generalSettings");
  const rule = useForm("OPNsense", "IDS", "dialogRule");
  const ruleset = useForm("OPNsense", "IDS", "dialogRuleset");
  const userDefined = useForm("OPNsense", "IDS", "dialogUserDefined");
  const all = [general, rule, ruleset, userDefined];
  const failed = all.find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (all.some((found) => !found)) return <LinearProgress />;
  return (
    <IdsTabs
      general={general as FormDefinition}
      rule={rule as FormDefinition}
      ruleset={ruleset as FormDefinition}
      userDefined={userDefined as FormDefinition}
    />
  );
}

function IdsTabs({
  general,
  rule,
  ruleset,
  userDefined,
}: Record<"general" | "rule" | "ruleset" | "userDefined", FormDefinition>) {
  const t = useTranslations();
  const fromHash = () =>
    TABS.find((tab) => tab === window.location.hash) ?? "#settings";
  const [tab, setTab] = useState<string>(fromHash);
  const [applied, setApplied] = useState(0);
  const [warning, setWarning] = useState<string>();
  const [schedule, setSchedule] = useState<string>();
  const [interfaces, setInterfaces] = useState<Record<string, string>>({});
  useEffect(() => {
    call<{ status?: string; message?: string }>(
      "GET",
      `${S}check_policy_rule`,
    ).then(
      (answer) =>
        setWarning(answer.status === "warning" ? answer.message : undefined),
      () => undefined,
    );
    call<{
      ids?: {
        general?: { UpdateCron?: Record<string, { selected?: unknown }> };
      };
    }>("GET", `${S}get`).then(
      (answer) => {
        const jobs = answer.ids?.general?.UpdateCron ?? {};
        const found = Object.entries(jobs).find(
          ([, job]) => String(job.selected) === "1",
        );
        setSchedule(found?.[0]);
      },
      () => undefined,
    );
    call<Record<string, string>>(
      "GET",
      "/api/diagnostics/interface/get_interface_names",
    ).then(setInterfaces, () => undefined);
  }, []);
  useEffect(() => {
    const follow = () => setTab(fromHash());
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  });
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="ids" refresh={applied} />
      </Stack>
      {warning && <Alert severity="warning">{advice(warning)}</Alert>}
      <Tabs
        value={tab}
        variant="scrollable"
        onChange={(_, value: string) => {
          setTab(value);
          window.history.pushState(null, "", value);
        }}
      >
        <Tab value="#settings" label={t("Settings")} />
        <Tab value="#download_settings" label={t("Download")} />
        <Tab value="#rules" label={t("Rules")} />
        <Tab value="#userrules" label={t("User defined")} />
        <Tab value="#alerts" label={t("Alerts")} />
        {schedule && (
          <Tab
            value="schedule"
            label={t("Schedule")}
            component="a"
            href={`/ui/cron/item/open/${schedule}`}
          />
        )}
      </Tabs>
      <Box hidden={tab !== "#settings"}>
        <Settings
          form={general}
          onApplied={() => setApplied((count) => count + 1)}
        />
      </Box>
      {tab === "#download_settings" && <Download dialog={ruleset} />}
      {tab === "#rules" && <Rules dialog={rule} />}
      {tab === "#userrules" && <UserRules dialog={userDefined} />}
      {tab === "#alerts" && <Alerts interfaces={interfaces} />}
    </Stack>
  );
}

function Settings({
  form: definition,
  onApplied,
}: {
  form: FormDefinition;
  onApplied: () => void;
}) {
  const t = useTranslations();
  const form = useModelForm(definition, `${S}get`, `${S}set`, settingsShown);
  const [busy, setBusy] = useState(false);
  const [warning, setWarning] = useState<string>();
  const apply = async () => {
    setWarning(undefined);
    setBusy(true);
    try {
      if (await form.save()) {
        setWarning(refused(await call<unknown>("POST", `${V}reconfigure`, {})));
        onApplied();
      }
    } catch (error: unknown) {
      setWarning(describe(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={2}>
        {form.body}
        {warning && <Alert severity="warning">{warning}</Alert>}
        <Box>
          <Button
            variant="contained"
            disabled={busy || form.busy}
            onClick={() => void apply()}
            endIcon={busy ? <CircularProgress size={16} /> : null}
          >
            {t("Apply")}
          </Button>
        </Box>
      </Stack>
    </Paper>
  );
}

/** A button posting to `endpoint` (SimpleActionButton): its answer's refusal shown. */
function ActionButton({
  endpoint,
  label,
  onDone,
}: {
  endpoint: string;
  label: string;
  onDone?: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [warning, setWarning] = useState<string>();
  return (
    <Stack spacing={1}>
      <Box>
        <Button
          variant="contained"
          disabled={busy}
          endIcon={busy ? <CircularProgress size={16} /> : null}
          onClick={() => {
            setBusy(true);
            setWarning(undefined);
            call<unknown>("POST", endpoint, {})
              .then(
                (answer) => setWarning(refused(answer)),
                (error: unknown) => setWarning(describe(error)),
              )
              .finally(() => {
                setBusy(false);
                onDone?.();
              });
          }}
        >
          {label}
        </Button>
      </Box>
      {warning && <Alert severity="warning">{warning}</Alert>}
    </Stack>
  );
}

function Download({ dialog }: { dialog: FormDefinition }) {
  const t = useTranslations();
  const [reload, setReload] = useState(0);
  const [properties, setProperties] = useState<Record<string, string>>();
  const [saved, setSaved] = useState(false);
  const rulesets = useMemo(
    () =>
      grid(
        t,
        "grid-rule-files",
        [
          ["filename", "Filename"],
          ["description", "Description"],
          ["modified_local", "Last updated", "rulets"],
          ["enabled", "Enabled", "boolean"],
          ["edit", "Edit", "editor"],
        ],
        "filename",
        ["filename"],
        false,
      ),
    [t],
  );
  const formatters = useMemo(
    () => ({
      rulets: (row: Row) =>
        row.modified_local === null || row.modified_local === undefined
          ? t("not installed")
          : shownValue(row, "modified_local"),
      editor: () => null,
    }),
    [t],
  );
  useEffect(() => {
    call<{ properties?: Record<string, string> }>(
      "GET",
      `${S}get_rulesetproperties`,
    ).then(
      (answer) => setProperties(answer.properties ?? {}),
      () => setProperties({}),
    );
  }, []);
  const entries = Object.entries(properties ?? {});
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={2}>
        <Typography component="b" sx={{ fontWeight: 700 }}>
          {t("Rulesets")}
        </Typography>
        <ModelGrid
          grid={rulesets}
          dialog={dialog}
          title={t("Ruleset details")}
          datakey="filename"
          editColumn="edit"
          formatters={formatters}
          reload={reload}
          rowCounts={[-1]}
          endpoints={{
            search: `${S}list_rulesets`,
            get: `${S}get_ruleset/`,
            set: `${S}set_ruleset/`,
            toggle: `${S}toggle_ruleset/`,
          }}
          onSaved={() => setSaved(true)}
        />
        {entries.length > 0 && (
          <Box>
            <Typography component="b" sx={{ fontWeight: 700 }}>
              {t("Settings")}
            </Typography>
            <Table sx={STACKED_TABLE} size="small">
              <TableBody sx={STACKED_BODY}>
                {entries.map(([key, value]) => (
                  <TableRow key={key} sx={STACKED_ROW}>
                    <TableCell sx={stackedLabel()}>{key}</TableCell>
                    <TableCell sx={STACKED_CELL}>
                      <TextField
                        size="small"
                        value={value}
                        slotProps={{ htmlInput: { "aria-label": key } }}
                        onChange={(event) =>
                          setProperties({
                            ...properties,
                            [key]: event.target.value,
                          })
                        }
                      />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </Box>
        )}
        {saved && (
          <Alert severity="info">
            {t(
              'Please use "Download & Update Rules" to fetch your initial ruleset, automatic updating can be scheduled after the first download.',
            )}
          </Alert>
        )}
        {entries.length > 0 && (
          <ActionBar>
            <Button
              variant="contained"
              onClick={() =>
                void call<unknown>("POST", `${S}set_rulesetproperties`, {
                  properties,
                }).then(
                  () => setSaved(true),
                  () => undefined,
                )
              }
            >
              <b>{t("Save")}</b>
            </Button>
          </ActionBar>
        )}
        <ActionButton
          endpoint={`${V}update_rules`}
          label={t("Download & Update Rules")}
          onDone={() => setReload((count) => count + 1)}
        />
      </Stack>
    </Paper>
  );
}

/** The fields a rule's details show beside the form's own (the volt's
 * onBeforeRenderDialog): every other value of `get_rule_info`, by its name. */
const ruleMetadata: FieldRenderer = ({ model }) => {
  const data = (model.data ?? {}) as Record<string, unknown>;
  const fixed = [
    "sid",
    "rev",
    "action",
    "action_default",
    "enabled",
    "enabled_default",
    "msg",
    "reference",
  ];
  const rows = Object.entries(data).filter(
    ([key, value]) => !fixed.includes(key) && value !== null,
  );
  return (
    <Table sx={STACKED_TABLE} size="small">
      <TableBody sx={STACKED_BODY}>
        {rows.map(([key, value]) => (
          <TableRow key={key} sx={STACKED_ROW}>
            <TableCell sx={stackedLabel()}>{key}</TableCell>
            <TableCell sx={STACKED_CELL}>
              {key === "reference_html" ? (
                <References html={String(value)} />
              ) : (
                <Lines text={String(value)} />
              )}
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
};

/** A value's lines, each on its own line (keyed by its text). */
function Lines({ text }: { text: string }) {
  const lineKey = keyer();
  return text.split("\n").map((line) => (
    <Box key={lineKey(line)} component="span" sx={{ display: "block" }}>
      {line}
    </Box>
  ));
}

/** `reference_html`'s links (the controller's `<small><a href=…>`), rebuilt as links. */
function References({ html }: { html: string }) {
  const links = [...html.matchAll(/<a href="([^"]*)"[^>]*>([^<]*)<\/a>/g)];
  const linkKey = keyer();
  return (
    <>
      {links.map((found) => (
        <Box key={linkKey(`${found[1]} ${found[2]}`)}>
          <Link href={found[1]} target="_blank" rel="noopener noreferrer">
            <small>{found[2]}</small>
          </Link>
        </Box>
      ))}
    </>
  );
}

interface MetadataGroup {
  property: string;
  values: string[];
}

/** A metadata filter's choice: its group and value. */
const choiceKey = (group: string, value: string) => `${group}\u0000${value}`;

function Rules({ dialog }: { dialog: FormDefinition }) {
  const t = useTranslations();
  const [groups, setGroups] = useState<MetadataGroup[]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  const [selected, setSelected] = useState<string[]>([]);
  const [reload, setReload] = useState(0);
  // The template row's label is the volt's placeholder: its rows carry their own names.
  const ruleDialog = useMemo<FormDefinition>(
    () => ({
      ...dialog,
      sections: dialog.sections.map((section) => ({
        ...section,
        children: section.children.map((field) =>
          field.id === "__template__" ? { ...field, label: "" } : field,
        ),
      })),
    }),
    [dialog],
  );
  const renderers = useMemo(() => ({ __template__: ruleMetadata }), []);
  useEffect(() => {
    call<Record<string, string[]>>("GET", `${S}list_rule_metadata`).then(
      (data) => {
        const merged: Record<string, string[]> = {
          action: ["drop", "alert"],
          status: ["enabled", "disabled"],
          ...(Array.isArray(data) ? {} : data),
        };
        setGroups(
          Object.entries(merged).map(([property, values]) => ({
            property,
            values,
          })),
        );
      },
      () => undefined,
    );
  }, []);
  const requestHandler = useCallback(
    (request: SearchRequest): Record<string, unknown> => {
      const added: Record<string, string> = {};
      for (const group of groups)
        for (const value of group.values)
          if (chosen.includes(choiceKey(group.property, value)))
            added[group.property] =
              added[group.property] === undefined
                ? value
                : `${added[group.property]},${value}`;
      return { ...request, ...added };
    },
    [groups, chosen],
  );
  const rules = useMemo(
    () =>
      grid(
        t,
        "grid-installedrules",
        [
          ["sid", "sid"],
          ["action", "Action"],
          ["source", "Source"],
          ["classtype", "ClassType"],
          ["msg", "Message"],
          ["enabled", "Info / Enabled", "rowtoggle"],
        ],
        "sid",
      ),
    [t],
  );
  const toggleSelected = async (action: "alert" | "drop") => {
    await call<unknown>(
      "POST",
      `${S}toggle_rule/${selected.join(",")}/${action}`,
      {},
    );
    setReload((count) => count + 1);
  };
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={2}>
        <TextField
          select
          size="small"
          label={t("Filters")}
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
          }}
        >
          {groups.map((group) => (
            <optgroup key={group.property} label={group.property}>
              {group.values.map((value) => (
                <option key={value} value={choiceKey(group.property, value)}>
                  {value.substring(0, 50)}
                </option>
              ))}
            </optgroup>
          ))}
        </TextField>
        <ModelGrid
          grid={rules}
          dialog={ruleDialog}
          title={t("Rule details")}
          datakey="sid"
          editColumn="enabled"
          renderers={renderers}
          reload={reload}
          requestHandler={requestHandler}
          onSelect={setSelected}
          endpoints={{
            search: `${S}searchinstalledrules`,
            get: `${S}get_rule_info/`,
            set: `${S}set_rule/`,
            toggle: `${S}toggle_rule/`,
          }}
          actions={
            <>
              <Button
                size="small"
                title={t("Alert selected")}
                onClick={() => void toggleSelected("alert")}
              >
                {t("Alert")}
              </Button>
              <Button
                size="small"
                title={t("Drop selected")}
                onClick={() => void toggleSelected("drop")}
              >
                {t("Drop")}
              </Button>
            </>
          }
        />
        <ActionButton endpoint={`${V}reload_rules`} label={t("Apply")} />
      </Stack>
    </Paper>
  );
}

function UserRules({ dialog }: { dialog: FormDefinition }) {
  const t = useTranslations();
  const rules = useMemo(
    () =>
      grid(
        t,
        "grid-userrules",
        [
          ["enabled", "Enabled", "rowtoggle"],
          ["action", "Action"],
          ["description", "Description"],
          ["uuid", "ID"],
        ],
        "uuid",
        ["uuid"],
      ),
    [t],
  );
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={2}>
        <ModelGrid
          grid={rules}
          dialog={dialog}
          title={t("Rule details")}
          endpoints={{
            search: `${S}search_user_rule`,
            get: `${S}get_user_rule/`,
            set: `${S}set_user_rule/`,
            add: `${S}add_user_rule/`,
            del: `${S}del_user_rule/`,
            toggle: `${S}toggle_user_rule/`,
          }}
        />
        <ActionButton endpoint={`${V}reload_rules`} label={t("Apply")} />
      </Stack>
    </Paper>
  );
}

interface AlertLog {
  filename: string;
  modified: string;
  sequence: number | null;
}

interface RuleInfo {
  enabled?: unknown;
  action?: Record<string, { value: string; selected: number }>;
}

/** The alert's fields the info dialog lists, in the volt's order. */
const ALERT_FIELDS: [string, string][] = [
  ["timestamp", "Timestamp"],
  ["alert", "Alert"],
  ["alert_sid", "Alert sid"],
  ["proto", "Protocol"],
  ["src_ip", "Source IP"],
  ["dest_ip", "Destination IP"],
  ["src_port", "Source port"],
  ["dest_port", "Destination port"],
  ["in_iface", "Interface"],
  ["http.hostname", "http hostname"],
  ["http.url", "http url"],
  ["http.http_user_agent", "http user_agent"],
  ["http.http_content_type", "http content_type"],
  ["tls.subject", "tls subject"],
  ["tls.issuerdn", "tls issuer"],
  ["tls.session_resumed", "tls session resumed"],
  ["tls.fingerprint", "tls fingerprint"],
  ["tls.serial", "tls serial"],
  ["tls.version", "tls version"],
  ["tls.notbefore", "tls notbefore"],
  ["tls.notafter", "tls notafter"],
];

function Alerts({ interfaces }: { interfaces: Record<string, string> }) {
  const t = useTranslations();
  const [logs, setLogs] = useState<AlertLog[]>([]);
  const [log, setLog] = useState("none");
  const [phrase, setPhrase] = useState("");
  const [query, setQuery] = useState("");
  const [reload, setReload] = useState(0);
  const [removing, setRemoving] = useState(false);
  const [info, setInfo] = useState<{
    alert: Record<string, unknown>;
    rule: RuleInfo;
  }>();
  const loadLogs = useCallback(() => {
    call<AlertLog[]>("GET", `${V}get_alert_logs`).then(
      (found) => setLogs(Array.isArray(found) ? found : []),
      () => setLogs([]),
    );
  }, []);
  useEffect(loadLogs, [loadLogs]);
  const interfaceName = useCallback(
    (value: unknown) => {
      if (typeof value !== "string" || !value) return "";
      const trimmed = value.trim().replace("^", "");
      return interfaces[trimmed] ?? trimmed;
    },
    [interfaces],
  );
  const requestHandler = useCallback(
    (request: SearchRequest): Record<string, unknown> => ({
      ...request,
      ...(log !== "none" ? { fileid: log } : {}),
      searchPhrase: query,
    }),
    [log, query],
  );
  const alerts = useMemo(
    () =>
      grid(
        t,
        "grid-alerts",
        [
          ["timestamp", "Timestamp"],
          ["alert_sid", "SID"],
          ["alert_action", "Action"],
          ["in_iface", "Interface", "interface"],
          ["src_ip", "Source"],
          ["src_port", "Port"],
          ["dest_ip", "Destination"],
          ["dest_port", "Port"],
          ["alert", "Alert"],
          ["info", "Info", "info"],
        ],
        "filepos",
        [],
        false,
      ),
    [t],
  );
  const open = useCallback(async (row: Row) => {
    const alert = await call<Record<string, unknown>>(
      "GET",
      `${V}get_alert_info/${shownValue(row, "filepos")}/${shownValue(row, "fileid")}`,
    );
    const rule = await call<RuleInfo>(
      "GET",
      `${S}get_rule_info/${text(alert.alert_sid)}`,
    );
    setInfo({ alert, rule });
  }, []);
  const formatters = useMemo(
    () => ({
      interface: (row: Row) => interfaceName(row.in_iface),
      info: (row: Row) => (
        <Button
          size="small"
          aria-label={t("View")}
          title={t("View")}
          onClick={() => void open(row)}
        >
          {t("View")}
        </Button>
      ),
    }),
    [t, interfaceName, open],
  );
  const current = logs.find(
    (entry) => String(entry.sequence ?? "none") === log,
  );
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={2}>
        <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
          <TextField
            select
            size="small"
            sx={{ width: 200 }}
            value={log}
            slotProps={{
              select: { native: true },
              htmlInput: { "aria-label": "Alert log" },
            }}
            onChange={(event) => {
              setLog(event.target.value);
              setReload((count) => count + 1);
            }}
          >
            {logs.map((entry) => (
              <option
                key={entry.filename}
                value={String(entry.sequence ?? "none")}
              >
                {entry.modified}
              </option>
            ))}
          </TextField>
          <IconButton
            title={t("Delete Alert Log")}
            aria-label={t("Delete Alert Log")}
            onClick={() => setRemoving(true)}
          >
            <DeleteIcon />
          </IconButton>
          <TextField
            size="small"
            placeholder={t("Search")}
            value={phrase}
            onChange={(event) => setPhrase(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                setQuery(phrase);
                setReload((count) => count + 1);
              }
            }}
          />
          <IconButton
            title={t("Query")}
            aria-label={t("Query")}
            onClick={() => {
              setQuery(phrase);
              setReload((count) => count + 1);
            }}
          >
            <RefreshIcon />
          </IconButton>
        </Stack>
        <ModelGrid
          grid={alerts}
          select={false}
          formatters={formatters}
          reload={reload}
          requestHandler={requestHandler}
          rowCounts={[50, 100, 200, 500, 1000, 5000, 10000]}
          endpoints={{ search: `${V}query_alerts`, get: `${V}get_alert_info/` }}
        />
      </Stack>
      <Dialog open={removing} onClose={() => setRemoving(false)}>
        <DialogTitle>
          {t("Remove log file:")} {current?.modified}
        </DialogTitle>
        <DialogContent>
          {t(
            "Removing this file will cleanup disk space, but cannot be undone.",
          )}
        </DialogContent>
        <DialogActions>
          <Button
            variant="contained"
            onClick={() => {
              setRemoving(false);
              void call<unknown>("POST", `${V}drop_alert_log/`, {
                filename: current?.filename,
              }).finally(() => {
                setLog("none");
                loadLogs();
                setReload((count) => count + 1);
              });
            }}
          >
            {t("Yes")}
          </Button>
          <Button onClick={() => setRemoving(false)}>{t("Close")}</Button>
        </DialogActions>
      </Dialog>
      {info && (
        <AlertInfo
          alert={info.alert}
          rule={info.rule}
          interfaceName={interfaceName}
          onClose={() => setInfo(undefined)}
        />
      )}
    </Paper>
  );
}

function AlertInfo({
  alert,
  rule,
  interfaceName,
  onClose,
}: {
  alert: Record<string, unknown>;
  rule: RuleInfo;
  interfaceName: (value: unknown) => string;
  onClose: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const selected = Object.entries(rule.action ?? {}).find(
    ([, option]) => String(option.selected) === "1",
  );
  const [action, setAction] = useState(selected?.[0] ?? "");
  // The volt's `rule_data.enabled == '1'`: the number 1 too.
  const [enabled, setEnabled] = useState(text(rule.enabled) === "1");
  const [changed, setChanged] = useState(false);
  const save = (nextAction: string, nextEnabled: boolean) => {
    void call<unknown>("POST", `${S}set_rule/${text(alert.alert_sid)}`, {
      action: nextAction,
      enabled: nextEnabled ? 1 : 0,
    }).then(
      () => setChanged(true),
      () => undefined,
    );
  };
  const fieldAt = (path: string): unknown => {
    let node: unknown = alert;
    for (const part of path.split(".")) {
      if (node === undefined || node === null || typeof node !== "object")
        return undefined;
      node = (node as Record<string, unknown>)[part];
    }
    return node;
  };
  const payload = alert.payload_printable;
  return (
    <Dialog
      fullScreen={phone}
      open
      maxWidth="lg"
      fullWidth
      onClose={onClose}
      aria-labelledby="ids-alert-info"
    >
      <DialogTitle id="ids-alert-info">{t("Alert info")}</DialogTitle>
      <DialogContent>
        <Table sx={STACKED_TABLE} size="small">
          <TableBody sx={STACKED_BODY}>
            {ALERT_FIELDS.map(([path, label]) => {
              const value = fieldAt(path);
              if (value === undefined || value === null) return null;
              return (
                <TableRow key={path} sx={STACKED_ROW}>
                  <TableCell sx={stackedLabel("150px")}>{t(label)}</TableCell>
                  <TableCell sx={STACKED_CELL}>
                    {path === "in_iface" ? interfaceName(value) : text(value)}
                  </TableCell>
                </TableRow>
              );
            })}
            {rule.action !== undefined && (
              <TableRow sx={STACKED_ROW}>
                <TableCell sx={stackedLabel("150px")}>
                  {t("Configured action")}
                </TableCell>
                <TableCell sx={STACKED_CELL}>
                  <FormControlLabel
                    label={<strong>{t("Enabled")}</strong>}
                    control={
                      <Checkbox
                        checked={enabled}
                        onChange={(event) => {
                          setEnabled(event.target.checked);
                          save(action, event.target.checked);
                        }}
                      />
                    }
                  />
                  <TextField
                    select
                    size="small"
                    value={action}
                    slotProps={{
                      select: { native: true },
                      htmlInput: { "aria-label": t("Configured action") },
                    }}
                    onChange={(event) => {
                      setAction(event.target.value);
                      save(event.target.value, enabled);
                    }}
                  >
                    {Object.entries(rule.action).map(([key, option]) => (
                      <option key={key} value={key}>
                        {option.value}
                      </option>
                    ))}
                  </TextField>
                  {changed && (
                    <Typography
                      variant="body2"
                      component="small"
                      sx={{ display: "block" }}
                    >
                      {t("Changes will be active after apply (rules tab)")}
                    </Typography>
                  )}
                </TableCell>
              </TableRow>
            )}
            {payload !== undefined && payload !== null && (
              <>
                <TableRow sx={STACKED_ROW}>
                  <TableCell sx={STACKED_CELL} colSpan={2}>
                    <strong>{t("Payload")}</strong>
                  </TableCell>
                </TableRow>
                <TableRow sx={STACKED_ROW}>
                  <TableCell sx={STACKED_CELL} colSpan={2}>
                    <pre>
                      <code>{text(payload)}</code>
                    </pre>
                  </TableCell>
                </TableRow>
              </>
            )}
          </TableBody>
        </Table>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t("Close")}</Button>
      </DialogActions>
    </Dialog>
  );
}
