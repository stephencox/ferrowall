// views/OPNsense/Firewall/alias.volt: Firewall: Aliases, the alias grid with its own edit
// dialog (DialogAlias, written in the view, no form XML) and Apply
// (`firewall/alias/reconfigure`):
// - the type and category filters beside the search, posted as `type` and `category`;
// - `name`: a row's categories as coloured dots; `alias_content`: "dynamic" for the
//   internal, external and OpenVPN group aliases; `timestamp`: the date without its
//   fraction; the dynamic aliases (a uuid without dashes) have no commands;
// - the dialog shows the rows of the chosen type (`#alias.type`'s change handler), its
//   content as a token list, or as the countries by region (GeoIP), the network aliases
//   (network group) or the groups (OpenVPN group); the refresh frequency as days and
//   hours; the credentials the authorization type asks for;
// - `#aliases&edit=<uuid>` opens that alias (26.7.10's `triggerEditFor: getUrlHash('edit')`;
//   `/ui/firewall/alias/index/<name>` no longer opens anything);
// - "dynamic" content is a shuffle icon and the word;
// - Apply first saves the GeoIP settings with the GeoIP-only setter (26.7.11's
//   `firewall/alias/set_geo_ip`).
import ShuffleIcon from "@mui/icons-material/Shuffle";
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import Box from "@mui/material/Box";
import FormControl from "@mui/material/FormControl";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableFooter from "@mui/material/TableFooter";
import TableRow from "@mui/material/TableRow";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useTheme } from "@mui/material/styles";
import useMediaQuery from "@mui/material/useMediaQuery";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type ChangeEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { call } from "../../api";
import { Field } from "../../forms/Field";
import type { FieldRenderer, Shown } from "../../forms/FormBody";
import { useModelForm } from "../../forms/ModelForm";
import { useForm } from "../../forms/useForm";
import { describe } from "../../forms/describe";
import type {
  FieldDefinition,
  FieldValue,
  FormDefinition,
  FormGrid,
  GridColumn,
} from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row, SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { peek } from "../../lastData";
import { useRequest } from "../../request";
import { download } from "../trust/shared";

const API = "/api/firewall/alias/";

export const TYPES: [string, string][] = [
  ["host", "Host(s)"],
  ["network", "Network(s)"],
  ["port", "Port(s)"],
  ["url", "URL (IPs)"],
  ["urltable", "URL Table (IPs)"],
  ["urljson", "URL Table in JSON format (IPs)"],
  ["geoip", "GeoIP"],
  ["networkgroup", "Network group"],
  ["mac", "MAC address"],
  ["asn", "BGP ASN"],
  ["dynipv6host", "Dynamic IPv6 Host"],
  ["authgroup", "(OpenVPN) user groups"],
  ["internal", "Internal (automatic)"],
  ["external", "External (advanced)"],
];

interface Category {
  uuid: string;
  name: string;
  color: string;
  used: number;
}

/** AliasController::listCategoriesAction()'s answer. */
interface CategoryList {
  rows?: Category[];
}

type Countries = Record<string, { name: string; region: string | null }>;
type Named = Record<string, { name: string; description?: string }>;

function input(
  id: string,
  type: string,
  label: string,
  extra: Partial<FieldDefinition> = {},
): FieldDefinition {
  return {
    id: `alias.${id}`,
    type,
    label,
    help: false,
    hint: false,
    advanced: false,
    style: false,
    readonly: false,
    allownew: false,
    ...extra,
  };
}

