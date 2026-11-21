// views/OPNsense/Firewall/nat_rule.volt: Firewall: NAT: Source NAT, Destination NAT,
// One-to-One and NPTv6, one page for the four entry points as the stock template is. The
// rules under their type's bucket (the automatic ones folded), optionally under a bucket per
// category, filtered by category; each rule's commands: move the one selected rule before
// it, the log flag, edit, clone, delete; the automatic ones only link to their settings.
// Import and export CSV, and Apply (`<entry point>/apply`). Source NAT has its mode, saved
// by Apply first: in automatic mode the rules are only listed, in disabled mode not at all.
import BookmarkIcon from "@mui/icons-material/Bookmark";
import ExpandIcon from "@mui/icons-material/UnfoldMore";
import FolderIcon from "@mui/icons-material/Folder";
import LanIcon from "@mui/icons-material/Lan";
import LinkIcon from "@mui/icons-material/Link";
import ListIcon from "@mui/icons-material/List";
import MoveIcon from "@mui/icons-material/West";
import NotificationsIcon from "@mui/icons-material/Notifications";
import NotificationsOffIcon from "@mui/icons-material/NotificationsOff";
import AutoFixIcon from "@mui/icons-material/AutoFixHigh";
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import FormControl from "@mui/material/FormControl";
import InputLabel from "@mui/material/InputLabel";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Tooltip from "@mui/material/Tooltip";
import {
  useCallback,
  useEffect,
  useState,
  type ChangeEvent,
  type ReactNode,
} from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import type { FieldRenderer } from "../../forms/FormBody";
import {
  NetworkSelect,
  useSelectOptions,
  type SelectOptions,
} from "../../forms/NetworkSelect";
import type { FormDefinition, GridColumn } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { CsvImportDialog } from "../../grid/CsvImportDialog";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row, SearchRequest } from "../../grid/search";
import {
  asBucket,
  BucketRow,
  ruleTree,
  treeRows,
  type RuleType,
} from "../../grid/TreeGrid";
import { useTranslations } from "../../i18n";

export type Entry = "source_nat" | "d_nat" | "one_to_one" | "npt";

const KINDS: Record<Entry, { form: string; categoryKey: string }> = {
  source_nat: { form: "dialogSNatRule", categoryKey: "categories" },
  d_nat: { form: "dialogDNatRule", categoryKey: "category" },
  one_to_one: { form: "dialogOneToOneRule", categoryKey: "categories" },
  npt: { form: "dialogNptRule", categoryKey: "categories" },
};

interface Category {
  uuid: string;
  name: string;
  color: string;
  used: number;
}

interface CategoryColor {
  color?: string;
  name?: string;
}

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

/** A rule managed by the page has a uuid; the automatic ones a name of their own. */
const isRule = (row: Row) => text(row.uuid).includes("-");

/** A row's category tags, each in its colour, named by its category. */
function CategoryTags({ colors }: { colors: CategoryColor[] }) {
  return (
    <>
      {colors.map((category, at) => (
        <Tooltip
          key={`${category.name ?? ""}-${String(at)}`}
          title={category.name ?? ""}
        >
          <BookmarkIcon
            fontSize="small"
            aria-label={category.name}
            sx={{ color: category.color || undefined, verticalAlign: "middle" }}
          />
        </Tooltip>
      ))}
    </>
  );
}

/** `aliasSummary()`'s tooltip as text: the description (PHP's `<strong>`) in bold, then
 * each item (PHP's `<br/>`-separated) on a line of its own. */
export function AliasSummary({ summary }: { summary: string }) {
  const lines = summary.split("<br/>");
  const bold = /^<strong>(.*)<\/strong>$/.exec(lines[0] ?? "");
  return (
    <span>
      {lines.map((line, at) =>
        at === 0 && bold ? (
          <strong key={at}>{bold[1]}</strong>
        ) : (
          <span key={at}>
            {at > 0 && <br />}
            {line}
          </span>
        ),
      )}
    </span>
  );
}

/** The `alias` formatter: `*` for any, the negation, and each network or port by its
 * label, an alias with its summary and a link to edit it. */
