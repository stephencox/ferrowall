// www/system_authservers.php: System: Access: Servers, over
// /ferrowall/www/system_authservers.php. The list (Local Database last, never deleted), and
// the new and edit forms with each type's rows: as the stock page's script does, only the
// chosen type's rows are enabled and posted, the LDAP group rows follow "Read properties",
// the transport sets the port and the template the naming attribute. The containers come
// from the picker (system_usermanager_settings_ldapacpicker.php) in a dialog.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControl from "@mui/material/FormControl";
import FormControlLabel from "@mui/material/FormControlLabel";
import FormHelperText from "@mui/material/FormHelperText";
import IconButton from "@mui/material/IconButton";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import AddIcon from "@mui/icons-material/Add";
import DeleteIcon from "@mui/icons-material/Delete";
import EditIcon from "@mui/icons-material/Edit";
import {
  useCallback,
  useEffect,
  useId,
  useState,
  type ChangeEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { usePhone } from "../phone";
import { useRequest } from "../request";
import { InputErrors } from "./InputErrors";
import { ListTable } from "../table/ListTable";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
  STICKY_SAVE,
  WRAP_HELP,
  stackedLabel,
} from "../table/stack";

const PAGE = "/ferrowall/www/system_authservers.php";
const PICKER = "/ferrowall/www/system_usermanager_settings_ldapacpicker.php";
const SELF = "/system_authservers.php";

interface Option {
  name: string;
  label: string;
  type: "text" | "dropdown" | "checkbox";
  help: string | null;
  default: unknown;
  options: string[];
}

interface Kind {
  type: string;
  description: string;
  fields: Option[];
}

interface Server {
  id: number;
  name: string;
  type: string;
  description: string;
  host: string;
  pconfig: Record<string, unknown>;
}

interface Data {
  servers: Server[];
  new: Record<string, unknown>;
  types: Kind[];
  groups: string[];
}

interface Answer {
  result: "saved" | "failed" | "unchanged";
  input_errors?: string[];
}

// An edit with no server (a missing or unknown id) is stock's empty form: it adds a server.
type Mode = { act: "list" } | { act: "new" } | { act: "edit"; id?: number };

type Value = string | boolean | string[];
type Values = Record<string, Value>;

/** `?act=new`, `?act=edit` with an id if it names a server, or the list. */
function modeFrom(search: string, count: number): Mode {
  const query = new URLSearchParams(search);
  const act = query.get("act");
  if (act === "new") return { act: "new" };
  if (act !== "edit") return { act: "list" };
  // PHP's `isset($a_server[$id])`: only a canonical decimal string is an integer key.
  const raw = query.get("id") ?? "";
  const id = Number(raw);
  return /^(0|[1-9][0-9]*)$/.test(raw) && id < count
    ? { act: "edit", id }
    : { act: "edit" };
}

function hrefOf(mode: Mode): string {
  if (mode.act === "new") return `${SELF}?act=new`;
  if (mode.act === "edit")
    return mode.id === undefined
      ? `${SELF}?act=edit`
      : `${SELF}?act=edit&id=${String(mode.id)}`;
  return SELF;
}

const text = (value: unknown): string =>
  typeof value === "string"
    ? value
    : typeof value === "number"
      ? String(value)
      : "";
const truthy = (value: unknown) =>
  value === true ||
  (typeof value === "string" && value !== "" && value !== "0");
const strings = (value: unknown): string[] =>
  Array.isArray(value)
    ? value.filter((item): item is string => typeof item === "string")
    : [];

const URLTYPES: [string, string, string][] = [
  ["TCP - Standard", "TCP - Standard", "389"],
  ["StartTLS", "StartTLS", "389"],
  ["SSL - Encrypted", "SSL - Encrypted", "636"],
];
const DURATIONS = ["0", "30", "90", "180", "360"];
const LENGTHS = ["4", "6", "8", "10", "12", "14", "16"];
const TEXTS = [
  "name",
  "ldap_host",
  "ldap_port",
  "ldap_basedn",
  "ldap_extended_query",
  "ldap_attr_user",
  "ldap_binddn",
  "ldap_bindpw",
  "ldap_attr_memberof",
  "radius_host",
  "radius_secret",
  "radius_auth_port",
  "radius_acct_port",
  "radius_timeout",
  "radius_stationid",
];
const FLAGS = [
  "enable_password_policy_constraints",
  "password_policy_complexity",
  "password_policy_compliance",
  "ldap_read_properties",
  "sync_memberof",
  "sync_memberof_constraint",
  "sync_create_local_users",
];