/** DialogAlias's rows, as the view lays them out (labels and help in English, as written). */
function dialog(t: (text: string) => string): FormDefinition {
  return {
    advanced: false,
    help: true,
    sections: [
      {
        type: false,
        children: [
          input("enabled", "checkbox", t("Enabled")),
          input("name", "text", t("Name"), {
            help: t(
              "The name must start with a letter or single underscore, be less than 32 characters and only consist of alphanumeric characters or underscores. Aliases can be nested using this name.",
            ),
          }),
          input("type", "dropdown", t("Type")),
          input("proto", "select_multiple", t("IPv4, IPv6")),
          input("categories", "select_multiple", t("Categories"), {
            style: "tokenize",
            help: t(
              "For grouping purposes you may select multiple groups here to organize items.",
            ),
          }),
          input("updatefreq", "text", t("Refresh Frequency"), {
            help: t(
              "The frequency that the list will be refreshed, in days + hours, so 1 day and 8 hours means the alias will be refreshed after 32 hours. When empty the types defaults will be used, which could also be single shot",
            ),
          }),
          input("content", "select_multiple", t("Content"), {
            style: "tokenize",
            allownew: "true",
            separator: "#10",
          }),
          input("path_expression", "text", t("Path expression"), {
            help: t(
              "Simplified expression to select a field inside a container, a dot [.] is used as field separator (e.g. container.fieldname). Expressions using the jq language are also supported.",
            ),
          }),
          input("authtype", "dropdown", t("Authorization"), {
            help: t(
              "If the remote server enforces authorization, you can specify the authorization type here.",
            ),
          }),
          input("username", "text", t("Username")),
          input("password", "password", t("Password")),
          input("interface", "dropdown", t("Interface"), {
            help: t("Select the interface for the V6 dynamic IP"),
          }),
          input("counters", "checkbox", t("Statistics"), {
            help: t("Maintain a set of counters for each table entry"),
          }),
          input("expire", "text", t("Expire"), {
            help: t(
              "Time in seconds after which addresses are purged from the alias when not being used.",
            ),
          }),
          input("description", "text", t("Description"), {
            help: t(
              "You may enter a description here for your reference (not parsed).",
            ),
          }),
        ],
      },
    ],
  };
}

function column(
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

/** The grid's columns, as the view's table head lists them. */
function grid(t: (text: string) => string): FormGrid {
  const numeric = (id: string, label: string, visible = true) =>
    column(id, t(label), {
      type: "numeric",
      visible: visible ? "true" : "false",
    });
  return {
    edit_dialog_id: "DialogAlias",
    table_id: "grid-aliases",
    fields: [
      column("uuid", t("ID"), { visible: "false", identifier: "true" }),
      column("enabled", t("Enabled"), { formatter: "rowtoggle", width: "6em" }),
      column("name", t("Name"), { formatter: "name", width: "20em" }),
      column("type", t("Type"), { width: "12em" }),
      column("description", t("Description")),
      column("content", t("Content"), { formatter: "alias_content" }),
      column("expire", t("Expire")),
      column("current_items", t("Loaded#")),
      column("last_updated", t("Last updated"), {
        formatter: "timestamp",
        width: "150",
      }),
      numeric("eval_nomatch", "Unmatched", false),
      numeric("eval_match", "Matched"),
      numeric("in_block_p", "In block pkt"),
      numeric("in_block_b", "In block bytes", false),
      numeric("in_pass_p", "In pass pkt"),
      numeric("in_pass_b", "In pass bytes", false),
      numeric("out_block_p", "Out block pkt", false),
      numeric("out_block_b", "Out block bytes", false),
      numeric("out_pass_p", "Out pass pkt", false),
      numeric("out_pass_b", "Out pass bytes", false),
    ],
  };
}

const first = (value: FieldValue | undefined) =>
  Array.isArray(value)
    ? (value[0] ?? "")
    : typeof value === "string"
      ? value
      : "";

/** A cell's value as text: text and numbers as they are, anything else empty. */
const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

const list = (value: FieldValue | undefined) =>
  Array.isArray(value) ? value : [];

/** The rows `#alias.type`'s change handler shows for each type. */
const SHOWN_FOR: Record<string, string[]> = {
  "alias.updatefreq": ["urljson", "urltable", "host"],
  "alias.authtype": ["urljson", "urltable", "host", "url"],
  "alias.path_expression": ["urljson"],
  "alias.interface": ["dynipv6host"],
  "alias.expire": ["external"],
};

/** Fields drawn inside another's row: the protocols beside the type, the credentials
 * under the authorization. */
const INSIDE = new Set(["alias.proto", "alias.username", "alias.password"]);

const shown: Shown = (field, values) => {
  if (!("id" in field)) return true;
  if (INSIDE.has(field.id)) return false;
  const type = first(values["alias.type"]);
  if (field.id === "alias.counters") return type !== "port";
  const types = SHOWN_FOR[field.id];
  return types === undefined || types.includes(type);
};

/** A multiple select of `options`, its selection kept apart by `name`. */
function Picker({
  name,
  options,
  selected,
  onChange,
}: {
  name: string;
  options: [string, string][];
  selected: string[];
  onChange: (selected: string[]) => void;
}) {
  return (
    <FormControl fullWidth size="small">
      <NativeSelect
        value={selected.filter((value) =>
          options.some(([key]) => key === value),
        )}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          onChange(
            [...event.target.selectedOptions].map((option) => option.value),
          )
        }
        input={<OutlinedInput />}
        inputProps={{ multiple: true, "aria-label": name }}
      >
        {options.map(([value, label]) => (
          <option key={value} value={value}>
            {label}
          </option>
        ))}
      </NativeSelect>
    </FormControl>
  );
}

