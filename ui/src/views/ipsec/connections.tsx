// views/OPNsense/IPsec/connections.volt: VPN: IPsec: Connections. The connections grid, its
// editor in a tab of its own ("Connections: <description>", dialogConnection) with the
// local and remote authentication and children grids under it once the connection exists
// (`connection_exists`), each filtered and preselected by `connection`; the pools tab; the
// Enable IPsec switch (`is_enabled`, `toggle`); Apply (`ipsec/service/reconfigure`), which
// closes the editor and refreshes the service widget.
import ContentCopyIcon from "@mui/icons-material/ContentCopy";
import EditIcon from "@mui/icons-material/Edit";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Chip from "@mui/material/Chip";
import FormControlLabel from "@mui/material/FormControlLabel";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import Typography from "@mui/material/Typography";
import { useCallback, useEffect, useState } from "react";
import { call } from "../../api";
import { ActionBar } from "../../forms/ActionBar";
import { describe } from "../../forms/describe";
import { Field } from "../../forms/Field";
import type { FieldRenderer, Shown } from "../../forms/FormBody";
import { useModelForm } from "../../forms/ModelForm";
import type { FormDefinition, FormGrid } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { useRequest } from "../../request";
import { ServiceControl } from "../../service/ServiceControl";
import { chosen } from "../trust/shared";
import { gridOf as columnsOf, text, type Column } from "./grid";

const API = "/api/ipsec/connections/";

/** A grid of the volt's own columns, the uuid its identifier and `enabled` a row toggle
 * first. */
function gridOf(id: string, columns: Column[]): FormGrid {
  return columnsOf(id, [
    ["uuid", "UUID", { visible: "false", identifier: "true" }],
    ["enabled", "Enabled", { formatter: "rowtoggle" }],
    ...columns,
  ]);
}

/** A field of class `<kind>_auth` shows only for its `<kind>_auth_<auth>`. */
function byAuth(kind: "local" | "remote"): Shown {
  return (field, values) => {
    const classes =
      typeof field.style === "string" ? field.style.split(" ") : [];
    if (!classes.includes(`${kind}_auth`)) return true;
    return classes.includes(`${kind}_auth_${chosen(values[`${kind}.auth`])}`);
  };
}

/** What the editor shows: a new connection, one of the grid's, or a copy of one. */
type Target = { kind: "add" } | { kind: "edit" | "copy"; uuid: string };

/** The hidden uuid: not drawn, but the details grids are for this connection. */
function UuidField({
  value,
  onUuid,
}: {
  value: Parameters<FieldRenderer>[0]["value"];
  onUuid: (uuid: string | undefined) => void;
}) {
  const text = typeof value === "string" ? value : "";
  useEffect(() => onUuid(text || undefined), [text, onUuid]);
  return null;
}

/** The description, which titles the dialog. */
function DescriptionField({
  field,
  value,
  error,
  onChange,
  onTitle,
}: Parameters<FieldRenderer>[0] & { onTitle: (title: string) => void }) {
  const text = typeof value === "string" ? value : "";
  useEffect(() => onTitle(text), [text, onTitle]);
  return (
    <Field
      field={field}
      value={value}
      error={error}
      showHelp={false}
      onChange={(next) => onChange(field.id, next)}
    />
  );
}

interface EditorProps {
  form: FormDefinition;
  target: Target;
  onTitle: (description: string) => void;
  /** Told the connection's uuid and whether it exists yet, each time it is checked. */
  onExists: (uuid: string, exists: boolean) => void;
  onSaved: () => void;
  onCancel: () => void;
}

