// Diagnostics log.volt: one log file with severity and history filters,
// server-side paging through /api/diagnostics/log/<module>/<scope>, export
// and clear.
import { urlHash } from "../../lib/router.js";
import { useMemo, useRef, useState } from "react";
import { ArrowRight, CloudDownload, Trash2 } from "lucide-react";
import { useToast } from "../../components/ui.jsx";
import { postJson } from "../../lib/api.js";
import { ServerGrid, store, useConfirm } from "./common.jsx";

export const severities = ["Emergency", "Alert", "Critical", "Error", "Warning", "Notice", "Informational", "Debug"];
const history = [
  ["day", "Last day"],
  ["week", "Last week"],
  ["month", "Last month"],
  ["all", "No limit"],
];
const offsets = { day: 60 * 60 * 24, week: 7 * 60 * 60 * 24, month: 31 * 60 * 60 * 24 };

// LogController::renderPage: the per-service default severity.
function defaultSeverity(module, scope) {
  const service = module === "core" ? scope : module;
  if (service === "filter") return "Informational";
  if (service === "system") return "Notice";
  return "Warning";
}

export function LogView({ module = "core", scope }) {
  const key = `${module}_${scope}`;
  const toast = useToast();
  const [ask, dialog] = useConfirm();
  const control = useRef(null);
  const [exact, setExact] = useState(() => Boolean(store.get(`log_filter_exact_${key}`)));
  const [picked, setPicked] = useState(() => {
    const saved = store.get(`log_severity_${key}`);
    if (exact) return saved ? saved.split(",").filter(Boolean) : [];
    return saved || defaultSeverity(module, scope);
  });
  const [since, setSince] = useState(() => store.get(`log_validFrom_filter_${key}`, "day"));
  const [version, setVersion] = useState(0);
  // log.volt: initialSearchPhrase: getUrlHash('search').
  const [initialSearch] = useState(() => urlHash("search") || "");
  // Fixed per render cycle: "now" moves only when a filter or reload changes.
  const now = useMemo(() => Date.now() / 1000, [since, picked, version]);

  const selected = exact ? (Array.isArray(picked) ? picked : [picked]) : severities.slice(0, severities.indexOf(picked) + 1);
  const extra = {};
  if ((exact ? selected.length : picked)) extra.severity = selected;
  if (offsets[since]) extra.validFrom = now - offsets[since];

  function choose(value) {
    setPicked(value);
    store.set(`log_severity_${key}`, Array.isArray(value) ? value.join(",") : value);
  }
  function toggleMode() {
    const next = !exact;
    const current = Array.isArray(picked) ? picked.at(-1) ?? defaultSeverity(module, scope) : picked;
    setExact(next);
    store.set(`log_filter_exact_${key}`, next ? "1" : null);
    choose(next ? [current] : current);
  }
  function chooseSince(value) {
    setSince(value);
    store.set(`log_validFrom_filter_${key}`, value);
  }

  const showGoto = (searching) => searching || !selected.includes("Debug");
  const [searching, setSearching] = useState(false);
  function gotoRow(rnum) {
    // bootgrid setPageByRowId: show every severity, no search, then the page holding rnum.
    if (exact) choose([]);
    else choose("Debug");
    const size = control.current?.size || 50;
    control.current?.setPhrase("");
    setTimeout(() => control.current?.setCurrent(Math.max(1, Math.ceil(Number(rnum) / size))), 350);
  }

  function exportLink() {
    const params = [];
    if (control.current?.phrase) params.push(`searchPhrase=${encodeURIComponent(control.current.phrase)}`);
    if (selected.length) params.push(`severity=${encodeURIComponent(selected.join(","))}`);
    return `/api/diagnostics/log/${module}/${scope}/export${params.length ? `?${params.join("&")}` : ""}`;
  }

  async function clear() {
    if (!(await ask("Do you really want to flush this log?", { title: "Log" }))) return;
    const response = await postJson(`/api/diagnostics/log/${module}/${scope}/clear`, {});
    if (response?.status !== "ok") toast("The log was not cleared.", "bad");
    setVersion((value) => value + 1);
  }

  const columns = [
    { id: "timestamp", label: "Date", width: "11em", mono: true },
    { id: "facility", label: "Facility", hidden: true },
    { id: "severity", label: "Severity", width: "110px" },
    { id: "process_name", label: "Process", width: "140px" },
    { id: "pid", label: "PID", hidden: true, width: "4em" },
    { id: "line", label: "Line", className: "system-logline" },
    {
      id: "rnum",
      label: "",
      width: "2.5em",
      render: (row) =>
        showGoto(searching) ? (
          <button type="button" className="icon" title="Go to page" aria-label="Go to page" onClick={() => gotoRow(row.rnum)}>
            <ArrowRight size={14} />
          </button>
        ) : null,
    },
  ];

  const filters = (
    <div className="system-filters">
      <div className="system-severity">
        {exact ? (
          <details className="system-multi">
            <summary>{selected.length ? selected.join(", ") : "Severity"}</summary>
            <div className="system-picker-menu">
              <button type="button" className="btn small" onClick={toggleMode} title="Toggle between range (max level) and exact severity filter">
                Multiselect: on
              </button>
              {severities.map((name) => (
                <label key={name}>
                  <input
                    type="checkbox"
                    checked={selected.includes(name)}
                    onChange={() => choose(selected.includes(name) ? selected.filter((item) => item !== name) : severities.filter((item) => item === name || selected.includes(item)))}
                  />
                  {name}
                </label>
              ))}
            </div>
          </details>
        ) : (
          <>
            <select aria-label="Severity" value={picked} onChange={(event) => choose(event.target.value)}>
              {severities.map((name) => <option key={name} value={name}>{name}</option>)}
            </select>
            <button type="button" className="btn small" onClick={toggleMode} title="Toggle between range (max level) and exact severity filter">
              Multiselect
            </button>
          </>
        )}
      </div>
      <select aria-label="History" value={since} onChange={(event) => chooseSince(event.target.value)}>
        {history.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
      </select>
      <a className="icon" href={exportLink()} title="Download selection" aria-label="Download selection">
        <CloudDownload size={15} />
      </a>
      <button type="button" className="icon danger" title="Clear log" aria-label="Clear log" onClick={clear}>
        <Trash2 size={15} />
      </button>
    </div>
  );

  return (
    <>
      <ServerGrid
        search={`/api/diagnostics/log/${module}/${scope}`}
        initialSearch={initialSearch}
        columns={columns}
        extra={extra}
        rowKey="rnum"
        sizes={[50, 100, 200, 500, 1000, 5000]}
        initialSize={50}
        sortable={false}
        toolbar={filters}
        version={version}
        control={control}
        onLoaded={(data) => setSearching(Boolean(data?.filters))}
        emptyText="No results found!"
      />
      {dialog}
    </>
  );
}
