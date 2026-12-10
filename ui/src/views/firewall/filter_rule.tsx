// views/OPNsense/Firewall/filter_rule.volt: Firewall: Rules. The rules of the interface
// picked (`get_interface_list`: Floating, Groups, Interfaces, All rules; from the page's
// `#interface=` at first, each pick put back in it), filtered by category, under their
// type's bucket (automatic, floating, group, interface; the picked type's open), optionally
// in a folder per category. Inspect adds the rule statistics. Each rule's commands: move
// the one selected rule before it, the log flag, edit, clone, delete, and its log entries;
// the automatic and legacy rules only link to their log and their source. A new rule takes
// the picked interface and categories. Import and export CSV, and Apply.
import AutoFixIcon from "@mui/icons-material/AutoFixHigh";
import FolderIcon from "@mui/icons-material/Folder";
import GroupIcon from "@mui/icons-material/AccountTree";
import LanIcon from "@mui/icons-material/Lan";
import LayersIcon from "@mui/icons-material/Layers";
import LinkIcon from "@mui/icons-material/Link";
import MoveIcon from "@mui/icons-material/West";
import WarningIcon from "@mui/icons-material/WarningAmber";
import NotificationsIcon from "@mui/icons-material/Notifications";
import NotificationsOffIcon from "@mui/icons-material/NotificationsOff";
import RefreshIcon from "@mui/icons-material/Refresh";
import SearchIcon from "@mui/icons-material/Search";
import ExpandIcon from "@mui/icons-material/UnfoldMore";
import VisibilityIcon from "@mui/icons-material/Visibility";
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControl from "@mui/material/FormControl";
import IconButton from "@mui/material/IconButton";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Stack from "@mui/material/Stack";
import Tooltip from "@mui/material/Tooltip";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ChangeEvent,
  type ReactNode,
} from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import type { Shown } from "../../forms/FormBody";
import { useSelectOptions } from "../../forms/NetworkSelect";
import type { FieldValue, GridColumn } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { CsvImportDialog } from "../../grid/CsvImportDialog";
import { byteFormat, ModelGrid } from "../../grid/ModelGrid";
import type { Row, SearchRequest } from "../../grid/search";
import {
  asBucket,
  BucketRow,
  ruleTree,
  treeRows,
  type RuleType,
} from "../../grid/TreeGrid";
import { useTranslations } from "../../i18n";
import {
  aliasCell,
  CategoryTags,
  hashParam,
  isRule,
  selectorRenderers,
  text,
  type Category,
  type CategoryColor,
} from "./rules_common";

const API = "/api/firewall/filter/";

interface PickerItem {
  value: string;
  label: string;
  type: string;
}

type Picker = Record<string, { label: string; items: PickerItem[] }>;

/** Bootstrap's text colours, as the stock icons use them: text-warning, text-muted,
 * text-success, text-danger and text-info. */
const WARNING = "#f0ad4e";
const MUTED = "#999";
const SUCCESS = "#5cb85c";
const DANGER = "#d9534f";
const INFO = "#5bc0de";

/** A rule's type: the first digit of its `sort_order` (as the stock page reads it). */
const typeOf = (row: Row) => Number(text(row.sort_order).charAt(0));
/** A rule on an interface that no longer exists (26.7.10's 600000 group). */
const defunct = (row: Row) => typeOf(row) === 6;

/** The page's own `#interface=`. */
function hashInterface(): string | null {
  const found = new URLSearchParams(window.location.hash.slice(1)).get(
    "interface",
  );
  return found === null || found === "" ? null : found;
}

/** A per-viewer setting kept in the browser, off when it can't be read. */
function stored(key: string): boolean {
  try {
    return window.localStorage.getItem(key) === "1";
  } catch {
    return false;
  }
}

function store(key: string, on: boolean) {
  try {
    window.localStorage.setItem(key, on ? "1" : "0");
  } catch {
    // a per-viewer convenience only
  }
}

/** The advanced fields' ids, as `getAdvancedIds()` lists them for the mode icon (26.7.10:
 * `statetype` always, `interfacenot` and `received-on-not` never). */