/** The content as the type wants it picked. */
function Content({
  props,
  countries,
  networks,
  groups,
}: {
  props: Parameters<FieldRenderer>[0];
  countries: Countries;
  networks: Named;
  groups: Named;
}) {
  const t = useTranslations();
  const { field, value, model, error, onChange } = props;
  const type = first(model.values["alias.type"]);
  const selected = list(value);
  const set = (next: string[]) => onChange(field.id, next);
  let picker: ReactNode = null;
  if (type === "geoip") {
    const regions = [
      ...new Set(
        Object.values(countries)
          .map((country) => country.region)
          .filter((region): region is string => region !== null),
      ),
    ].sort();
    const inRegion = (region: string): [string, string][] =>
      Object.entries(countries)
        .filter(([, country]) => country.region === region)
        .map(([code, country]) => [code, country.name]);
    picker = (
      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell>{t("Region")}</TableCell>
            <TableCell>{t("Countries")}</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {regions.map((region) => {
            const options = inRegion(region);
            const codes = options.map(([code]) => code);
            const here = selected.filter((code) => codes.includes(code));
            return (
              <TableRow key={region}>
                <TableCell>{region}</TableCell>
                <TableCell>
                  <Picker
                    name={region}
                    options={options}
                    selected={here}
                    onChange={(picked) =>
                      set([
                        ...selected.filter((code) => !codes.includes(code)),
                        ...picked,
                      ])
                    }
                  />
                  {here.length > 0 && (
                    <Typography variant="caption" sx={{ fontStyle: "italic" }}>
                      {t("%s out of %s selected")
                        .replace("%s", String(here.length))
                        .replace("%s", String(options.length))}
                    </Typography>
                  )}
                </TableCell>
              </TableRow>
            );
          })}
        </TableBody>
      </Table>
    );
  } else if (type === "networkgroup" || type === "authgroup") {
    const source = type === "networkgroup" ? networks : groups;
    picker = (
      <Picker
        name={type === "networkgroup" ? t("Network aliases") : t("Groups")}
        options={Object.entries(source).map(([key, item]) => [key, item.name])}
        selected={selected}
        onChange={set}
      />
    );
  }
  if (picker === null)
    return (
      <Field
        field={field}
        value={value}
        options={model.options[field.id]}
        error={error}
        showHelp={false}
        onChange={(changed) => onChange(field.id, changed)}
      />
    );
  return (
    <Box>
      <Typography variant="caption" color="text.secondary">
        {field.label}
      </Typography>
      {picker}
    </Box>
  );
}