/** A select's value as the browser shows it: the matching option, else the first. */
function chosen(value: string, options: string[]): string {
  return options.includes(value) ? value : (options[0] ?? "");
}

/** The form as the page renders it from `$pconfig`, then its script's init. */
/** Stock's `$pconfig` for an edit with no server: only the two group lists. */
const EMPTY = { sync_memberof_groups: [], sync_default_groups: [] };

function initial(p: Record<string, unknown>, kinds: Kind[]): Values {
  const values: Values = {};
  for (const name of TEXTS) values[name] = text(p[name]);
  for (const name of FLAGS) values[name] = truthy(p[name]);
  values.type = text(p.type) || "ldap";
  values.ldapauthcontainers = text(p.ldap_authcn);
  values.ldap_urltype = chosen(
    text(p.ldap_urltype),
    URLTYPES.map(([value]) => value),
  );
  values.ldap_protver = chosen(text(p.ldap_protver), ["2", "3"]);
  values.ldap_scope = chosen(text(p.ldap_scope), ["one", "subtree"]);
  values.ldap_tmpltype = "open";
  values.radius_srvcs = chosen(text(p.radius_srvcs), ["both", "auth"]);
  values.password_policy_duration = truthy(p.password_policy_duration)
    ? chosen(text(p.password_policy_duration), DURATIONS)
    : "0";
  values.password_policy_length = chosen(
    text(p.password_policy_length) || "8",
    LENGTHS,
  );
  values.sync_default_groups = strings(p.sync_default_groups);
  values.sync_memberof_groups = strings(p.sync_memberof_groups);
  for (const kind of kinds)
    for (const field of kind.fields) {
      if (field.name in values && kind.type !== values.type) continue;
      if (field.type === "checkbox") values[field.name] = truthy(p[field.name]);
      else if (field.type === "dropdown")
        values[field.name] = chosen(
          truthy(p[field.name]) ? text(p[field.name]) : text(field.default),
          field.options,
        );
      else values[field.name] = text(p[field.name]);
    }
  // The script's init: an empty port from the transport, an empty attribute from the
  // template.
  if (values.ldap_port === "")
    values.ldap_port =
      URLTYPES.find(([value]) => value === values.ldap_urltype)?.[2] ?? "389";
  if (values.ldap_attr_user === "") values.ldap_attr_user = "cn";
  return values;
}

/** Which rows a type shows (the stock rows' `auth_<type>` classes). */
function rows(type: string) {
  const ldap = type === "ldap" || type === "ldap-totp";
  return {
    local: type === "local",
    ldap,
    radius: type === "radius",
    sync: ldap || type === "radius",
  };
}

/** What a browser posts: the enabled fields of the shown type, checkboxes when checked. */
function body(
  values: Values,
  kind: Kind | undefined,
  mode: Mode,
): Record<string, unknown> {
  const shown = rows(text(values.type));
  const out: Record<string, unknown> = { name: values.name, type: values.type };
  const put = (name: string) => {
    const value = values[name];
    if (typeof value === "boolean") {
      if (value) out[name] = "on";
    } else if (Array.isArray(value)) {
      if (value.length) out[name] = value;
    } else out[name] = value;
  };
  if (shown.local)
    [
      "enable_password_policy_constraints",
      "password_policy_duration",
      "password_policy_length",
      "password_policy_complexity",
      "password_policy_compliance",
    ].forEach(put);
  if (shown.ldap) {
    [
      "ldap_host",
      "ldap_port",
      "ldap_urltype",
      "ldap_protver",
      "ldap_binddn",
      "ldap_bindpw",
      "ldap_scope",
      "ldap_basedn",
      "ldapauthcontainers",
      "ldap_extended_query",
      "ldap_tmpltype",
      "ldap_attr_user",
      "ldap_read_properties",
    ].forEach(put);
  }
  if (shown.radius)
    [
      "radius_host",
      "radius_secret",
      "radius_srvcs",
      "radius_auth_port",
      "radius_acct_port",
      "radius_timeout",
      "radius_stationid",
    ].forEach(put);
  const groupsOn = shown.radius || values.ldap_read_properties === true;
  if (shown.sync) {
    if (groupsOn) put("sync_memberof");
    if (shown.ldap && groupsOn) put("ldap_attr_memberof");
    put("sync_default_groups");
    if (shown.ldap && groupsOn) put("sync_memberof_constraint");
    if (groupsOn) put("sync_memberof_groups");
    put("sync_create_local_users");
  }
  for (const field of kind?.fields ?? []) {
    const value = values[field.name];
    if (field.type === "checkbox") {
      if (value === true) out[field.name] = "1";
    } else out[field.name] = value;
  }
  out.save = "Save";
  if (mode.act === "edit" && mode.id !== undefined) out.id = String(mode.id);
  return out;
}