/** The connection's form, its uuid and description told to the page as they change. */
function ConnectionEditor({
  form,
  target,
  onTitle,
  onExists,
  onSaved,
  onCancel,
}: EditorProps) {
  const t = useTranslations();
  const [uuid, setUuid] = useState<string>();
  const [failure, setFailure] = useState<string>();
  const [renderers] = useState<Record<string, FieldRenderer>>(() => ({
    "connection.uuid": ({ value }) => (
      <UuidField value={value} onUuid={setUuid} />
    ),
    "connection.org_uuid": () => null,
    "connection.description": (props) => (
      <DescriptionField {...props} onTitle={onTitle} />
    ),
  }));
  const get =
    target.kind === "add"
      ? `${API}get_connection/`
      : target.kind === "copy"
        ? `${API}get_connection/${target.uuid}?fetchmode=copy`
        : `${API}get_connection/${target.uuid}`;
  const set =
    target.kind === "edit"
      ? `${API}set_connection/${target.uuid}`
      : `${API}set_connection/`;
  const editor = useModelForm(form, get, set, undefined, renderers);
  // Whether the connection exists, checked again after each save.
  const [existence, checkAgain] = useRequest({ uuid, onExists });
  useEffect(() => {
    const { uuid, onExists } = existence;
    if (!uuid) return;
    let gone = false;
    call<{ exists?: boolean }>("GET", `${API}connection_exists/${uuid}`)
      .then((answer) => !gone && onExists(uuid, answer.exists === true))
      .catch((thrown: unknown) => !gone && setFailure(describe(thrown)));
    return () => {
      gone = true;
    };
  }, [existence]);
  const save = async () => {
    if (await editor.save()) {
      checkAgain();
      onSaved();
    }
  };
  return (
    <Stack spacing={2}>
      <Paper sx={{ p: 2 }}>
        {editor.body}
        <ActionBar sx={{ justifyContent: "flex-end" }}>
          <Button onClick={onCancel}>{t("Cancel")}</Button>
          <Button
            variant="contained"
            disabled={editor.busy}
            onClick={() => void save()}
          >
            {t("Save")}
          </Button>
        </ActionBar>
      </Paper>
      {failure && <Alert severity="error">{failure}</Alert>}
    </Stack>
  );
}

/** The local and remote authentication and the children of `connection` (all of them,
 * as the stock page's hidden grids search at first, while it is empty); searched again
 * when `reload` changes. */
function Details({
  connection,
  reload,
}: {
  connection: string;
  reload: number;
}) {
  const t = useTranslations();
  const local = useForm("OPNsense", "IPsec", "dialogLocal");
  const remote = useForm("OPNsense", "IPsec", "dialogRemote");
  const child = useForm("OPNsense", "IPsec", "dialogChild");
  const forms = [local, remote, child];
  const failed = forms.find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (
    !local ||
    !remote ||
    !child ||
    local instanceof Error ||
    remote instanceof Error ||
    child instanceof Error
  )
    return <LinearProgress />;
  const authColumns: Column[] = [
    ["id", t("ID")],
    ["round", t("Round")],
    ["auth", t("Authentication")],
    ["description", t("Description")],
  ];
  const part = (
    name: "local" | "remote" | "child",
    title: string,
    dialog: FormDefinition,
    columns: Column[],
    shown?: Shown,
  ) => (
    <Paper component="section" sx={{ p: 2, flex: 1, minWidth: 0 }}>
      <Typography variant="h6">{title}</Typography>
      <ModelGrid
        grid={gridOf(`grid-${name}`, columns)}
        dialog={dialog}
        title={title}
        shown={shown}
        select={name === "child"}
        reload={reload}
        getQuery={`connection=${connection}`}
        requestHandler={(request) => ({ ...request, connection })}
        addDefaults={{ [`${name}.connection`]: [connection] }}
        endpoints={{
          search: `${API}search_${name}`,
          get: `${API}get_${name}/`,
          set: `${API}set_${name}/`,
          add: `${API}add_${name}/`,
          del: `${API}del_${name}/`,
          toggle: `${API}toggle_${name}/`,
        }}
      />
    </Paper>
  );
  return (
    <Stack spacing={2}>
      <Stack direction={{ xs: "column", md: "row" }} spacing={2}>
        {part(
          "local",
          t("Local Authentication"),
          local,
          authColumns,
          byAuth("local"),
        )}
        {part(
          "remote",
          t("Remote Authentication"),
          remote,
          authColumns,
          byAuth("remote"),
        )}
      </Stack>
      {part("child", t("Children"), child, [
        ["description", t("Description")],
        ["local_ts", t("Local Nets")],
        ["remote_ts", t("Remote Nets")],
      ])}
    </Stack>
  );
}