/** The type, the protocols beside it for a GeoIP or ASN alias. */
function TypeRow({ props }: { props: Parameters<FieldRenderer>[0] }) {
  const t = useTranslations();
  const { field, value, model, error, onChange } = props;
  const type = first(value);
  return (
    <Stack direction="row" spacing={1}>
      <Field
        field={field}
        value={value}
        options={model.options[field.id]}
        error={error}
        showHelp={false}
        onChange={(changed) => onChange(field.id, changed)}
      />
      {(type === "geoip" || type === "asn") && (
        <Picker
          name={t("IPv4, IPv6")}
          options={(model.options["alias.proto"] ?? []).map((option) => [
            option.value,
            option.label,
          ])}
          selected={list(model.values["alias.proto"])}
          onChange={(picked) => onChange("alias.proto", picked)}
        />
      )}
    </Stack>
  );
}

/** `updatefreq` in days, as the view splits it into days and hours. */
function Frequency({ props }: { props: Parameters<FieldRenderer>[0] }) {
  const t = useTranslations();
  const { field, value, onChange } = props;
  const stored = typeof value === "string" ? value : "";
  const [days, setDays] = useState(() =>
    stored === "" ? "" : String(parseInt(stored, 10)),
  );
  const [hours, setHours] = useState(() =>
    stored === ""
      ? ""
      : ((parseFloat(stored) - parseInt(stored, 10)) * 24).toFixed(2),
  );
  const update = (nextDays: string, nextHours: string) => {
    let frequency = 0;
    if (nextDays.trim() !== "") frequency = parseFloat(nextDays);
    if (nextHours.trim() !== "") frequency += parseFloat(nextHours) / 24;
    onChange(field.id, frequency !== 0 ? String(frequency) : "");
  };
  return (
    <Box>
      <Typography variant="body2">{field.label}</Typography>
      <Stack direction="row" spacing={1}>
        <TextField
          size="small"
          label={t("Days")}
          value={days}
          onChange={(event) => {
            setDays(event.target.value);
            update(event.target.value, hours);
          }}
        />
        <TextField
          size="small"
          label={t("Hours")}
          value={hours}
          onChange={(event) => {
            setHours(event.target.value);
            update(days, event.target.value);
          }}
        />
      </Stack>
    </Box>
  );
}

/** The authorization type, with the credentials it asks for. */
function Authorization({ props }: { props: Parameters<FieldRenderer>[0] }) {
  const t = useTranslations();
  const { field, value, model, error, onChange } = props;
  const kind = first(value);
  const user =
    typeof model.values["alias.username"] === "string"
      ? model.values["alias.username"]
      : "";
  const secret =
    typeof model.values["alias.password"] === "string"
      ? model.values["alias.password"]
      : "";
  const placeholders: Record<string, [string | null, string]> = {
    Basic: [t("Username"), t("Password")],
    Bearer: [null, t("API token")],
    Header: [t("HTTP Header"), t("API token")],
  };
  const [userLabel, secretLabel] = placeholders[kind] ?? [null, ""];
  return (
    <Stack spacing={1}>
      <Field
        field={field}
        value={value}
        options={model.options[field.id]}
        error={error}
        showHelp={false}
        onChange={(changed) => onChange(field.id, changed)}
      />
      {userLabel !== null && (
        <TextField
          size="small"
          label={userLabel}
          value={user}
          onChange={(event) => onChange("alias.username", event.target.value)}
        />
      )}
      {placeholders[kind] !== undefined && (
        <TextField
          size="small"
          type="password"
          autoComplete="new-password"
          label={secretLabel}
          value={secret}
          onChange={(event) => onChange("alias.password", event.target.value)}
        />
      )}
    </Stack>
  );
}