function Row({
  title,
  help,
  children,
  sticky,
}: {
  title: string;
  help?: ReactNode;
  children: ReactNode;
  /** The form's Save row, kept in reach on a phone. */
  sticky?: boolean;
}) {
  return (
    <TableRow sx={sticky ? { ...STACKED_ROW, ...STICKY_SAVE } : STACKED_ROW}>
      <TableCell sx={{ ...stackedLabel("22%"), verticalAlign: "top" }}>
        {title}
      </TableCell>
      <TableCell sx={STACKED_CELL}>
        {children}
        {help && (
          <FormHelperText component="div" sx={WRAP_HELP}>
            {help}
          </FormHelperText>
        )}
      </TableCell>
    </TableRow>
  );
}

function Select({
  label,
  value,
  options,
  onChange,
  multiple,
  disabled,
}: {
  label: string;
  value: string | string[];
  options: [string, string][];
  onChange: (value: string | string[]) => void;
  multiple?: boolean;
  disabled?: boolean;
}) {
  const t = useTranslations();
  const id = useId();
  return (
    <FormControl
      size="small"
      sx={{
        minWidth: { xs: 0, md: 240 },
        maxWidth: { xs: "100%", md: "none" },
      }}
      disabled={disabled}
    >
      <InputLabel shrink htmlFor={id}>
        {label}
      </InputLabel>
      <NativeSelect
        value={value}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          onChange(
            multiple
              ? Array.from(
                  event.target.selectedOptions,
                  (option) => option.value,
                )
              : event.target.value,
          )
        }
        input={<OutlinedInput label={label} notched />}
        inputProps={{ id, multiple }}
      >
        {options.map(([option, label]) => (
          <option key={option} value={option}>
            {label}
          </option>
        ))}
      </NativeSelect>
      {multiple && value.length === 0 && (
        // The stock selectpicker's noneSelectedText.
        <FormHelperText>{t("Nothing selected")}</FormHelperText>
      )}
    </FormControl>
  );
}

/** A dialog with the page's question or message, and its buttons. */
function Question({
  title,
  children,
  actions,
  onClose,
  list = false,
}: {
  title: string;
  children: ReactNode;
  actions: [string, () => void][];
  onClose: () => void;
  /** A list to choose from rather than a question: it fills a phone's screen. */
  list?: boolean;
}) {
  const phone = usePhone();
  return (
    <Dialog open onClose={onClose} fullScreen={list && phone}>
      <DialogTitle>{title}</DialogTitle>
      <DialogContent>{children}</DialogContent>
      <DialogActions>
        {actions.map(([label, act]) => (
          <Button key={label} onClick={act}>
            {label}
          </Button>
        ))}
      </DialogActions>
    </Dialog>
  );
}

