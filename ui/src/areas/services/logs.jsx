// Diagnostics: log view (views/OPNsense/Diagnostics/log.volt) for the Services log pages.
import { urlHash } from "../../lib/router.js";
import { useMemo, useState, useTransition } from "react";
import { Download, Trash2 } from "lucide-react";
import { session } from "../../lib/api.js";
import { postJson } from "../../lib/api.js";
import { useToast } from "../../components/ui.jsx";
import { RecordGrid, ServiceBar, col, useConfirm } from "./kit.jsx";

const SEVERITIES = ["Emergency", "Alert", "Critical", "Error", "Warning", "Notice", "Informational", "Debug"];
const OFFSETS = { day: 86400, week: 7 * 86400, month: 31 * 86400 };
// LogController::renderPage hooks these scopes up to a service widget.
const SERVICE = { resolver: "unbound", suricata: "ids" };

const read = (key, fallback) => {
  try {
    return localStorage.getItem(key) ?? fallback;
  } catch {
    return fallback;
  }
};
const write = (key, value) => {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    /* storage unavailable */
  }
};

export function LogView({ scope, module = "core" }) {
  const toast = useToast();
  // log.volt: initialSearchPhrase: getUrlHash('search').
  const [initialSearch] = useState(() => urlHash("search") || "");
  const [ask, confirmNode] = useConfirm();
  const store = `${module}_${scope}`;
  const [exact, setExact] = useState(() => read(`log_filter_exact_${store}`, "") === "1");
  const [severity, setSeverity] = useState(() => read(`log_severity_${store}`, "Warning"));
  const [validFrom, setValidFrom] = useState(() => read(`log_validFrom_filter_${store}`, "day"));
  const [reload, setReload] = useState(0);
  const [, start] = useTransition();
  const selected = severity ? severity.split(",").filter(Boolean) : [];
  const levels = exact ? selected : SEVERITIES.slice(0, SEVERITIES.indexOf(selected.at(-1) ?? "Debug") + 1);
  // validFrom is computed per request, like the PHP requestHandler.
  const params = useMemo(() => {
    const body = {};
    if (selected.length) body.severity = levels;
    if (OFFSETS[validFrom]) body.validFrom = Date.now() / 1000 - OFFSETS[validFrom];
    return body;
  }, [severity, exact, validFrom, reload]);
  const url = `/api/diagnostics/log/${module}/${scope}`;
  const columns = [
    col("timestamp", "Date"),
    col("facility", "Facility", { visible: false }),
    col("severity", "Severity", { render: (row) => <span className={`services-sev ${row.severity}`}>{row.severity}</span> }),
    col("process_name", "Process"),
    col("pid", "PID", { visible: false }),
    col("line", "Line"),
  ];

  async function download() {
    const query = new URLSearchParams();
    if (selected.length) query.set("severity", levels.join(","));
    const response = await fetch(`${url}/export${query.size ? `?${query}` : ""}`, { headers: { authorization: `Bearer ${session.token()}` } });
    const blob = await response.blob();
    const link = document.createElement("a");
    link.href = URL.createObjectURL(blob);
    link.download = `${scope}.log`;
    link.click();
    URL.revokeObjectURL(link.href);
  }
  function clear() {
    ask({
      title: "Log",
      text: "Do you really want to flush this log?",
      yes: "Yes",
      onYes: () =>
        start(async () => {
          await postJson(`${url}/clear`);
          toast("Log flushed.");
          setReload((value) => value + 1);
        }),
    });
  }
  const toolbar = (
    <div className="services-toolbar">
      <label className="inline-switch small" title="Toggle between range (max level) and exact severity filter">
        <input
          type="checkbox"
          checked={exact}
          onChange={(event) => {
            const next = event.target.checked;
            setExact(next);
            write(`log_filter_exact_${store}`, next ? "1" : null);
            const last = selected.at(-1) ?? "";
            setSeverity(last);
            write(`log_severity_${store}`, last);
          }}
        />
        Multiselect
      </label>
      <select
        aria-label="Severity"
        multiple={exact}
        size={exact ? 4 : undefined}
        value={exact ? selected : selected.at(-1) ?? ""}
        onChange={(event) => {
          const value = exact ? [...event.target.selectedOptions].map((option) => option.value).join(",") : event.target.value;
          setSeverity(value);
          write(`log_severity_${store}`, value);
        }}
      >
        {!exact ? <option value="">Severity</option> : null}
        {SEVERITIES.map((item) => (
          <option key={item} value={item}>
            {item}
          </option>
        ))}
      </select>
      <select
        aria-label="History"
        value={validFrom}
        onChange={(event) => {
          setValidFrom(event.target.value);
          write(`log_validFrom_filter_${store}`, event.target.value);
        }}
      >
        <option value="day">Last day</option>
        <option value="week">Last week</option>
        <option value="month">Last month</option>
        <option value="all">No limit</option>
      </select>
      <button type="button" className="icon" title="Download selection" aria-label="Download selection" onClick={download}>
        <Download size={15} />
      </button>
      <button type="button" className="icon danger" title="Clear log" aria-label="Clear log" onClick={clear}>
        <Trash2 size={15} />
      </button>
    </div>
  );
  return (
    <>
      {SERVICE[scope] ? <ServiceBar module={SERVICE[scope]} /> : null}
      <RecordGrid url={url} columns={columns} params={params} toolbar={toolbar} reloadKey={reload} pageSizes={[50, 100, 200, 500, 1000, 5000]} sortable={false} initialSearch={initialSearch} />
      {confirmNode}
    </>
  );
}