export function advancedIds(form: {
  sections: { children: { id: string; advanced: unknown }[] }[];
}) {
  const ids = ["icmptype", "icmp6type", "statetype"];
  const exclude = ["sequence", "sort_order", "interfacenot", "received-on-not"];
  for (const section of form.sections)
    for (const field of section.children) {
      // a section header has no id
      const id =
        (typeof field.id === "string" ? field.id : "").split(".").at(-1) ?? "";
      if (
        (field.advanced === "true" || field.advanced === true) &&
        id &&
        !exclude.includes(id) &&
        !ids.includes(id)
      )
        ids.push(id);
    }
  return ids;
}

export function FirewallFilter() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Firewall", "dialogFilterRule");
  const grid = useFormGrid(
    "OPNsense",
    "Firewall",
    "dialogFilterRule",
    "dialogFilterRule",
  );
  const { networks, ports } = useSelectOptions(API);
  const [picker, setPicker] = useState<Picker>();
  // What the search asks for, and what the picker shows: the hash's interface is searched
  // for first even when the picker has no such item, which then shows All rules (as the
  // stock selectpicker falls back to `__any` without searching again).
  const [searchedInterface, setSearchedInterface] = useState<string>(
    () => hashInterface() ?? "__any",
  );
  const [selectedInterface, setSelectedInterface] = useState(searchedInterface);
  const [categories, setCategories] = useState<Category[]>([]);
  const [filter, setFilter] = useState<string[]>([]);
  const [inspect, setInspect] = useState(() => stored("firewall_rule_inspect"));
  const [byCategory, setByCategory] = useState(() =>
    stored("firewall_rule_tree"),
  );
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const [selected, setSelected] = useState<string[]>([]);
  const [reload, setReload] = useState(0);
  const [importing, setImporting] = useState(false);
  const [applying, setApplying] = useState(false);
  const [failure, setFailure] = useState<string>();
  const [warning, setWarning] = useState<{ title: string; message: string }>();
  // `initialSearchPhrase: getUrlHash('search')`
  const [initialPhrase] = useState(() => hashParam("search"));
  // The banner for an interface without rules shows only while nothing is searched for.
  const [phrase, setPhrase] = useState(initialPhrase);
  const [answered, setAnswered] = useState<Row[]>();
  const selectedRef = useRef(selectedInterface);
  useEffect(() => {
    selectedRef.current = selectedInterface;
  }, [selectedInterface]);

  const loadCategories = useCallback(
    () =>
      call<{ rows?: Category[] }>("GET", `${API}list_categories`).then(
        (found) => setCategories(found.rows ?? []),
        () => undefined,
      ),
    [],
  );
  const loadPicker = useCallback(
    () =>
      call<Picker>("GET", `${API}get_interface_list`).then(
        (found) => {
          setPicker(found);
          const listed = Object.values(found).some((section) =>
            section.items.some((item) => item.value === selectedRef.current),
          );
          if (!listed) setSelectedInterface("__any");
        },
        () => undefined,
      ),
    [],
  );
  useEffect(() => {
    void loadCategories();
    void loadPicker();
  }, [loadCategories, loadPicker]);

  // The picked item's section: floating, groups, interfaces or any.
  const groupType =
    Object.entries(picker ?? {}).find(([, section]) =>
      section.items.some((item) => item.value === selectedInterface),
    )?.[0] ?? null;

  const types: (RuleType & { groupType: string | null })[] = [
    {
      idx: 0,
      uuid: "auto0",
      label: t("Automatically generated rules"),
      expanded: false,
      groupType: null,
      icon: <AutoFixIcon fontSize="small" />,
    },
    {
      idx: 2,
      uuid: "floating",
      label: t("Floating rules"),
      expanded: false,
      groupType: "floating",
      icon: <LayersIcon fontSize="small" />,
    },
    {
      idx: 3,
      uuid: "group",
      label: t("Group rules"),
      expanded: false,
      groupType: "groups",
      icon: <GroupIcon fontSize="small" />,
    },
    {
      idx: 4,
      uuid: "interface",
      label: t("Interface rules"),
      expanded: false,
      groupType: "interfaces",
      icon: <LanIcon fontSize="small" />,
    },
    {
      idx: 5,
      uuid: "auto1",
      label: t("Automatically generated rules"),
      expanded: false,
      groupType: null,
      icon: <AutoFixIcon fontSize="small" />,
    },
    // 26.7.10: rules on an interface that no longer exists, not processed.
    {
      idx: 6,
      uuid: "defunct",
      label: t("Defunct rules"),
      expanded: false,
      groupType: null,
      icon: <WarningIcon fontSize="small" />,
    },
  ];
  // The picked type's bucket opens (every one but the automatic for All rules); a pick of
  // another type folds what was opened by hand.
  const [openedFor, setOpenedFor] = useState(groupType);
  if (openedFor !== groupType) {
    setOpenedFor(groupType);
    setOpen({});
  }
  const isOpen = (uuid: string) => {
    if (uuid in open) return open[uuid] ?? false;
    const type = types.find((found) => found.uuid === uuid);
    if (!type || type.groupType === null) return false;
    return type.groupType === groupType || groupType === "any";
  };

  const requestHandler = useCallback(
    (request: SearchRequest) => {
      const sent: Record<string, unknown> = { ...request };
      if (filter.length > 0) sent.category = filter;
      if (searchedInterface === "__floating") sent.interface = "";
      else if (searchedInterface !== "__any")
        sent.interface = searchedInterface;
      if (inspect) sent.show_all = true;
      return sent;
    },
    [filter, searchedInterface, inspect],
  );

  const addDefaults = useMemo(() => {
    const defaults: Record<string, FieldValue> = {};
    if (selectedInterface && !selectedInterface.startsWith("__"))
      defaults["rule.interface"] = [selectedInterface];
    if (filter.length > 0) defaults["rule.categories"] = filter;
    return defaults;
  }, [selectedInterface, filter]);

  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;

  const advanced = advancedIds(dialog);
  const columnLabels = Object.fromEntries(
    grid.fields.map((column) => [column["column-id"], column.label]),
  );
  // 26.7.10's header formatters: the rule's interface as "Rule", where it was received as
  // "Origin".
  const headers: Record<string, string> = {
    interface: t("Rule"),
    "received-on": t("Origin"),
  };
  const shownGrid = {
    ...grid,
    fields: grid.fields
      .filter((column) => inspect || column["column-id"] !== "statistics")
      .map((column) => {
        const header = headers[column["column-id"]];
        return header ? { ...column, label: header } : column;
      }),
  };

  const shown: Shown = (field, values) => {
    const style = typeof field.style === "string" ? field.style : "";
    if (!style.includes("rule_protocol")) return true;
    const protocol = values["rule.protocol"];
    const picked = Array.isArray(protocol)
      ? (protocol[0] ?? "")
      : String(protocol ?? "");
    return style.split(" ").includes(`protocol_${picked.toLowerCase()}`);
  };

  const pick = (value: string) => {
    setSelectedInterface(value);
    setSearchedInterface(value);
    window.history.replaceState(
      null,
      "",
      `#interface=${encodeURIComponent(value)}`,
    );
  };

  // 26.7.10: the selected rules, in the order they were picked, moved before the target in
  // one request; the server refuses what it can't do.
  const move = (target: string) => {
    if (selected.length === 0) {
      setWarning({
        title: t("Selection Error"),
        message: t("Please select at least one rule to move."),
      });
      return;
    }
    call<{ status?: string }>(
      "POST",
      `${API}move_rule_before/${selected.join(",")}/${target}`,
      {},
    ).then(
      (answer) => {
        if (answer.status === "ok") setReload((count) => count + 1);
      },
      (error: unknown) =>
        setWarning({ title: t("Request Failed"), message: describe(error) }),
    );
  };
  const moveTitle =
    selected.length === 0
      ? t("Select rules to move before this rule")
      : t("Move %s rule(s) before this rule in selection order").replace(
          "%s",
          String(selected.length),
        );

  // "Enable/Disable logging for selected": the selection in batches of 40, as the grid's
  // `command_toggle_selected` posts them.
  const logSelected = (on: boolean) => {
    const uuids = selected.filter((uuid) => uuid.includes("-"));
    const batches: string[][] = [];
    for (let at = 0; at < uuids.length; at += 40)
      batches.push(uuids.slice(at, at + 40));
    void Promise.all(
      batches.map((batch) =>
        call<unknown>(
          "POST",
          `${API}toggle_rule_log/${batch.join(",")}/${on ? "1" : "0"}`,
          {},
        ),
      ),
    ).then(
      () => setReload((count) => count + 1),
      (error: unknown) =>
        setWarning({ title: t("Request Failed"), message: describe(error) }),
    );
  };

  const toggleLog = (row: Row) => {
    const log = text(row.log) === "1" ? "0" : "1";
    call<{ status?: string }>(
      "POST",
      `${API}toggle_rule_log/${text(row.uuid)}/${log}`,
      {},
    ).then(
      (answer) => {
        if (answer.status === "ok") setReload((count) => count + 1);
      },
      (error: unknown) =>
        setWarning({ title: t("Request Failed"), message: describe(error) }),
    );
  };

  const apply = async () => {
    setApplying(true);
    setFailure(undefined);
    try {
      await call<unknown>("POST", `${API}apply`, {});
      await Promise.all([loadCategories(), loadPicker()]);
      setReload((count) => count + 1);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setApplying(false);
    }
  };

  const logLink = (row: Row) =>
    text(row.log) === "1" || row.log === true ? (
      <IconButton
        size="small"
        component="a"
        href={`/ui/diagnostics/firewall/log#${new URLSearchParams({ field: "rid", operator: "=", value: text(row.uuid) }).toString()}`}
        target="_blank"
        rel="noopener noreferrer"
        title={t("View log entries for this rule")}
        aria-label={t("View log entries for this rule")}
      >
        <SearchIcon fontSize="small" />
      </IconButton>
    ) : null;

  const statistic = (
    title: string,
    value: unknown,
    number: boolean,
    link?: string,
  ) => {
    const shownValue = text(value);
    if (!shownValue || shownValue === "0") return null;
    const count = Number.parseInt(shownValue, 10);
    const formatted = byteFormat(count, 1, number);
    const label = `${title}: ${count.toLocaleString()}`;
    return (
      <Tooltip title={label} key={title}>
        <span style={{ marginRight: 6 }}>
          {link ? (
            <a href={link} target="_blank" rel="noopener noreferrer">
              {formatted}
            </a>
          ) : (
            formatted
          )}
        </span>
      </Tooltip>
    );
  };

  const formatters: Record<
    string,
    (row: Row, column: GridColumn) => ReactNode
  > = {
    category: (row) => {
      if (!row.categories || !Array.isArray(row.category_colors)) return "";
      return <CategoryTags colors={row.category_colors as CategoryColor[]} />;
    },
    interfaces: (row, column) => {
      const id = column["column-id"];
      const listed = text(row[`%${id}`]) || text(row[id]);
      if (listed === "") return "*";
      // 26.7.10: inverted by the row's `<column>…not` field (`received-on-not` too).
      const invert = Object.keys(row).find(
        (field) => field.startsWith(id) && field.endsWith("not"),
      );
      if (!listed.includes(","))
        return (invert && text(row[invert]) === "1" ? "! " : "") + listed;
      const list = listed.split(",");
      return (
        <Tooltip title={list.join(", ")}>
          <span>
            {list.length} <LanIcon fontSize="inherit" />
          </span>
        </Tooltip>
      );
    },
    any: (row, column) => {
      const id = column["column-id"];
      const value = row[id];
      if (
        value !== undefined &&
        !["", "any", "None", "inet46"].includes(text(value))
      )
        return text(row[`%${id}`]) || text(value);
      return "*";
    },
    alias: (row, column) => aliasCell(row, column, "filter", t),
    ruleIcons: (row) => {
      const type = types.find((found) => found.idx === typeOf(row));
      const action = text(row.action);
      const direction = text(row.direction);
      const quick = !(text(row.quick) === "0" || row.quick === false);
      const used = advanced.flatMap((id) => {
        const value = row[`%${id}`] ?? row[id];
        if (value === undefined) return [];
        const lower = text(value).toLowerCase().trim();
        const isDefault =
          lower === "" ||
          ["0", "none", "any", "default", "keep"].some((prefix) =>
            lower.startsWith(prefix),
          );
        return isDefault ? [] : [`${columnLabels[id] ?? id}: ${text(value)}`];
      });
      return (
        <span>
          {type && (
            <Tooltip title={type.label}>
              <span>{type.icon}</span>
            </Tooltip>
          )}{" "}
          <Tooltip title={text(row["%action"])}>
            <span
              style={{
                color: action === "pass" || action === "" ? SUCCESS : DANGER,
              }}
            >
              {action === "block" ? "✕" : action === "reject" ? "⊗" : "▶"}
            </span>
          </Tooltip>{" "}
          <Tooltip title={text(row["%direction"])}>
            <span style={direction === "in" ? { color: INFO } : undefined}>
              {direction === "in" ? "→" : direction === "out" ? "←" : "⇄"}
            </span>
          </Tooltip>{" "}
          <Tooltip title={quick ? t("First match") : t("Last match")}>
            <span style={{ color: quick ? WARNING : MUTED }}>⚡</span>
          </Tooltip>{" "}
          <Tooltip
            title={
              used.length > 0 ? (
                <span>
                  {t("Advanced mode enabled")}
                  {used.map((line) => (
                    <span key={line}>
                      <br />
                      {line}
                    </span>
                  ))}
                </span>
              ) : (
                t("Advanced mode disabled")
              )
            }
          >
            <span
              role="img"
              aria-label={
                used.length > 0
                  ? [t("Advanced mode enabled"), ...used].join(", ")
                  : t("Advanced mode disabled")
              }
              style={{ color: used.length > 0 ? WARNING : MUTED }}
            >
              ⚙
            </span>
          </Tooltip>
        </span>
      );
    },
    statistics: (row) => {
      if (!inspect) return "";
      const uuid = text(row.uuid);
      return (
        <span>
          {statistic(
            t("States"),
            row.states,
            true,
            `/ui/diagnostics/firewall/states#${uuid}`,
          )}
          {statistic(t("Evaluations"), row.evaluations, true)}
          {statistic(t("Packets"), row.packets, true)}
          {statistic(t("Bytes"), row.bytes, false)}
        </span>
      );
    },
    sched: (row, column) => {
      const value = row[column["column-id"]];
      if (typeof value !== "string" || value === "") return "";
      return (
        <span>
          {value}{" "}
          <IconButton
            size="small"
            component="a"
            href={`/firewall_schedule_edit.php?name=${value}`}
            title={t("Edit")}
            aria-label={t("Edit")}
          >
            <LinkIcon fontSize="inherit" />
          </IconButton>
        </span>
      );
    },
  };

  const interfacePicker = (
    <FormControl size="small" sx={{ minWidth: 200 }}>
      <InputLabel shrink htmlFor="interface_select">
        {t("Interface")}
      </InputLabel>
      <NativeSelect
        value={picker ? selectedInterface : ""}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          pick(event.target.value)
        }
        input={<OutlinedInput label={t("Interface")} notched />}
        inputProps={{ id: "interface_select" }}
      >
        {Object.entries(picker ?? {}).map(([key, section]) => (
          <optgroup key={key} label={section.label}>
            {section.items.map((item) => (
              <option key={item.value} value={item.value}>
                {item.label}
              </option>
            ))}
          </optgroup>
        ))}
      </NativeSelect>
    </FormControl>
  );

  const categoryFilter = (
    <FormControl size="small" sx={{ minWidth: 200 }}>
      <InputLabel shrink htmlFor="category_filter">
        {t("Categories")}
      </InputLabel>
      <NativeSelect
        value={filter}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          setFilter(
            [...event.target.selectedOptions].map((option) => option.value),
          )
        }
        input={<OutlinedInput label={t("Categories")} notched />}
        inputProps={{ id: "category_filter", multiple: true }}
      >
        {categories.map((category) => (
          <option key={category.uuid} value={category.uuid}>
            {category.name}
          </option>
        ))}
      </NativeSelect>
    </FormControl>
  );

  const toggleButton = (
    label: string,
    on: boolean,
    icon: ReactNode,
    onClick: () => void,
  ) => (
    <Tooltip title={label}>
      <IconButton
        aria-label={label}
        aria-pressed={on}
        color={on ? "primary" : "default"}
        onClick={onClick}
      >
        {icon}
      </IconButton>
    </Tooltip>
  );

  const actions = (
    <>
      {selected.length > 0 && (
        <>
          <Tooltip title={t("Enable logging for selected")}>
            <IconButton
              aria-label={t("Enable logging for selected")}
              onClick={() => logSelected(true)}
            >
              <NotificationsIcon />
            </IconButton>
          </Tooltip>
          <Tooltip title={t("Disable logging for selected")}>
            <IconButton
              aria-label={t("Disable logging for selected")}
              onClick={() => logSelected(false)}
            >
              <NotificationsOffIcon />
            </IconButton>
          </Tooltip>
        </>
      )}
      {interfacePicker}
      {categoryFilter}
      {toggleButton(
        t("Show rule statistics"),
        inspect,
        <VisibilityIcon />,
        () => {
          store("firewall_rule_inspect", !inspect);
          setInspect(!inspect);
        },
      )}
      {inspect && (
        <Tooltip title={t("Refresh")}>
          <IconButton
            aria-label={t("Refresh")}
            onClick={() =>
              void call<unknown>("POST", `${API}flush_inspect_cache`, {}).then(
                () => setReload((count) => count + 1),
                () => undefined,
              )
            }
          >
            <RefreshIcon />
          </IconButton>
        </Tooltip>
      )}
      {toggleButton(
        t("Show categories as folders"),
        byCategory,
        <FolderIcon />,
        () => {
          store("firewall_rule_tree", !byCategory);
          setByCategory(!byCategory);
        },
      )}
      {toggleButton(t("Expand/Collapse all"), false, <ExpandIcon />, () => {
        const shut = types.some((type) => !isOpen(type.uuid));
        setOpen(Object.fromEntries(types.map((type) => [type.uuid, shut])));
      })}
      <Button size="small" onClick={() => setImporting(true)}>
        {t("Import csv")}
      </Button>
      <Button
        size="small"
        component="a"
        href={`${API}download_rules`}
        target="_blank"
      >
        {t("Export as csv")}
      </Button>
    </>
  );

  // An interface or group with no rules of its own: the stock in-table banner.
  const pickedLabel = Object.values(picker ?? {})
    .flatMap((section) => section.items)
    .find((item) => item.value === selectedInterface)?.label;
  const buckets = answered
    ? ruleTree(answered, types, false, "categories", typeOf)
    : [];
  const empty =
    answered !== undefined &&
    phrase === "" &&
    (groupType === "groups" || groupType === "interfaces") &&
    !buckets.some(
      (bucket) =>
        types.find((type) => type.uuid === bucket.uuid)?.groupType ===
        groupType,
    );

  return (
    <Stack spacing={2}>
      {empty && (
        <Alert severity="info">
          {ferrowallFormat(
            t("No %s rules have been defined. "),
            pickedLabel ?? "",
          )}
          {t(
            "All incoming connections on this interface will be blocked until you add a pass rule. ",
          )}
          {t(
            "Exceptions for automatically generated, group or floating rules may apply.",
          )}
        </Alert>
      )}
      <ModelGrid
        grid={shownGrid}
        dialog={dialog}
        title={t("Edit rule")}
        endpoints={{
          search: `${API}search_rule`,
          get: `${API}get_rule/`,
          set: `${API}set_rule/`,
          add: `${API}add_rule/`,
          del: `${API}del_rule/`,
          toggle: `${API}toggle_rule/`,
        }}
        reload={reload}
        requestHandler={requestHandler}
        initialPhrase={initialPhrase}
        onPhrase={setPhrase}
        rowCounts={[500, 20, 50, 100, 200, 1000, 2000]}
        actions={actions}
        shown={shown}
        renderers={selectorRenderers(dialog, networks, ports, "filter", t)}
        formatters={formatters}
        addDefaults={addDefaults}
        onSelect={setSelected}
        onResult={(found) => setAnswered(found.rows)}
        selectable={isRule}
        toggleOn={(row) =>
          isRule(row) && !defunct(row) ? text(row.enabled) === "1" : null
        }
        commands={(row) =>
          !isRule(row)
            ? []
            : defunct(row)
              ? ["copy", "delete"]
              : ["edit", "copy", "delete"]
        }
        rowCommands={(row) => {
          if (!isRule(row)) {
            const ref = text(row.ref);
            return (
              <>
                {logLink(row)}
                {ref && (
                  <IconButton
                    size="small"
                    component="a"
                    href={`/${ref}`}
                    target="_blank"
                    rel="noopener noreferrer"
                    title={t("Lookup rule reference")}
                    aria-label={t("Lookup rule reference")}
                  >
                    <LinkIcon fontSize="small" />
                  </IconButton>
                )}
              </>
            );
          }
          if (defunct(row)) return null;
          const logged = text(row.log) === "1";
          return (
            <>
              <IconButton
                size="small"
                title={moveTitle}
                aria-label={moveTitle}
                onClick={() => move(text(row.uuid))}
              >
                <MoveIcon fontSize="small" />
              </IconButton>
              <IconButton
                size="small"
                title={logged ? t("Disable Logging") : t("Enable Logging")}
                aria-label={logged ? t("Disable Logging") : t("Enable Logging")}
                onClick={() => toggleLog(row)}
              >
                {logged ? (
                  <NotificationsIcon fontSize="small" />
                ) : (
                  <NotificationsOffIcon fontSize="small" />
                )}
              </IconButton>
              {logLink(row)}
            </>
          );
        }}
        rows={(rows) =>
          treeRows(
            ruleTree(rows, types, byCategory, "categories", typeOf),
            (bucket) => isOpen(bucket.uuid),
          )
        }
        groupRow={(row) => {
          const bucket = asBucket(row);
          if (!bucket) return undefined;
          return (
            <BucketRow
              bucket={bucket}
              open={isOpen(bucket.uuid)}
              onToggle={() =>
                setOpen((state) => ({
                  ...state,
                  [bucket.uuid]: !isOpen(bucket.uuid),
                }))
              }
              extra={
                bucket.depth > 0 && Array.isArray(bucket.category_colors) ? (
                  <CategoryTags
                    colors={bucket.category_colors as CategoryColor[]}
                  />
                ) : undefined
              }
            />
          );
        }}
      />
      {failure && <Alert severity="error">{failure}</Alert>}
      <Stack direction="row">
        <Button
          variant="contained"
          disabled={applying}
          onClick={() => void apply()}
          endIcon={applying ? <CircularProgress size={16} /> : null}
        >
          {t("Apply")}
        </Button>
      </Stack>
      <CsvImportDialog
        open={importing}
        title={t("Import rules")}
        endpoint={`${API}upload_rules`}
        onClose={() => setImporting(false)}
        onDone={() => setReload((count) => count + 1)}
      />
      <Dialog
        open={warning !== undefined}
        onClose={() => setWarning(undefined)}
      >
        <DialogTitle>{warning?.title}</DialogTitle>
        <DialogContent>{warning?.message}</DialogContent>
        <DialogActions>
          <Button onClick={() => setWarning(undefined)}>{t("Close")}</Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}

/** Volt's `| format()`: the msgid's `%s` given its value. */
function ferrowallFormat(msgid: string, value: string): string {
  return msgid.replace("%s", value);
}
