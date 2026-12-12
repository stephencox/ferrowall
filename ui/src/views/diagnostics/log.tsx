// views/OPNsense/Diagnostics/log.volt, for `/ui/diagnostics/log/<module>/<scope>`
// (Diagnostics/LogController's renderPage()): the log's lines, searched by the server
// (`diagnostics/log/<module>/<scope>`), filtered by severity, up to one (a range) or exactly
// those chosen, and by age; "Download selection" exports what is filtered, and "Clear log"
// flushes it after asking. The filters are kept per log in the browser, as the stock page
// keeps them.
import ArrowForwardIcon from "@mui/icons-material/ArrowForward";
import CloudDownloadIcon from "@mui/icons-material/CloudDownload";
import DeleteIcon from "@mui/icons-material/Delete";
import ToggleOffIcon from "@mui/icons-material/ToggleOff";
import ToggleOnIcon from "@mui/icons-material/ToggleOn";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControl from "@mui/material/FormControl";
import IconButton from "@mui/material/IconButton";
import InputLabel from "@mui/material/InputLabel";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Stack from "@mui/material/Stack";
import Tooltip from "@mui/material/Tooltip";
import { useCallback, useId, useState, type ChangeEvent } from "react";
import { call } from "../../api";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row, type SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";
import { useLocation } from "../../navigation";

const SEVERITIES = [
  "Emergency",
  "Alert",
  "Critical",
  "Error",
  "Warning",
  "Notice",
  "Informational",
  "Debug",
];

/** The History choices, as seconds back from now; "all" has none. */
const HISTORY: Record<string, number> = {
  day: 60 * 60 * 24,
  week: 7 * 60 * 60 * 24,
  month: 31 * 60 * 60 * 24,
};

/** renderPage()'s default severity for a log. */
/** LogController's "known services": the service whose widget the log shows, if any. */
function serviceOf(module: string, scope: string): string | undefined {
  const service = module === "core" ? scope : module;
  return {
    ipsec: "ipsec",
    resolver: "unbound",
    suricata: "ids",
    squid: "proxy",
    dhcpd: "dhcpv4",
  }[service];
}

function defaultSeverity(module: string, scope: string): string {
  const service = module === "core" ? scope : module;
  if (service === "filter") return "Informational";
  if (service === "system") return "Notice";
  return "Warning";
}

function stored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function store(key: string, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // Without storage the filters last as long as the page.
  }
}

interface Filter {
  exact: boolean;
  /** One severity for a range, any number when exact. */
  chosen: string[];
  history: string;
}

/** The filters as the stock page restores them. */
function restored(module: string, scope: string): Filter {
  const exact = stored(`log_filter_exact_${module}_${scope}`) !== null;
  const severity = stored(`log_severity_${module}_${scope}`);
  const chosen = severity
    ? severity.split(",")
    : exact
      ? []
      : [defaultSeverity(module, scope)];
  return {
    exact,
    chosen: exact ? chosen : chosen.slice(0, 1),
    history: stored(`log_validFrom_filter_${module}_${scope}`) ?? "day",
  };
}

/** The severities a search sends: those chosen, or every one up to the chosen. */
function sent(filter: Filter): string[] {
  if (filter.exact) return filter.chosen;
  const chosen = filter.chosen[0];
  if (!chosen) return [];
  return SEVERITIES.slice(0, SEVERITIES.indexOf(chosen) + 1);
}

/** What a search sends beyond the grid's request, but for `validFrom`: the severities. */
function filtered(
  request: SearchRequest,
  filter: Filter,
): Record<string, unknown> {
  const extra: Record<string, unknown> = { ...request };
  const severities = sent(filter);
  if (severities.length > 0) extra.severity = severities;
  return extra;
}