/** `getUrlHash(key)`: the value after `key=` in the hash, past a tab name before `&`. */
function urlHash(key: string): string {
  const hash = window.location.hash.slice(1);
  const at = hash.indexOf("&");
  const action = at === -1 ? hash : hash.slice(at + 1);
  if (!action.includes("=")) return "";
  const [prefix, raw] = action.split("=");
  return prefix === key && raw ? decodeURIComponent(raw.trim()) : "";
}

/** `get_aliases_stat()`: how full pf's tables are, as the bar beside the service status. */
function TableSize({ reload }: { reload: number }) {
  const t = useTranslations();
  const [size, setSize] = useState<{ used: number; size: number }>();
  // Read again on each reload of the page's lists.
  const [request] = useRequest({ path: `${API}get_table_size`, reload });
  useEffect(() => {
    call<{ used: number; size: number }>("GET", request.path).then(
      setSize,
      () => undefined,
    );
  }, [request]);
  const percent = size ? Math.round((100 * size.used) / size.size) : 0;
  const colour =
    percent > 50 ? "orangered" : percent > 30 ? "yellowgreen" : "greenyellow";
  return (
    <Box
      title={t("Current Tables Entries/Firewall Maximum Table Entries")}
      sx={{ position: "relative", border: 1, borderColor: "divider" }}
    >
      <Box sx={{ width: `${String(percent)}%`, bgcolor: colour, height: 20 }} />
      <Typography
        variant="caption"
        sx={{ position: "absolute", inset: 0, textAlign: "center" }}
      >
        {size
          ? `${String(percent)}% (${String(size.used)}/${String(size.size)})`
          : t("loading data..")}
      </Typography>
    </Box>
  );
}

/** The GeoIP settings form, its save given to the page's Apply (`onPreAction`). */
function GeoipSettings({
  form,
  savingRef,
}: {
  form: FormDefinition;
  savingRef: RefObject<(() => Promise<boolean>) | undefined>;
}) {
  const { body, save } = useModelForm(
    form,
    `${API}get_geo_ip`,
    `${API}set_geo_ip`,
  );
  useEffect(() => {
    savingRef.current = save;
  });
  return body;
}

/** The Actions tab's update buttons (SimpleActionButton). */
function UpdateButton({ action, label }: { action: string; label: string }) {
  const t = useTranslations();
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();
  return (
    <>
      <Button
        variant="contained"
        disabled={busy}
        onClick={() => {
          setBusy(true);
          setFailure(undefined);
          call("POST", `${API}update/${action}`, {}).then(
            () => setBusy(false),
            (error: unknown) => {
              setBusy(false);
              setFailure(describe(error));
            },
          );
        }}
      >
        {label}
      </Button>
      {failure && (
        <Alert severity="error">
          {t(
            action === "geoip"
              ? "Error updating GeoIP"
              : "Error updating bogons",
          )}
          : {failure}
        </Alert>
      )}
    </>
  );
}

/** The import dialog: a JSON file posted as `data`, the refusals listed by source. */
function ImportDialog({
  onClose,
  onImported,
}: {
  onClose: () => void;
  onImported: () => void;
}) {
  const t = useTranslations();
  const [file, setFile] = useState<File>();
  const [messages, setMessages] = useState<[string, string][]>();
  const upload = async () => {
    setMessages(undefined);
    if (!file) return;
    let data: unknown;
    try {
      data = JSON.parse(await file.text()) as unknown;
    } catch (error: unknown) {
      setMessages([["*", String(error)]]);
      return;
    }
    const answer = await call<{ validations?: Record<string, string> }>(
      "POST",
      `${API}import`,
      { data },
    );
    if (answer.validations !== undefined)
      setMessages(Object.entries(answer.validations));
    else {
      onImported();
      onClose();
    }
  };
  return (
    <Dialog open onClose={onClose} aria-labelledby="import-aliases">
      <DialogTitle id="import-aliases">{t("Import aliases")}</DialogTitle>
      <DialogContent>
        <input
          type="file"
          aria-label={t("Import file")}
          onChange={(event) => setFile(event.target.files?.[0])}
        />
        {messages && (
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell>{t("source")}</TableCell>
                <TableCell>{t("message")}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {messages.map(([source, message]) => (
                <TableRow key={source}>
                  <TableCell>{source}</TableCell>
                  <TableCell>{message}</TableCell>
                </TableRow>
              ))}
            </TableBody>
            <TableFooter>
              <TableRow>
                <TableCell colSpan={2}>
                  {t(
                    "Please note that none of the aliases provided are imported due to the errors above",
                  )}
                </TableCell>
              </TableRow>
            </TableFooter>
          </Table>
        )}
      </DialogContent>
      <DialogActions>
        <Button aria-label={t("Import")} onClick={() => void upload()}>
          {t("Import")}
        </Button>
        <Button onClick={onClose}>{t("Close")}</Button>
      </DialogActions>
    </Dialog>
  );
}