function aliasCell(
  row: Row,
  column: GridColumn,
  entry: Entry,
  t: (msgid: string) => string,
): ReactNode {
  const id = column["column-id"];
  const value = row[id];
  const negated =
    text(row[id.replace(/network|net/, "not")]) === "1" ? "! " : "";
  if (typeof value !== "string") return "";
  if (id === "local-port")
    return text(row["local-port"]) || text(row["destination.port"]) || "*";
  if (entry === "source_nat" && id === "target" && value === "")
    return t("Interface address");
  if (!value || value === "any") return `${negated}*`;
  const meta = Array.isArray(row[`alias_meta_${id}`])
    ? (row[`alias_meta_${id}`] as Record<string, unknown>[])
    : [];
  return (
    <>
      {negated}
      {meta.map((info, at) => (
        <span key={`${text(info.value)}-${String(at)}`}>
          {at > 0 && ", "}
          {info.isAlias === true ? (
            <>
              <Tooltip
                title={
                  <AliasSummary
                    summary={
                      text(info.summary) ||
                      text(info.description) ||
                      text(info.value)
                    }
                  />
                }
              >
                <span>{text(info.value)}&nbsp;</span>
              </Tooltip>
              <IconButton
                size="small"
                component="a"
                href={`/ui/firewall/alias/index/${encodeURIComponent(text(info.value))}`}
                title={t("Edit alias")}
                aria-label={t("Edit alias")}
              >
                <ListIcon fontSize="inherit" />
              </IconButton>
            </>
          ) : (
            text(info["%value"])
          )}
        </span>
      ))}
    </>
  );
}

/** The form's `net_selector` and `port_selector` fields, as pickers. */
function selectorRenderers(
  form: FormDefinition,
  networks: SelectOptions | undefined,
  ports: SelectOptions | undefined,
  entry: Entry,
  t: (msgid: string) => string,
): Record<string, FieldRenderer> {
  const renderers: Record<string, FieldRenderer> = {};
  for (const section of form.sections)
    for (const field of section.children) {
      const style = typeof field.style === "string" ? field.style : "";
      const network = style.includes("net_selector");
      if (!network && !style.includes("port_selector")) continue;
      const multiple = style.includes("net_selector_multi");
      // local-port in DNAT does not support port ranges
      const options =
        network || field.id !== "rule.local-port" || !ports
          ? network
            ? networks
            : ports
          : { ...ports, single: { label: t("Single port") } };
      const placeholder =
        entry === "source_nat" && field.id === "rule.target"
          ? t("Interface address")
          : undefined;
      renderers[field.id] = ({ value, onChange }) => (
        <NetworkSelect
          options={options}
          value={typeof value === "string" ? value : ""}
          multiple={multiple}
          label={field.label}
          placeholder={placeholder}
          onChange={(next) => onChange(field.id, next)}
        />
      );
    }
  return renderers;
}

/** Source NAT's mode, as `dialogSNatMode` shows it. */
function useSnatMode(enabled: boolean) {
  const [options, setOptions] = useState<[string, string][]>([]);
  const [mode, setMode] = useState("");
  const [saved, setSaved] = useState("");
  useEffect(() => {
    if (!enabled) return;
    call<{
      filter?: {
        general?: {
          snat_mode?: Record<string, { value: string; selected: number }>;
        };
      };
    }>("GET", "/api/firewall/source_nat/get").then(
      (found) => {
        const entries = Object.entries(found.filter?.general?.snat_mode ?? {});
        setOptions(entries.map(([key, option]) => [key, option.value]));
        const current =
          entries.find(([, option]) => option.selected === 1)?.[0] ?? "";
        setMode(current);
        setSaved(current);
      },
      () => undefined,
    );
  }, [enabled]);
  return { options, mode, setMode, saved, setSaved };
}