export function IpsecConnections() {
  const t = useTranslations();
  const [tab, setTab] = useState(0);
  const [target, setTarget] = useState<Target>();
  const [opened, setOpened] = useState(0);
  const [title, setTitle] = useState("");
  const [reload, setReload] = useState(0);
  const [applied, setApplied] = useState(0);
  const [enabled, setEnabled] = useState(false);
  const [failure, setFailure] = useState<string>();
  const [detail, setDetail] = useState({ uuid: "", exists: false, count: 0 });
  const connection = useForm("OPNsense", "IPsec", "dialogConnection");
  const pool = useForm("OPNsense", "IPsec", "dialogPool");
  useEffect(() => {
    call<{ enabled?: boolean }>("GET", `${API}is_enabled`).then(
      (answer) => setEnabled(answer.enabled === true),
      (thrown: unknown) => setFailure(describe(thrown)),
    );
  }, []);
  const exists = useCallback(
    (uuid: string, found: boolean) =>
      setDetail((current) => ({
        uuid,
        exists: found,
        count: current.count + 1,
      })),
    [],
  );
  const open = (next: Target) => {
    setDetail((current) => ({ ...current, exists: false }));
    setTarget(next);
    setOpened((count) => count + 1);
    setTitle("");
    setTab(1);
  };
  const close = () => {
    setDetail((current) => ({ ...current, exists: false }));
    setTarget(undefined);
    setTab(0);
  };
  const toggle = async (on: boolean) => {
    setEnabled(on);
    try {
      await call<unknown>("POST", `${API}toggle/${on ? "1" : "0"}`, {});
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    }
  };
  const forms = [connection, pool];
  const failed = forms.find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (
    !connection ||
    !pool ||
    connection instanceof Error ||
    pool instanceof Error
  )
    return <LinearProgress />;
  const rowCommands = (row: Row) => {
    const uuid = typeof row.uuid === "string" ? row.uuid : "";
    return (
      <>
        <IconButton
          size="small"
          aria-label={t("Edit")}
          onClick={() => open({ kind: "edit", uuid })}
        >
          <EditIcon fontSize="small" />
        </IconButton>
        <IconButton
          size="small"
          aria-label={t("Clone")}
          onClick={() => open({ kind: "copy", uuid })}
        >
          <ContentCopyIcon fontSize="small" />
        </IconButton>
      </>
    );
  };
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="ipsec" refresh={applied} />
      </Stack>
      <Tabs value={tab} onChange={(_, next: number) => setTab(next)}>
        <Tab label={t("Connections")} value={0} />
        {target && (
          <Tab
            label={`${t("Connections")}: ${title !== "" ? title : "[new]"}`}
            value={1}
          />
        )}
        <Tab label={t("Pools")} value={2} />
      </Tabs>
      {failure && <Alert severity="error">{failure}</Alert>}
      <Box hidden={tab !== 0}>
        <Stack spacing={2}>
          <ModelGrid
            grid={gridOf("grid-connections", [
              ["description", t("Description"), { formatter: "description" }],
              ["local_addrs", t("Local")],
              ["remote_addrs", t("Remote")],
              ["local_ts", t("Local Nets")],
              ["remote_ts", t("Remote Nets")],
            ])}
            reload={reload}
            formatters={{
              // 26.7.10: a connection that allows (version 0) or is (version 1) IKEv1 is
              // labelled so after its description.
              description: (row: Row) => {
                const version = text(row.version);
                const label =
                  version === "0"
                    ? t("Allows deprecated IKEv1")
                    : version === "1"
                      ? t("IKEv1 (deprecated)")
                      : "";
                return (
                  <>
                    {text(row.description)}
                    {label && (
                      <>
                        {" "}
                        <Chip size="small" color="warning" label={label} />
                      </>
                    )}
                  </>
                );
              },
            }}
            commands={() => ["delete"]}
            rowCommands={rowCommands}
            actions={
              <Button variant="outlined" onClick={() => open({ kind: "add" })}>
                {t("Add")}
              </Button>
            }
            endpoints={{
              search: `${API}search_connection`,
              get: `${API}get_connection/`,
              del: `${API}del_connection/`,
              toggle: `${API}toggle_connection/`,
            }}
            apply="/api/ipsec/service/reconfigure"
            onApplied={() => {
              close();
              setApplied((count) => count + 1);
            }}
          />
          <FormControlLabel
            control={
              <Checkbox
                checked={enabled}
                onChange={(event) => void toggle(event.target.checked)}
              />
            }
            label={t("Enable IPsec")}
          />
        </Stack>
      </Box>
      {target && (
        <Box hidden={tab !== 1}>
          <ConnectionEditor
            key={opened}
            form={connection}
            target={target}
            onTitle={setTitle}
            onExists={exists}
            onSaved={() => setReload((count) => count + 1)}
            onCancel={close}
          />
        </Box>
      )}
      <Box hidden={!(tab === 1 && target && detail.exists)}>
        <Details connection={detail.uuid} reload={detail.count} />
      </Box>
      <Box hidden={tab !== 2}>
        <ModelGrid
          grid={gridOf("grid-pools", [["name", t("Name")]])}
          dialog={pool}
          title={t("Edit Pool")}
          endpoints={{
            search: "/api/ipsec/pools/search",
            get: "/api/ipsec/pools/get/",
            set: "/api/ipsec/pools/set/",
            add: "/api/ipsec/pools/add/",
            del: "/api/ipsec/pools/del/",
            toggle: "/api/ipsec/pools/toggle/",
          }}
        />
      </Box>
    </Stack>
  );
}