export function SystemAuthservers() {
  const t = useTranslations();
  const [data, setData] = useState<Data>();
  const [mode, setMode] = useState<Mode>();
  const [values, setValues] = useState<Values>({});
  // The page, read again after a save.
  const [request, readAgain] = useRequest({ page: PAGE });
  const [errors, setErrors] = useState<string[]>();
  const [failure, setFailure] = useState<string>();
  const [deleting, setDeleting] = useState<number>();
  const [picked, setPicked] =
    useState<{ value: string; selected: boolean }[]>();
  const [unfilled, setUnfilled] = useState(false);
  // The stock script's init hides the accounting row for "auth" and then its type handler
  // shows every RADIUS row again: the row shows until the services select is changed.
  const [accounting, setAccounting] = useState(true);

  const enter = useCallback((found: Data, next: Mode) => {
    setMode(next);
    setAccounting(true);
    setErrors(undefined);
    if (next.act === "new") setValues(initial(found.new, found.types));
    if (next.act !== "edit") return;
    const server = next.id === undefined ? undefined : found.servers[next.id];
    setValues(initial(server?.pconfig ?? EMPTY, found.types));
  }, []);

  useEffect(() => {
    call<Data>("GET", request.page).then(
      (found) => {
        setData(found);
        enter(found, modeFrom(window.location.search, found.servers.length));
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, [request, enter]);

  if (!data || !mode)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );

  const go = (next: Mode) => {
    window.history.pushState({}, "", hrefOf(next));
    enter(data, next);
  };
  const toList = () => {
    window.history.pushState({}, "", SELF);
    setMode({ act: "list" });
    readAgain();
  };
  const set = (name: string, value: Value) =>
    setValues({ ...values, [name]: value });
  const kind = data.types.find((found) => found.type === values.type);

  const save = async () => {
    setFailure(undefined);
    try {
      const answer = await call<Answer>("POST", PAGE, body(values, kind, mode));
      if (answer.result === "saved") toList();
      else setErrors(answer.input_errors ?? []);
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };
  const remove = async (id: number) => {
    setDeleting(undefined);
    try {
      await call<Answer>("POST", PAGE, { act: "del", id: String(id) });
      toList();
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };
  const pick = async () => {
    const needed = ["ldap_port", "ldap_host", "ldap_scope", "ldap_basedn"];
    if (needed.some((name) => text(values[name]) === "")) {
      setUnfilled(true);
      return;
    }
    try {
      setPicked(
        await call<{ value: string; selected: boolean }[]>("POST", PICKER, {
          port: values.ldap_port,
          host: values.ldap_host,
          scope: values.ldap_scope,
          basedn: values.ldap_basedn,
          binddn: values.ldap_binddn,
          bindpw: values.ldap_bindpw,
          urltype: values.ldap_urltype,
          proto: values.ldap_protver,
          authcn: values.ldapauthcontainers,
        }),
      );
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };

  const failed = (
    <>
      {errors && <InputErrors errors={errors} />}
      {failure && <Alert severity="error">{failure}</Alert>}
    </>
  );

  const add = (
    <IconButton
      component={Link}
      href={hrefOf({ act: "new" })}
      aria-label={t("Add")}
      title={t("Add")}
      size="small"
      onClick={(event: MouseEvent) => {
        event.preventDefault();
        go({ act: "new" });
      }}
    >
      <AddIcon fontSize="small" />
    </IconButton>
  );

  if (mode.act === "list")
    return (
      <Stack spacing={2}>
        {failed}
        <Paper variant="outlined">
          <ListTable
            size="small"
            rows={data.servers}
            rowKey={(server) => String(server.id)}
            open={(server) => go({ act: "edit", id: server.id })}
            columns={[
              {
                id: "name",
                header: t("Server Name"),
                cell: (server) => server.name,
              },
              {
                id: "description",
                header: t("Type"),
                headerProps: { sx: { width: "25%" } },
                cell: (server) => server.description,
              },
              {
                id: "host",
                header: t("Host Name"),
                headerProps: { sx: { width: "35%" } },
                cell: (server) => server.host,
              },
              {
                id: "commands",
                header: add,
                headerProps: { sx: { width: "10%" } },
                cellProps: { sx: { whiteSpace: "nowrap" } },
                card: "hide",
                cell: (server, index) => (
                  <>
                    <IconButton
                      component={Link}
                      href={hrefOf({ act: "edit", id: server.id })}
                      aria-label={t("Edit")}
                      title={t("Edit")}
                      size="small"
                      onClick={(event: MouseEvent) => {
                        event.preventDefault();
                        go({ act: "edit", id: server.id });
                      }}
                    >
                      <EditIcon fontSize="small" />
                    </IconButton>
                    {index < data.servers.length - 1 && (
                      <IconButton
                        aria-label={t("Delete")}
                        title={t("Delete")}
                        size="small"
                        onClick={() => setDeleting(server.id)}
                      >
                        <DeleteIcon fontSize="small" />
                      </IconButton>
                    )}
                  </>
                ),
              },
            ]}
            // The last server (Local Database) has no delete, as the desktop's.
            commands={(server) => [
              {
                command: "edit",
                label: t("Edit"),
                run: () => go({ act: "edit", id: server.id }),
              },
              ...(server.id === data.servers.at(-1)?.id
                ? []
                : [
                    {
                      command: "delete",
                      label: t("Delete"),
                      run: () => setDeleting(server.id),
                    },
                  ]),
            ]}
            // The stock header's Add link has no column on a phone's cards.
            phoneHead={add}
          />
        </Paper>
        {deleting !== undefined && (
          <Question
            title={t("Server")}
            onClose={() => setDeleting(undefined)}
            actions={[
              [t("No"), () => setDeleting(undefined)],
              [t("Yes"), () => void remove(deleting)],
            ]}
          >
            {t("Do you really want to delete this Server?")}
          </Question>
        )}
      </Stack>
    );

  const shown = rows(text(values.type));
  const groupsOn = shown.radius || values.ldap_read_properties === true;
  const field = (
    name: string,
    label: string,
    help?: ReactNode,
    type = "text",
  ) => (
    <TextField
      size="small"
      label={label}
      type={type}
      value={text(values[name])}
      onChange={(event) => set(name, event.target.value)}
      helperText={help}
      slotProps={{ formHelperText: { sx: WRAP_HELP } }}
      disabled={name === "ldap_attr_memberof" && !groupsOn}
      sx={{
        minWidth: { xs: 0, md: 320 },
        maxWidth: { xs: "100%", md: "none" },
      }}
    />
  );
  const flag = (name: string, label: string, disabled = false) => (
    <Checkbox
      checked={values[name] === true}
      disabled={disabled}
      onChange={(event) => set(name, event.target.checked)}
      slotProps={{ input: { "aria-label": label } }}
    />
  );
  const groups: [string, string][] = data.groups.map((group) => [group, group]);
  const editing = mode.act === "edit" && mode.id !== undefined;

  return (
    <Stack spacing={2}>
      {failed}
      <Paper variant="outlined">
        <Table sx={STACKED_TABLE} size="small">
          <TableBody sx={STACKED_BODY}>
            <Row title={t("Descriptive name")}>
              {editing ? (
                <strong>{text(values.name)}</strong>
              ) : (
                field("name", t("Descriptive name"))
              )}
            </Row>
            <Row title={t("Type")}>
              {editing ? (
                <strong>{kind?.description ?? text(values.name)}</strong>
              ) : (
                <Select
                  label={t("Type")}
                  value={text(values.type)}
                  options={data.types.map((found) => [
                    found.type,
                    found.description,
                  ])}
                  onChange={(value) => {
                    set("type", text(value));
                    setAccounting(true);
                  }}
                />
              )}
            </Row>
            {shown.local && (
              <>
                <Row
                  title={t("Policy")}
                  help={t(
                    "Use hardened security policies for local accounts. Methods other than local these will usually be configured by the respective provider (e.g. LDAP, RADIUS, ...).",
                  )}
                >
                  <FormControlLabel
                    label={t("Enable password policy constraints")}
                    control={
                      <Checkbox
                        checked={
                          values.enable_password_policy_constraints === true
                        }
                        onChange={(event) =>
                          set(
                            "enable_password_policy_constraints",
                            event.target.checked,
                          )
                        }
                      />
                    }
                  />
                </Row>
                {values.enable_password_policy_constraints === true && (
                  <>
                    <Row
                      title={t("Duration")}
                      help={t(
                        "Password duration settings, the interval in days in which passwords stay valid. When reached, the user will be forced to change his or her password before continuing.",
                      )}
                    >
                      <Select
                        label={t("Duration")}
                        value={text(values.password_policy_duration)}
                        options={DURATIONS.map((days) => [
                          days,
                          days === "0"
                            ? t("Disable")
                            : t("%d days").replace("%d", days),
                        ])}
                        onChange={(value) =>
                          set("password_policy_duration", text(value))
                        }
                      />
                    </Row>
                    <Row
                      title={t("Length")}
                      help={t("Sets the minimum length for a password")}
                    >
                      <Select
                        label={t("Length")}
                        value={text(values.password_policy_length)}
                        options={LENGTHS.map((length) => [length, length])}
                        onChange={(value) =>
                          set("password_policy_length", text(value))
                        }
                      />
                    </Row>
                    <Row
                      title={t("Complexity")}
                      help={t("Require passwords to meet complexity rules")}
                    >
                      <FormControlLabel
                        label={t("Enable complexity requirements")}
                        control={
                          <Checkbox
                            checked={values.password_policy_complexity === true}
                            onChange={(event) =>
                              set(
                                "password_policy_complexity",
                                event.target.checked,
                              )
                            }
                          />
                        }
                      />
                    </Row>
                    <Row
                      title={t("Compliance")}
                      help={t(
                        "Require passwords to meet compliance by using the hashing algorithm SHA-512. Otherwise, the more secure Bcrypt hash is used.",
                      )}
                    >
                      <FormControlLabel
                        label={t("Require SHA-512 password hashing")}
                        control={
                          <Checkbox
                            checked={values.password_policy_compliance === true}
                            onChange={(event) =>
                              set(
                                "password_policy_compliance",
                                event.target.checked,
                              )
                            }
                          />
                        }
                      />
                    </Row>
                  </>
                )}
              </>
            )}
            {shown.ldap && (
              <>
                <Row title={t("Hostname or IP address")}>
                  {field(
                    "ldap_host",
                    t("Hostname or IP address"),
                    t(
                      "NOTE: When using SSL, this hostname MUST match the Common Name (CN) of the LDAP server's SSL Certificate.",
                    ),
                  )}
                </Row>
                <Row title={t("Port value")}>
                  {field("ldap_port", t("Port value"))}
                </Row>
                <Row
                  title={t("Transport")}
                  help={t(
                    "When choosing StartTLS or SSL, please configure the required private CAs in System -> Trust",
                  )}
                >
                  <Select
                    label={t("Transport")}
                    value={text(values.ldap_urltype)}
                    options={URLTYPES.map(([value, label]) => [
                      value,
                      t(label),
                    ])}
                    onChange={(value) =>
                      setValues({
                        ...values,
                        ldap_urltype: text(value),
                        ldap_port:
                          URLTYPES.find(([found]) => found === value)?.[2] ??
                          text(values.ldap_port),
                      })
                    }
                  />
                </Row>
                <Row title={t("Protocol version")}>
                  <Select
                    label={t("Protocol version")}
                    value={text(values.ldap_protver)}
                    options={[
                      ["2", "2"],
                      ["3", "3"],
                    ]}
                    onChange={(value) => set("ldap_protver", text(value))}
                  />
                </Row>
                <Row
                  title={t("Bind credentials")}
                  help={t(
                    "Leave empty to use anonymous binds to resolve distinguished names",
                  )}
                >
                  <Stack spacing={1}>
                    {field("ldap_binddn", t("User DN:"))}
                    {field(
                      "ldap_bindpw",
                      t("Password:"),
                      undefined,
                      "password",
                    )}
                  </Stack>
                </Row>
                <Row title={t("Search scope")}>
                  <Select
                    label={t("Search scope")}
                    value={text(values.ldap_scope)}
                    options={[
                      ["one", t("One Level")],
                      ["subtree", t("Entire Subtree")],
                    ]}
                    onChange={(value) => set("ldap_scope", text(value))}
                  />
                </Row>
                <Row title={t("Base DN")}>
                  {field("ldap_basedn", t("Base DN"))}
                </Row>
                <Row
                  title={t("Authentication containers")}
                  help={
                    <>
                      {t(
                        "Semicolon-separated list of distinguished names containing DC= components.",
                      )}
                      <br />
                      {t("Example:")}{" "}
                      OU=Freelancers,O=Company,DC=example,DC=com;CN=Users,OU=Staff,O=Company,DC=example,DC=com
                    </>
                  }
                >
                  <Stack
                    direction="row"
                    spacing={1}
                    sx={{ alignItems: "center" }}
                  >
                    {field(
                      "ldapauthcontainers",
                      t("Authentication containers"),
                    )}
                    <Button variant="outlined" onClick={() => void pick()}>
                      {t("Select")}
                    </Button>
                  </Stack>
                </Row>
                <Row
                  title={t("Extended Query")}
                  help={
                    <>
                      {t("Example:")}{" "}
                      &amp;(objectClass=inetOrgPerson)(mail=*@example.com)
                    </>
                  }
                >
                  {field("ldap_extended_query", t("Extended Query"))}
                </Row>
                <Row title={t("Initial Template")}>
                  <Select
                    label={t("Initial Template")}
                    value={text(values.ldap_tmpltype)}
                    options={[
                      ["open", t("OpenLDAP")],
                      ["msad", t("Microsoft AD")],
                      ["edir", t("Novell eDirectory")],
                    ]}
                    onChange={(value) =>
                      setValues({
                        ...values,
                        ldap_tmpltype: text(value),
                        ldap_attr_user:
                          value === "msad" ? "sAMAccountName" : "cn",
                      })
                    }
                  />
                </Row>
                <Row
                  title={t("User naming attribute")}
                  help={t(
                    'Typically "cn" (OpenLDAP, Novell eDirectory), "sAMAccountName" (Microsoft AD)',
                  )}
                >
                  {field("ldap_attr_user", t("User naming attribute"))}
                </Row>
                <Row
                  title={t("Read properties")}
                  help={t(
                    "Normally the authentication only tries to bind to the remote server, when this option is enabled also the objects properties are fetched, can be practical for debugging purposes.",
                  )}
                >
                  {flag("ldap_read_properties", t("Read properties"))}
                </Row>
              </>
            )}
            {shown.radius && (
              <>
                <Row title={t("Hostname or IP address")}>
                  {field("radius_host", t("Hostname or IP address"))}
                </Row>
                <Row title={t("Shared Secret")}>
                  {field(
                    "radius_secret",
                    t("Shared Secret"),
                    undefined,
                    "password",
                  )}
                </Row>
                <Row title={t("Services offered")}>
                  <Select
                    label={t("Services offered")}
                    value={text(values.radius_srvcs)}
                    options={[
                      ["both", t("Authentication and Accounting")],
                      ["auth", t("Authentication")],
                    ]}
                    onChange={(value) => {
                      set("radius_srvcs", text(value));
                      setAccounting(value === "both");
                    }}
                  />
                </Row>
                <Row title={t("Authentication port value")}>
                  {field("radius_auth_port", t("Authentication port value"))}
                </Row>
                {accounting && (
                  <Row title={t("Accounting port value")}>
                    {field("radius_acct_port", t("Accounting port value"))}
                  </Row>
                )}
                <Row
                  title={t("Authentication Timeout")}
                  help={
                    <>
                      {t(
                        "This value controls how long, in seconds, that the RADIUS server may take to respond to an authentication request.",
                      )}
                      <br />
                      {t("If left blank, the default value is 5 seconds.")}
                      <br />
                      <br />
                      {t(
                        "NOTE: If you are using an interactive two-factor authentication system, increase this timeout to account for how long it will take the user to receive and enter a token.",
                      )}
                    </>
                  }
                >
                  {field("radius_timeout", t("Authentication Timeout"))}
                </Row>
                <Row
                  title={t("Called Station ID")}
                  help={
                    <>
                      {t(
                        'This value serves as a unique identifier for this NAS. This value typically contains a MAC address, optionally appended with a known SSID or FQDN, separated by a ":".',
                      )}
                      <br />
                      {t(
                        "The MAC address can be any uniquely associated with this machine, but typically the MAC address facing the RADIUS server is used.",
                      )}
                      <br />
                      {t("For example: 00:1A:2B:3C:4F:5E:opnsense.localdomain")}
                    </>
                  }
                >
                  {field("radius_stationid", t("Called Station ID"))}
                </Row>
              </>
            )}
            {shown.sync && (
              <>
                <Row
                  title={t("Synchronize groups")}
                  help={t(
                    "Synchronize groups specified by memberOf or class attribute after login, this option requires to enable read properties. Groups will be extracted from the first CN= section and will only be considered when already existing in OPNsense. Group memberships will be persisted in OPNsense. Use the server test tool to check if memberOf is returned by your LDAP server before enabling.",
                  )}
                >
                  {flag("sync_memberof", t("Synchronize groups"), !groupsOn)}
                </Row>
                {shown.ldap && (
                  <Row
                    title={t("Group member attribute")}
                    help={t("Attribute name to query for group memberhip")}
                  >
                    {field("ldap_attr_memberof", t("Group member attribute"))}
                  </Row>
                )}
                <Row
                  title={t("Default groups")}
                  help={t("Group(s) to add by default when creating users")}
                >
                  <Select
                    multiple
                    label={t("Default groups")}
                    value={strings(values.sync_default_groups)}
                    options={groups}
                    onChange={(value) =>
                      set("sync_default_groups", strings(value))
                    }
                  />
                </Row>
                {shown.ldap && (
                  <Row
                    title={t("Constraint groups")}
                    help={t(
                      "Constraint allowed groups to those selected in the container section. This may offer additional security in cases where users are able to inject memberOf attributes in different trees.",
                    )}
                  >
                    {flag(
                      "sync_memberof_constraint",
                      t("Constraint groups"),
                      !groupsOn,
                    )}
                  </Row>
                )}
                <Row
                  title={t("Limit groups (Scope)")}
                  help={t(
                    "Limit the groups which may be used by this authenticator, keep empty to consider all local groups in OPNsense. When groups are selected, you can assign unassigned groups to the user manually ",
                  )}
                >
                  <Select
                    multiple
                    disabled={!groupsOn}
                    label={t("Limit groups (Scope)")}
                    value={strings(values.sync_memberof_groups)}
                    options={groups}
                    onChange={(value) =>
                      set("sync_memberof_groups", strings(value))
                    }
                  />
                </Row>
                <Row
                  title={t("Automatic user creation")}
                  help={t(
                    "To be used in combination with synchronize or default groups, allow the authenticator to create new local users after successful login with group memberships returned for the user.",
                  )}
                >
                  {flag(
                    "sync_create_local_users",
                    t("Automatic user creation"),
                  )}
                </Row>
              </>
            )}
            {(kind?.fields ?? []).map((option) => (
              <Row
                key={option.name}
                title={option.label}
                help={option.help ?? undefined}
              >
                {option.type === "checkbox" ? (
                  flag(option.name, option.label)
                ) : option.type === "dropdown" ? (
                  <Select
                    label={option.label}
                    value={text(values[option.name])}
                    options={option.options.map((value) => [value, value])}
                    onChange={(value) => set(option.name, text(value))}
                  />
                ) : (
                  field(option.name, option.label)
                )}
              </Row>
            ))}
            <Row title="" sticky>
              <Box>
                <Button variant="contained" onClick={() => void save()}>
                  {t("Save")}
                </Button>
              </Box>
            </Row>
          </TableBody>
        </Table>
      </Paper>
      {unfilled && (
        <Question
          title={t("Server")}
          onClose={() => setUnfilled(false)}
          actions={[[t("Close"), () => setUnfilled(false)]]}
        >
          {t("Please fill the required values.")}
        </Question>
      )}
      {picked && (
        <Question
          title={t("Please select which containers to Authenticate against:")}
          onClose={() => setPicked(undefined)}
          list
          actions={[
            [
              t("Save"),
              () => {
                set(
                  "ldapauthcontainers",
                  picked
                    .filter((item) => item.selected)
                    .map((item) => item.value)
                    .join(";"),
                );
                setPicked(undefined);
              },
            ],
            [t("Cancel"), () => setPicked(undefined)],
          ]}
        >
          {picked.length > 0 ? (
            picked.map((item, index) => (
              <Box key={item.value}>
                <FormControlLabel
                  label={item.value}
                  control={
                    <Checkbox
                      checked={item.selected}
                      onChange={(event) =>
                        setPicked(
                          picked.map((other, at) =>
                            at === index
                              ? { ...other, selected: event.target.checked }
                              : other,
                          ),
                        )
                      }
                    />
                  }
                />
              </Box>
            ))
          ) : (
            <Typography>
              {t("No results. Check General log for details")}
            </Typography>
          )}
        </Question>
      )}
    </Stack>
  );
}