export function NatRules({ entrypoint }: { entrypoint: Entry }) {
  const t = useTranslations();
  const { form, categoryKey } = KINDS[entrypoint];
  const api = `/api/firewall/${entrypoint}/`;
  const dialog = useForm("OPNsense", "Firewall", form);
  const grid = useFormGrid("OPNsense", "Firewall", form, form);
  const modeForm = useForm("OPNsense", "Firewall", "dialogSNatMode");
  const { networks, ports } = useSelectOptions(api);
  const snat = useSnatMode(entrypoint === "source_nat");
  const [categories, setCategories] = useState<Category[]>([]);
  const [filter, setFilter] = useState<string[]>([]);
  const storageKey = `${entrypoint}_tree`;
  const [byCategory, setByCategory] = useState(() => {
    try {
      return window.localStorage.getItem(storageKey) === "1";
    } catch {
      return false;
    }
  });
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const [selected, setSelected] = useState<string[]>([]);
  const [reload, setReload] = useState(0);
  const [importing, setImporting] = useState(false);
  const [applying, setApplying] = useState(false);
  const [failure, setFailure] = useState<string>();
  const [warning, setWarning] = useState<{ title: string; message: string }>();

  const loadCategories = useCallback(
    () =>
      call<{ rows?: Category[] }>("GET", `${api}list_categories`).then(
        (found) => setCategories(found.rows ?? []),
        () => undefined,
      ),
    [api],
  );
  useEffect(() => {
    void loadCategories();
  }, [loadCategories]);

  const types: RuleType[] = [
    {
      idx: 100000,
      uuid: "auto0",
      label: t("Automatically generated rules"),
      expanded: false,
      icon: <AutoFixIcon fontSize="small" />,
    },
    {
      idx: 400000,
      uuid: "interface",
      label: t("Interface rules"),
      expanded: true,
      icon: <LanIcon fontSize="small" />,
    },
    {
      idx: 500000,
      uuid: "auto1",
      label: t("Automatically generated rules"),
      expanded: false,
      icon: <AutoFixIcon fontSize="small" />,
    },
  ];
  const isOpen = (uuid: string) =>
    open[uuid] ?? types.find((type) => type.uuid === uuid)?.expanded ?? false;

  const requestHandler = useCallback(
    (request: SearchRequest) =>
      filter.length > 0 ? { ...request, category: filter } : { ...request },
    [filter],
  );

  const failed = [dialog, grid, modeForm].find(
    (found) => found instanceof Error,
  );
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;

  const readonly = entrypoint === "source_nat" && snat.saved === "automatic";
  const hidden =
    entrypoint === "source_nat" &&
    (snat.saved === "" || snat.saved === "disabled");

  const move = (target: string) => {
    if (selected.length !== 1) {
      setWarning({
        title: t("Selection Error"),
        message: t("Please select exactly one rule to move."),
      });
      return;
    }
    const [moved] = selected;
    if (moved === target) {
      setWarning({
        title: t("Move Error"),
        message: t("Cannot move a rule before itself."),
      });
      return;
    }
    call<{ status?: string }>(
      "POST",
      `${api}move_rule_before/${moved ?? ""}/${target}`,
      {},
    ).then(
      (answer) => {
        if (answer.status === "ok") setReload((count) => count + 1);
      },
      (error: unknown) =>
        setWarning({ title: t("Request Failed"), message: describe(error) }),
    );
  };

  const toggleLog = (row: Row) => {
    const log = text(row.log) === "1" ? "0" : "1";
    call<{ status?: string }>(
      "POST",
      `${api}toggle_rule_log/${text(row.uuid)}/${log}`,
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
      if (entrypoint === "source_nat") {
        const answer = await call<{ result?: string }>(
          "POST",
          "/api/firewall/source_nat/set",
          {
            filter: { general: { snat_mode: snat.mode } },
          },
        );
        if (answer.result !== "saved") return;
        snat.setSaved(snat.mode);
      }
      await call<unknown>("POST", `${api}apply`, {});
      await loadCategories();
      setReload((count) => count + 1);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setApplying(false);
    }
  };

  const formatters: Record<
    string,
    (row: Row, column: GridColumn) => ReactNode
  > = {
    category: (row) => {
      if (!row[categoryKey] || !Array.isArray(row.category_colors)) return "";
      return <CategoryTags colors={row.category_colors as CategoryColor[]} />;
    },
    interfaces: (row, column) => {
      const id = column["column-id"];
      const shown = text(row[`%${id}`]) || text(row[id]);
      if (shown === "") return "*";
      if (!shown.includes(","))
        return (text(row.interfacenot) === "1" ? "! " : "") + shown;
      const list = shown.split(",");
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
      const value = text(row[id]);
      if (value !== "" && value !== "any" && value !== "None")
        return text(row[`%${id}`]) || value;
      return "*";
    },
    alias: (row, column) => aliasCell(row, column, entrypoint, t),
  };

  const endpoints = readonly
    ? { search: `${api}search_rule`, get: `${api}get_rule/` }
    : {
        search: `${api}search_rule`,
        get: `${api}get_rule/`,
        set: `${api}set_rule/`,
        add: `${api}add_rule/`,
        del: `${api}del_rule/`,
        toggle: `${api}toggle_rule/`,
      };

  const modeLabel =
    modeForm && !(modeForm instanceof Error)
      ? (modeForm.sections[0]?.children.find((field) =>
          field.id.endsWith("snat_mode"),
        )?.label ?? t("Mode"))
      : t("Mode");
  const modeField =
    entrypoint === "source_nat" && snat.options.length > 0 ? (
      <FormControl size="small" sx={{ maxWidth: 420 }}>
        <InputLabel shrink htmlFor="snat_mode">
          {modeLabel}
        </InputLabel>
        <NativeSelect
          value={snat.mode}
          onChange={(event: ChangeEvent<HTMLSelectElement>) =>
            snat.setMode(event.target.value)
          }
          input={<OutlinedInput label={modeLabel} notched />}
          inputProps={{ id: "snat_mode" }}
        >
          {snat.options.map(([key, label]) => (
            <option key={key} value={key}>
              {label}
            </option>
          ))}
        </NativeSelect>
      </FormControl>
    ) : null;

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

  const actions = (
    <>
      {categoryFilter}
      <Tooltip title={t("Show categories as folders")}>
        <IconButton
          aria-label={t("Show categories as folders")}
          aria-pressed={byCategory}
          color={byCategory ? "primary" : "default"}
          onClick={() => {
            const next = !byCategory;
            setByCategory(next);
            try {
              window.localStorage.setItem(storageKey, next ? "1" : "0");
            } catch {
              // a per-viewer convenience only
            }
          }}
        >
          <FolderIcon />
        </IconButton>
      </Tooltip>
      <Tooltip title={t("Expand/Collapse all")}>
        <IconButton
          aria-label={t("Expand/Collapse all")}
          onClick={() => {
            const shut =
              Object.values(open).some((value) => !value) ||
              types.some((type) => !isOpen(type.uuid));
            const next: Record<string, boolean> = {};
            for (const type of types) next[type.uuid] = shut;
            setOpen(next);
          }}
        >
          <ExpandIcon />
        </IconButton>
      </Tooltip>
      {!readonly && (
        <Button size="small" onClick={() => setImporting(true)}>
          {t("Import csv")}
        </Button>
      )}
      <Button
        size="small"
        component="a"
        href={`${api}download_rules`}
        target="_blank"
      >
        {t("Export as csv")}
      </Button>
    </>
  );

  return (
    <Stack spacing={2}>
      {modeField}
      {!hidden && (
        <ModelGrid
          grid={grid}
          dialog={dialog}
          title={t("Edit Rule")}
          endpoints={endpoints}
          reload={reload}
          requestHandler={requestHandler}
          rowCounts={[500, 20, 50, 100, 200, 1000, 2000]}
          actions={actions}
          renderers={selectorRenderers(dialog, networks, ports, entrypoint, t)}
          formatters={formatters}
          onSelect={setSelected}
          selectable={isRule}
          toggleOn={(row) => {
            if (!isRule(row)) return null;
            // the Destination NAT flag is inverted in its model
            return entrypoint === "d_nat"
              ? text(row.disabled) === "0"
              : text(row.enabled) === "1";
          }}
          commands={(row) =>
            isRule(row) && !readonly ? ["edit", "copy", "delete"] : []
          }
          rowCommands={(row) => {
            if (!isRule(row))
              return (
                <IconButton
                  size="small"
                  component="a"
                  href="/system_advanced_firewall.php"
                  target="_blank"
                  rel="noopener noreferrer"
                  title={t("Lookup rule reference")}
                  aria-label={t("Lookup rule reference")}
                >
                  <LinkIcon fontSize="small" />
                </IconButton>
              );
            if (readonly) return null;
            const logged = text(row.log) === "1";
            return (
              <>
                <IconButton
                  size="small"
                  title={t("Move selected rule before this rule")}
                  aria-label={t("Move selected rule before this rule")}
                  onClick={() => move(text(row.uuid))}
                >
                  <MoveIcon fontSize="small" />
                </IconButton>
                <IconButton
                  size="small"
                  title={logged ? t("Disable Logging") : t("Enable Logging")}
                  aria-label={
                    logged ? t("Disable Logging") : t("Enable Logging")
                  }
                  onClick={() => toggleLog(row)}
                >
                  {logged ? (
                    <NotificationsIcon fontSize="small" />
                  ) : (
                    <NotificationsOffIcon fontSize="small" />
                  )}
                </IconButton>
              </>
            );
          }}
          rows={(rows) =>
            treeRows(ruleTree(rows, types, byCategory, categoryKey), (bucket) =>
              isOpen(bucket.uuid),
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
      )}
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
        endpoint={`${api}upload_rules`}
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

/** The four entry points, each the page at its URL. */
export function FirewallSourceNat() {
  return <NatRules entrypoint="source_nat" />;
}

export function FirewallDNat() {
  return <NatRules entrypoint="d_nat" />;
}

export function FirewallOneToOne() {
  return <NatRules entrypoint="one_to_one" />;
}

export function FirewallNpt() {
  return <NatRules entrypoint="npt" />;
}