const TABS = ["aliases", "geoip", "actions"] as const;

export function FirewallAlias() {
  const t = useTranslations();
  // Stock's filters sit side by side; on a phone they stack, so neither widens the page.
  const phone = !useMediaQuery(useTheme().breakpoints.up("sm"), {
    defaultMatches: true,
    noSsr: true,
  });
  const [types, setTypes] = useState<string[]>([]);
  // The categories kept from the last visit draw the page at once (they colour the rows'
  // dots and fill the filter); the fresh answer below replaces them. The edit dialog's own
  // category choices come from its get_item, never from these.
  const [categories, setCategories] = useState<Category[] | undefined>(() => {
    const kept = peek<CategoryList>("POST", `${API}list_categories`, {});
    return kept && (kept.rows ?? []);
  });
  const [chosen, setChosen] = useState<string[]>([]);
  const [countries, setCountries] = useState<Countries>({});
  const [networks, setNetworks] = useState<Named>({});
  const [groups, setGroups] = useState<Named>({});
  // `triggerEditFor: getUrlHash('edit')` (26.7.10, for the rule grids' alias links).
  const [open] = useState<string | undefined>(
    () => urlHash("edit") || undefined,
  );
  const [reload, setReload] = useState(0);
  const [failure, setFailure] = useState<string>();
  const [tab, setTab] = useState<(typeof TABS)[number]>(() => {
    // the tab's name, before any `&edit=…`
    const hash = window.location.hash.slice(1).split("&")[0] ?? "";
    return (TABS as readonly string[]).includes(hash)
      ? (hash as (typeof TABS)[number])
      : "aliases";
  });
  const [notice, setNotice] = useState(false);
  const [importing, setImporting] = useState(false);
  const [selection, setSelection] = useState<string[]>([]);
  // The filters added to the grid's request, as alias.volt's requestHandler adds them. One
  // handler while the filters stay: a new one is a new search, and each selection (and the
  // one each reload clears) re-renders the page.
  const withFilters = useCallback(
    (request: SearchRequest) => ({
      ...request,
      ...(types.length > 0 ? { type: types } : {}),
      ...(chosen.length > 0 ? { category: chosen } : {}),
    }),
    [types, chosen],
  );
  const [applying, setApplying] = useState(false);
  const saving = useRef<() => Promise<boolean>>(undefined);
  const geoipForm = useForm("OPNsense", "Firewall", "geoIPSettings");

  // loadSettings(): a GeoIP alias without a source to fetch from gets the page's notice.
  useEffect(() => {
    call<{
      alias?: {
        geoip?: {
          usages?: number;
          subscription?: boolean;
          address_count?: number;
        };
      };
    }>("GET", `${API}get_geo_ip`).then(
      (found) => {
        const geoip = found.alias?.geoip;
        if (geoip?.usages && !geoip.subscription && !geoip.address_count)
          setNotice(true);
      },
      () => undefined,
    );
  }, []);

  // The dialog's choices, read again on each reload.
  const [lists] = useRequest({
    categories: `${API}list_categories`,
    countries: `${API}list_countries`,
    groups: `${API}list_user_groups`,
    networks: `${API}list_network_aliases`,
    reload,
  });
  useEffect(() => {
    const failed = (error: unknown) =>
      setFailure(error instanceof Error ? error.message : String(error));
    call<CategoryList>("POST", lists.categories, {}).then(
      (found) => setCategories(found.rows ?? []),
      failed,
    );
    call<Countries>("GET", lists.countries).then(setCountries, failed);
    call<Named>("GET", lists.groups).then(setGroups, failed);
    call<Named>("GET", lists.networks).then(setNetworks, failed);
  }, [lists]);

  if (failure) return <Alert severity="error">{failure}</Alert>;
  if (!categories) return <LinearProgress />;

  const dynamic = (row: Row) =>
    typeof row.uuid === "string" && !row.uuid.includes("-");
  const formatters = {
    name: (row: Row) => {
      const ids = Array.isArray(row.categories_uuid) ? row.categories_uuid : [];
      return (
        <>
          {text(row.name)}
          {ids.map((id) => {
            const category = categories.find((found) => found.uuid === id);
            if (!category || category.used === 0) return null;
            return (
              <Box
                key={String(id)}
                component="span"
                title={category.name}
                sx={{
                  ml: 0.5,
                  display: "inline-block",
                  width: 10,
                  height: 10,
                  borderRadius: "50%",
                  bgcolor: `#${category.color || "31708f"}`,
                }}
              />
            );
          })}
        </>
      );
    },
    timestamp: (row: Row, at: GridColumn) => {
      const stamp = row[at["column-id"]];
      return typeof stamp === "string" && stamp.includes(".")
        ? (stamp.split(".")[0] ?? "").replace("T", " ")
        : text(stamp);
    },
    alias_content: (row: Row, at: GridColumn) =>
      ["internal", "external", "authgroup"].includes(String(row.type)) ? (
        <span>
          <ShuffleIcon fontSize="inherit" /> {t("dynamic")}
        </span>
      ) : (
        text(row[at["column-id"]])
      ),
  };
  const content: FieldRenderer = (props) => (
    <Content
      props={props}
      countries={countries}
      networks={networks}
      groups={groups}
    />
  );
  const filters = (
    <Stack direction={phone ? "column" : "row"} spacing={1}>
      <FormControl size="small" sx={{ minWidth: 200 }}>
        <InputLabel shrink htmlFor="type_filter">
          {t("Filter type")}
        </InputLabel>
        <NativeSelect
          value={types}
          onChange={(event: ChangeEvent<HTMLSelectElement>) => {
            setTypes(
              [...event.target.selectedOptions].map((option) => option.value),
            );
            setReload((count) => count + 1);
          }}
          input={<OutlinedInput label={t("Filter type")} notched />}
          inputProps={{ id: "type_filter", multiple: true }}
        >
          {TYPES.map(([value, label]) => (
            <option key={value} value={value}>
              {t(label)}
            </option>
          ))}
        </NativeSelect>
      </FormControl>
      <FormControl size="small" sx={{ minWidth: 200 }}>
        <InputLabel shrink htmlFor="category_filter">
          {t("Categories")}
        </InputLabel>
        <NativeSelect
          value={chosen}
          onChange={(event: ChangeEvent<HTMLSelectElement>) => {
            setChosen(
              [...event.target.selectedOptions].map((option) => option.value),
            );
            setReload((count) => count + 1);
          }}
          input={<OutlinedInput label={t("Categories")} notched />}
          inputProps={{ id: "category_filter", multiple: true }}
        >
          {categories.map((category) => (
            <option key={category.uuid} value={category.uuid}>
              {category.used > 0
                ? `${category.name} (${String(category.used)})`
                : category.name}
            </option>
          ))}
        </NativeSelect>
      </FormControl>
    </Stack>
  );
  const exported = () => {
    call<{ aliases?: unknown }>(
      "POST",
      `${API}export`,
      selection.length > 0 ? { ids: selection } : {},
    ).then(
      (data) => {
        if (data.aliases)
          download(JSON.stringify(data, null, 2), "aliases.json");
      },
      (error: unknown) => setFailure(describe(error)),
    );
  };
  const apply = async () => {
    setApplying(true);
    try {
      if (saving.current && !(await saving.current())) return;
      await call("POST", `${API}reconfigure`, {});
      setReload((count) => count + 1);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setApplying(false);
    }
  };
  return (
    <Stack spacing={2}>
      <TableSize reload={reload} />
      <Tabs
        value={tab}
        onChange={(_, chosen: (typeof TABS)[number]) => {
          setTab(chosen);
          window.history.pushState(null, "", `#${chosen}`);
        }}
      >
        <Tab value="aliases" label={t("Aliases")} />
        <Tab value="geoip" label={t("GeoIP settings")} />
        <Tab value="actions" label={t("Actions")} />
      </Tabs>
      <Box hidden={tab !== "aliases"}>
        <Stack spacing={2}>
          {filters}
          <ModelGrid
            grid={grid(t)}
            dialog={dialog(t)}
            title={t("Edit Alias")}
            open={open}
            shown={shown}
            renderers={{
              "alias.type": (props) => <TypeRow props={props} />,
              "alias.content": content,
              "alias.updatefreq": (props) => <Frequency props={props} />,
              "alias.authtype": (props) => <Authorization props={props} />,
            }}
            formatters={formatters}
            commands={(row) => (dynamic(row) ? [] : ["edit", "copy", "delete"])}
            requestHandler={withFilters}
            reload={reload}
            onSaved={() => setReload((count) => count + 1)}
            onSelect={setSelection}
            actions={
              <>
                <Button
                  size="small"
                  aria-label={t("download")}
                  title={t("download")}
                  onClick={exported}
                >
                  {t("download")}
                </Button>
                <Button
                  size="small"
                  aria-label={t("upload")}
                  title={t("upload")}
                  onClick={() => setImporting(true)}
                >
                  {t("upload")}
                </Button>
              </>
            }
            endpoints={{
              search: `${API}search_item`,
              get: `${API}get_item/`,
              set: `${API}set_item/`,
              add: `${API}add_item/`,
              del: `${API}del_item/`,
              toggle: `${API}toggle_item/`,
            }}
          />
        </Stack>
      </Box>
      <Box hidden={tab !== "geoip"}>
        {geoipForm instanceof Error ? (
          <Alert severity="error">{geoipForm.message}</Alert>
        ) : geoipForm ? (
          <GeoipSettings form={geoipForm} savingRef={saving} />
        ) : (
          <LinearProgress />
        )}
      </Box>
      <Box hidden={tab !== "actions"}>
        <Stack direction="row" spacing={1}>
          <UpdateButton action="geoip" label={t("Update GeoIP")} />
          <UpdateButton action="bogons" label={t("Update bogons")} />
        </Stack>
      </Box>
      <Box>
        <Button
          variant="contained"
          disabled={applying}
          onClick={() => void apply()}
        >
          {t("Apply")}
        </Button>
      </Box>
      {importing && (
        <ImportDialog
          onClose={() => setImporting(false)}
          onImported={() => setReload((count) => count + 1)}
        />
      )}
      <Dialog
        open={notice}
        onClose={() => setNotice(false)}
        aria-labelledby="geoip-notice"
      >
        <DialogTitle id="geoip-notice">{t("GeoIP")}</DialogTitle>
        <DialogContent>
          {t(
            "In order to use GeoIP, you need to configure a source in the GeoIP settings tab",
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setNotice(false)}>{t("Close")}</Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