function logGrid(t: (text: string) => string): FormGrid {
  const column = (id: string, label: string, visible = true) => ({
    "column-id": id,
    label,
    type: "string",
    visible: visible ? "true" : "false",
    sortable: "false",
    identifier: "false",
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-log",
    fields: [
      column("timestamp", t("Date")),
      column("facility", t("Facility"), false),
      column("severity", t("Severity")),
      column("process_name", t("Process")),
      column("pid", t("PID"), false),
      column("line", t("Line")),
      { ...column("rnum", ""), identifier: "true", formatter: "page" },
    ],
  };
}

export function DiagnosticsLog() {
  const t = useTranslations();
  const titleId = useId();
  const { pathname } = useLocation();
  const [, , , module = "core", scope = "core"] = pathname.split("/").slice(1);
  const [filter, setFilter] = useState(() => restored(module, scope));
  const [phrase, setPhrase] = useState("");
  const [reload, setReload] = useState(0);
  const [jump, setJump] = useState<{ row: number }>();
  const [asking, setAsking] = useState(false);
  const base = `/api/diagnostics/log/${module}/${scope}`;

  const change = (next: Filter) => {
    setFilter(next);
    store(`log_severity_${module}_${scope}`, next.chosen.join(","));
    store(`log_validFrom_filter_${module}_${scope}`, next.history);
  };
  const toggle = () => {
    const exact = !filter.exact;
    // The current choice, or the highest of several, carries over.
    const last = filter.chosen.at(-1);
    store(`log_filter_exact_${module}_${scope}`, exact ? "1" : null);
    store(`log_severity_${module}_${scope}`, last ?? "");
    setFilter({ ...filter, exact, chosen: last ? [last] : [] });
  };
  const requestHandler = useCallback(
    (request: SearchRequest) => {
      const extra = filtered(request, filter);
      const back = HISTORY[filter.history];
      if (back !== undefined) extra.validFrom = Date.now() / 1000 - back;
      return extra;
    },
    [filter],
  );
  // `validFrom` is from the moment the search is sent, so no two bodies are alike: the lines
  // are kept under the History choice it stands for instead.
  const searchKey = useCallback(
    (request: SearchRequest) => ({
      ...filtered(request, filter),
      history: filter.history,
    }),
    [filter],
  );
  const onPhrase = useCallback((searched: string) => setPhrase(searched), []);

  const download = (() => {
    const params: string[] = [];
    if (phrase !== "")
      params.push(`searchPhrase=${encodeURIComponent(phrase)}`);
    const severities = sent(filter);
    if (severities.length > 0)
      params.push(`severity=${encodeURIComponent(severities.join(","))}`);
    return params.length
      ? `${base}/export?${params.join("&")}`
      : `${base}/export`;
  })();
  const flush = async () => {
    try {
      await call<unknown>("POST", `${base}/clear`, {});
    } finally {
      setAsking(false);
      setReload((count) => count + 1);
    }
  };
  // "Go to page": every line shown again, and the page this one is on.
  const page = (row: Row) => {
    const debug = sent(filter).includes("Debug");
    if (phrase === "" && debug) return "";
    return (
      <Tooltip title={t("Go to page")}>
        <IconButton
          size="small"
          aria-label={t("Go to page")}
          onClick={() => {
            change(
              filter.exact
                ? { ...filter, chosen: [] }
                : { ...filter, chosen: ["Debug"] },
            );
            setJump({ row: Number(shownValue(row, "rnum")) });
          }}
        >
          <ArrowForwardIcon fontSize="small" />
        </IconButton>
      </Tooltip>
    );
  };
  const severityId = useId();
  const historyId = useId();
  const pick = (event: ChangeEvent<HTMLSelectElement>) =>
    change({
      ...filter,
      chosen: [...event.target.selectedOptions].map((option) => option.value),
    });

  const filters = (
    <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
      <FormControl size="small" sx={{ width: 200 }}>
        <InputLabel shrink htmlFor={severityId}>
          {t("Severity")}
        </InputLabel>
        <NativeSelect
          key={filter.exact ? "exact" : "range"}
          value={filter.exact ? filter.chosen : (filter.chosen[0] ?? "")}
          onChange={pick}
          input={<OutlinedInput label={t("Severity")} notched />}
          inputProps={{ id: severityId, multiple: filter.exact }}
        >
          {SEVERITIES.map((severity) => (
            <option key={severity} value={severity}>
              {t(severity)}
            </option>
          ))}
        </NativeSelect>
      </FormControl>
      <Tooltip
        describeChild
        title={t("Toggle between range (max level) and exact severity filter")}
      >
        <Button
          size="small"
          onClick={toggle}
          startIcon={
            filter.exact ? (
              <ToggleOnIcon color="success" />
            ) : (
              <ToggleOffIcon color="error" />
            )
          }
        >
          {t("Multiselect")}
        </Button>
      </Tooltip>
      <FormControl size="small" sx={{ width: 200 }}>
        <InputLabel shrink htmlFor={historyId}>
          {t("History")}
        </InputLabel>
        <NativeSelect
          value={filter.history}
          onChange={(event) =>
            change({ ...filter, history: event.target.value })
          }
          input={<OutlinedInput label={t("History")} notched />}
          inputProps={{ id: historyId }}
        >
          <option value="day">{t("Last day")}</option>
          <option value="week">{t("Last week")}</option>
          <option value="month">{t("Last month")}</option>
          <option value="all">{t("No limit")}</option>
        </NativeSelect>
      </FormControl>
      <Tooltip title={t("Download selection")}>
        <IconButton
          component="a"
          href={download}
          aria-label={t("Download selection")}
        >
          <CloudDownloadIcon />
        </IconButton>
      </Tooltip>
      <Tooltip title={t("Clear log")}>
        <IconButton
          color="primary"
          aria-label={t("Clear log")}
          onClick={() => setAsking(true)}
        >
          <DeleteIcon />
        </IconButton>
      </Tooltip>
    </Stack>
  );

  const service = serviceOf(module, scope);
  return (
    <>
      {service && (
        <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
          <ServiceControl service={service} />
        </Stack>
      )}
      <ModelGrid
        grid={logGrid(t)}
        select={false}
        rowCounts={[50, 100, 200, 500, 1000, 5000]}
        reload={reload}
        jump={jump}
        requestHandler={requestHandler}
        searchKey={searchKey}
        onPhrase={onPhrase}
        formatters={{ page }}
        actions={filters}
        endpoints={{ search: base, get: "" }}
      />
      <Dialog open={asking} aria-labelledby={titleId}>
        <DialogTitle id={titleId}>{t("Log")}</DialogTitle>
        <DialogContent>
          {t("Do you really want to flush this log?")}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAsking(false)}>{t("No")}</Button>
          <Button
            color="error"
            variant="contained"
            onClick={() => void flush()}
          >
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
