// views/OPNsense/Firewall/nat_rule.volt: Firewall: NAT: Source NAT, Destination NAT,
// One-to-One and NPTv6, one page for the four entry points as the stock template is. The
// rules under their type's bucket (the automatic ones folded), optionally under a bucket per
// category, filtered by category; each rule's commands: move the one selected rule before
// it, the log flag, edit, clone, delete; the automatic ones only link to their settings.
// Import and export CSV, and Apply (`<entry point>/apply`). Source NAT has its mode, saved
// by Apply first: in automatic mode the rules are only listed, in disabled mode not at all.
import ExpandIcon from "@mui/icons-material/UnfoldMore";
import FolderIcon from "@mui/icons-material/Folder";
import LanIcon from "@mui/icons-material/Lan";
import LinkIcon from "@mui/icons-material/Link";
import MoveIcon from "@mui/icons-material/West";
import WarningIcon from "@mui/icons-material/WarningAmber";
import NotificationsIcon from "@mui/icons-material/Notifications";
import NotificationsOffIcon from "@mui/icons-material/NotificationsOff";
import AutoFixIcon from "@mui/icons-material/AutoFixHigh";
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import FormControl from "@mui/material/FormControl";
import FormControlLabel from "@mui/material/FormControlLabel";
import FormHelperText from "@mui/material/FormHelperText";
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
import { useSelectOptions } from "../../forms/NetworkSelect";
import type { GridColumn } from "../../forms/types";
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

export type Entry = "source_nat" | "d_nat" | "one_to_one" | "npt";

const KINDS: Record<Entry, { form: string; categoryKey: string }> = {
  source_nat: { form: "dialogSNatRule", categoryKey: "categories" },
  d_nat: { form: "dialogDNatRule", categoryKey: "category" },
  one_to_one: { form: "dialogOneToOneRule", categoryKey: "categories" },
  npt: { form: "dialogNptRule", categoryKey: "categories" },
};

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
  const [modeHelpShown, setModeHelpShown] = useState(false);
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
  // `initialSearchPhrase: getUrlHash('search')`
  const [initialPhrase] = useState(() => hashParam("search"));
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
    // 26.7.10: rules on an interface that no longer exists, not processed.
    {
      idx: 600000,
      uuid: "defunct",
      label: t("Defunct rules"),
      expanded: false,
      icon: <WarningIcon fontSize="small" />,
    },
  ];
  /** A rule in 26.7.10's defunct group (600000): it can only be copied or deleted. */
  const defunct = (row: Row) => text(row.prio_group) === "600000";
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

  // 26.7.10: the selected rules, in the order they were picked, moved in one request.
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
      `${api}move_rule_before/${selected.join(",")}/${target}`,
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

  // "Enable/Disable logging for selected", in batches of 40 as the grid posts them.
  const logSelected = (on: boolean) => {
    const uuids = selected.filter((uuid) => uuid.includes("-"));
    const batches: string[][] = [];
    for (let at = 0; at < uuids.length; at += 40)
      batches.push(uuids.slice(at, at + 40));
    void Promise.all(
      batches.map((batch) =>
        call<unknown>(
          "POST",
          `${api}toggle_rule_log/${batch.join(",")}/${on ? "1" : "0"}`,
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

  const modeDefinition =
    modeForm && !(modeForm instanceof Error)
      ? modeForm.sections[0]?.children.find((field) =>
          field.id.endsWith("snat_mode"),
        )
      : undefined;
  const modeLabel = modeDefinition?.label ?? t("Mode");
  const modeHelp =
    typeof modeDefinition?.help === "string" ? modeDefinition.help : "";
  const modeField =
    entrypoint === "source_nat" && snat.options.length > 0 ? (
      <Stack spacing={1}>
        {modeHelp && (
          // 26.7.10's base_form: "full help" over a form whose fields have help.
          <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
            <FormControlLabel
              label={t("full help")}
              control={
                <Checkbox
                  checked={modeHelpShown}
                  onChange={(event) => setModeHelpShown(event.target.checked)}
                />
              }
            />
          </Stack>
        )}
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
          {modeHelpShown && <FormHelperText>{modeHelp}</FormHelperText>}
        </FormControl>
      </Stack>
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
      {selected.length > 0 && !readonly && (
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
          initialPhrase={initialPhrase}
          rowCounts={[500, 20, 50, 100, 200, 1000, 2000]}
          actions={actions}
          renderers={selectorRenderers(dialog, networks, ports, entrypoint, t)}
          formatters={formatters}
          onSelect={setSelected}
          selectable={isRule}
          toggleOn={(row) => {
            if (!isRule(row) || defunct(row)) return null;
            // the Destination NAT flag is inverted in its model
            return entrypoint === "d_nat"
              ? text(row.disabled) === "0"
              : text(row.enabled) === "1";
          }}
          commands={(row) =>
            !isRule(row) || readonly
              ? []
              : defunct(row)
                ? ["copy", "delete"]
                : ["edit", "copy", "delete"]
          }
          rowCommands={(row) => {
            if (!isRule(row)) {
              // 26.7.10: the row's own `ref`; a row without one (Source NAT's automatic
              // rows) shows the button, which then opens nothing (upstream row B4).
              const ref = text(row.ref);
              return (
                <IconButton
                  size="small"
                  title={t("Lookup rule reference")}
                  aria-label={t("Lookup rule reference")}
                  onClick={() => {
                    if (ref)
                      window.open(`/${ref}`, "_blank", "noopener,noreferrer");
                  }}
                >
                  <LinkIcon fontSize="small" />
                </IconButton>
              );
            }
            if (readonly || defunct(row)) return null;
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
