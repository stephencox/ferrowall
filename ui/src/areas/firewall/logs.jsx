// Firewall: Log Files: General / Plain View (log.volt for core/firewall and
// core/filter), Live View (fw_log.volt) and Overview (fw_stats.volt).
import { rawFragment, routeParts, urlHash } from "../../lib/router.js";
import { useCallback, useEffect, useMemo, useRef, useState, useTransition } from "react";
import { ArrowRight, ChevronLeft, ChevronRight, CloudDownload, Info, LoaderCircle, RefreshCw, Save, Search, Share, Trash2, X } from "lucide-react";
import { Modal, Switch, useToast } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";
import { Tabs } from "./kit.jsx";
import "./diag.css";

const SEVERITIES = ["Emergency", "Alert", "Critical", "Error", "Warning", "Notice", "Informational", "Debug"];
const HISTORY = [
  ["day", "Last day"],
  ["week", "Last week"],
  ["month", "Last month"],
  ["all", "No limit"],
];
const OFFSETS = { day: 60 * 60 * 24, week: 7 * 60 * 60 * 24, month: 31 * 60 * 60 * 24 };

function stored(key, fallback) {
  try {
    return localStorage.getItem(key) ?? fallback;
  } catch {
    return fallback;
  }
}

function store(key, value) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // storage blocked: the filter resets on reload
  }
}

// ---------- General / Plain View ----------

/** log.volt for `/ui/diagnostics/log/<module>/<scope>`. */
export function LogScope({ module = "core", scope, defaultSeverity }) {
  const prefix = `${module}_${scope}`;
  const [exact, setExact] = useState(() => stored(`log_filter_exact_${prefix}`, null) !== null);
  const [severity, setSeverity] = useState(() => {
    const value = stored(`log_severity_${prefix}`, null);
    if (value === null) return exact ? [defaultSeverity] : defaultSeverity;
    return exact ? value.split(",").filter(Boolean) : value.split(",")[0];
  });
  const [validFrom, setValidFrom] = useState(() => stored(`log_validFrom_filter_${prefix}`, "day"));
  // log.volt: initialSearchPhrase: getUrlHash('search').
  const [phrase, setPhrase] = useState(() => urlHash("search") || "");
  const [search, setSearch] = useState(() => urlHash("search") || "");
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(50);
  const [data, setData] = useState({ rows: [], total: 0 });
  const [loading, setLoading] = useState(true);
  const [version, setVersion] = useState(0);
  const [confirm, setConfirm] = useState(false);

  useEffect(() => {
    const id = setTimeout(() => setSearch(phrase), 300);
    return () => clearTimeout(id);
  }, [phrase]);

  const severities = useMemo(() => {
    if (exact) return Array.isArray(severity) ? severity : [severity];
    const index = SEVERITIES.indexOf(severity);
    return index < 0 ? [] : SEVERITIES.slice(0, index + 1);
  }, [exact, severity]);

  useEffect(() => {
    let live = true;
    setLoading(true);
    const request = { current: page, rowCount: size, sort: {}, searchPhrase: search };
    if (severities.length) request.severity = severities;
    if (OFFSETS[validFrom]) request.validFrom = Date.now() / 1000 - OFFSETS[validFrom];
    postJson(`/api/diagnostics/log/${module}/${scope}`, request)
      .catch(() => ({ rows: [] }))
      .then((body) => {
        if (!live) return;
        setData(body && !Array.isArray(body) ? body : { rows: [], total: 0 });
        setLoading(false);
      });
    return () => {
      live = false;
    };
  }, [module, scope, page, size, search, severities, validFrom, version]);

  const changeSeverity = (value) => {
    setSeverity(value);
    store(`log_severity_${prefix}`, Array.isArray(value) ? value.join(",") : value);
    setPage(1);
  };
  const toggleExact = () => {
    const next = !exact;
    const current = Array.isArray(severity) ? severity.at(-1) ?? defaultSeverity : severity;
    setExact(next);
    store(`log_filter_exact_${prefix}`, next ? "1" : null);
    changeSeverity(next ? [current] : current);
  };

  const exportUrl = () => {
    const params = [];
    if (phrase) params.push(`searchPhrase=${encodeURIComponent(phrase)}`);
    if (severities.length) params.push(`severity=${encodeURIComponent(severities.join(","))}`);
    return `/api/diagnostics/log/${module}/${scope}/export${params.length ? `?${params.join("&")}` : ""}`;
  };

  // "Go to page": drop the filters and open the page holding that line.
  const goToRow = (rnum) => {
    if (exact) changeSeverity([]);
    else changeSeverity("Debug");
    setPhrase("");
    setSearch("");
    setPage(Math.max(1, Math.ceil(Number(rnum) / size)));
  };
  const showGoTo = phrase !== "" || !severities.includes("Debug");

  const rows = Array.isArray(data?.rows) ? data.rows : [];
  const total = Number(data?.total ?? rows.length);
  const pages = Math.max(1, Math.ceil(total / size));
  const start = rows.length ? (page - 1) * size + 1 : 0;

  return (
    <section className="panel grid">
      <header className="panel-head">
        <div className="fw-toolbar">
          {exact ? (
            <select multiple aria-label="Severity" value={severity} onChange={(event) => changeSeverity([...event.target.selectedOptions].map((o) => o.value))} size={4}>
              {SEVERITIES.map((item) => <option key={item} value={item}>{item}</option>)}
            </select>
          ) : (
            <select aria-label="Severity" value={severity} onChange={(event) => changeSeverity(event.target.value)}>
              {SEVERITIES.map((item) => <option key={item} value={item}>{item}</option>)}
            </select>
          )}
          <label className="inline-switch" title="Toggle between range (max level) and exact severity filter">
            <Switch checked={exact} label="Multiselect" onChange={toggleExact} /> Multiselect
          </label>
          <select aria-label="History" value={validFrom} onChange={(event) => { setValidFrom(event.target.value); store(`log_validFrom_filter_${prefix}`, event.target.value); setPage(1); }}>
            {HISTORY.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
          </select>
        </div>
        <div className="grow" />
        <label className="search-box">
          <Search size={15} />
          <input value={phrase} placeholder="Search" aria-label="Search" onChange={(event) => { setPhrase(event.target.value); setPage(1); }} />
        </label>
        <button type="button" className="icon" title="Refresh" aria-label="Refresh" onClick={() => setVersion((v) => v + 1)}>
          <RefreshCw size={15} className={loading ? "spin" : ""} />
        </button>
        <a className="btn" href={exportUrl()} title="Download selection" aria-label="Download selection">
          <CloudDownload size={15} />
        </a>
        <button type="button" className="btn primary" title="Clear log" aria-label="Clear log" onClick={() => setConfirm(true)}>
          <Trash2 size={15} />
        </button>
      </header>
      <div className={loading ? "table-wrap stale" : "table-wrap"}>
        <table className="fw-log-table">
          <thead>
            <tr>
              <th style={{ width: "11em" }}>Date</th>
              <th style={{ width: 110 }}>Severity</th>
              <th style={{ width: 140 }}>Process</th>
              <th>Line</th>
              <th style={{ width: "2em" }} />
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.rnum ?? `${row.timestamp}-${row.line}`}>
                <td>{row.timestamp}</td>
                <td>{row.severity}</td>
                <td>{row.process_name}</td>
                <td className="wrap fw-mono">{row.line}</td>
                <td>
                  {showGoTo ? (
                    <button type="button" className="icon" title="Go to page" aria-label="Go to page" onClick={() => goToRow(row.rnum)}>
                      <ArrowRight size={14} />
                    </button>
                  ) : null}
                </td>
              </tr>
            ))}
            {!rows.length && !loading ? (
              <tr>
                <td colSpan={5} className="empty">No results found!</td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <footer className="grid-foot">
        <div className="grow" />
        <span className="faint small">{rows.length ? `Showing ${start} to ${start + rows.length - 1}` : "0 entries"}</span>
        <select aria-label="Rows per page" value={size} onChange={(event) => { setSize(Number(event.target.value)); setPage(1); }}>
          {[50, 100, 200, 500, 1000, 5000].map((n) => <option key={n} value={n}>{n}</option>)}
        </select>
        <button type="button" className="icon" aria-label="Previous page" disabled={page <= 1} onClick={() => setPage(page - 1)}>
          <ChevronLeft size={16} />
        </button>
        <button type="button" className="icon" aria-label="Next page" disabled={page >= pages} onClick={() => setPage(page + 1)}>
          <ChevronRight size={16} />
        </button>
      </footer>
      {confirm ? (
        <ClearDialog
          onClose={() => setConfirm(false)}
          onYes={async () => {
            await postJson(`/api/diagnostics/log/${module}/${scope}/clear`);
            setVersion((v) => v + 1);
          }}
        />
      ) : null}
    </section>
  );
}

function ClearDialog({ onClose, onYes }) {
  const [pending, start] = useTransition();
  return (
    <Modal
      title="Log"
      onClose={onClose}
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>No</button>
          <button type="button" className="btn danger" disabled={pending} onClick={() => start(async () => { await onYes(); onClose(); })}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} Yes
          </button>
        </>
      }
    >
      <p>Do you really want to flush this log?</p>
    </Modal>
  );
}

// ---------- Live View ----------

const FIELDS = [
  ["action", "action"], ["interface", "interface"], ["dir", "dir"], ["__timestamp__", "Time"], ["src", "src"],
  ["srchostname", "srchostname"], ["srcport", "src_port"], ["dst", "dst"], ["dsthostname", "dsthostname"],
  ["dstport", "dst_port"], ["__addr__", "address"], ["__port__", "port"], ["protoname", "protoname"],
  ["label", "label"], ["rid", "rule id"], ["tcpflags", "tcpflags"],
];
const OPERATORS = [
  ["~", "contains"],
  ["=", "is"],
  ["!~", "does not contain"],
  ["!=", "is not"],
];
const STATUS = { pass: "pass", nat: "nat", rdr: "nat", binat: "nat", block: "block" };
const SEED = 10000;
/** fw_log.volt's grid columns: id, header, default width, hidden by default. */
const LIVE_COLUMNS = [
  { id: "interface", label: "Interface", width: 80 },
  { id: "dir", label: "", width: 48 },
  { id: "__timestamp__", label: "Time", width: 150 },
  { id: "protoname", label: "Protocol", width: 80 },
  { id: "src", label: "Source" },
  { id: "srchostname", label: "Source Hostname", hidden: true },
  { id: "dst", label: "Destination" },
  { id: "dsthostname", label: "Destination Hostname", hidden: true },
  { id: "action", label: "Action", width: 80 },
  { id: "label", label: "Label", width: 350 },
  { id: "status", label: "Status", hidden: true },
  { id: "__info__", label: "", width: 56 },
];
const IN_FLIGHT = "<in-flight>";

function storedJson(key, fallback) {
  try {
    const value = JSON.parse(localStorage.getItem(key) ?? "null");
    return value ?? fallback;
  } catch {
    return fallback;
  }
}

function storeJson(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // per-viewer convenience only
  }
}

/** Column visibility picker (the bootgrid action bar's column dropdown). */
function ColumnPicker({ visible, onChange }) {
  return (
    <details className="fw-col-picker">
      <summary className="btn" title="Columns" aria-label="Columns">Columns</summary>
      <div className="fw-col-menu" role="menu">
        {LIVE_COLUMNS.filter((col) => col.label).map((col) => (
          <label key={col.id} className="fw-col-item">
            <input type="checkbox" checked={visible.includes(col.id)} onChange={(event) => onChange(col.id, event.target.checked)} /> {col.label}
          </label>
        ))}
      </div>
    </details>
  );
}

/** A header cell whose right edge drags to resize the column (tabulator resizable columns). */
function ResizableHeader({ column, width, onResize }) {
  const start = useRef(null);
  return (
    <th style={width ? { width } : undefined}>
      {column.label}
      <span
        className="fw-col-resize"
        role="separator"
        aria-orientation="vertical"
        aria-label={column.label ? `Resize ${column.label}` : "Resize column"}
        onPointerDown={(event) => {
          event.preventDefault();
          event.currentTarget.setPointerCapture(event.pointerId);
          start.current = { x: event.clientX, width: event.currentTarget.parentElement.getBoundingClientRect().width };
        }}
        onPointerMove={(event) => {
          if (!start.current) return;
          onResize(Math.max(30, Math.round(start.current.width + event.clientX - start.current.x)));
        }}
        onPointerUp={() => {
          start.current = null;
        }}
      />
    </th>
  );
}

function predicate(field, operator, value) {
  const needle = String(value ?? "").toLowerCase().trim();
  let regex = null;
  if (operator === "~" || operator === "!~") {
    try {
      regex = new RegExp(needle, "i");
    } catch {
      regex = null;
    }
  }
  return (item) => {
    const hay = String(item?.[field] ?? "");
    switch (operator) {
      case "~":
        return regex ? regex.test(hay) : false;
      case "!~":
        return regex ? !regex.test(hay) : true;
      case "=":
        return hay.toLowerCase() === needle;
      case "!=":
        return hay.toLowerCase() !== needle;
      default:
        return true;
    }
  };
}

function filterFn(filters, mode, query) {
  const preds = filters.map((f) => {
    if (Array.isArray(f.field)) {
      const fns = f.field.map((field) => predicate(field, f.operator, f.value));
      return f.operator.includes("!") ? (item) => fns.every((fn) => fn(item)) : (item) => fns.some((fn) => fn(item));
    }
    return predicate(f.field, f.operator, f.value);
  });
  const q = query.trim().toLowerCase();
  return (record) => {
    if (!preds.length && !q) return true;
    if (preds.length && !(mode === "OR" ? preds.some((p) => p(record)) : preds.every((p) => p(record)))) return false;
    return !q || Object.values(record).some((v) => String(v ?? "").toLowerCase().includes(q));
  };
}

const fieldText = (field) => (Array.isArray(field) ? field.join(" or ") : field);

/** Template filter string `field<op>value` back into a filter (fw_log.volt parseTemplate). */
function parseTemplate(template, names) {
  const mode = template.or === "1" ? "OR" : "AND";
  const filters = String(template.filters ?? "")
    .split(",")
    .filter(Boolean)
    .map((val) => {
      const parts = val.split(/(!=|!~|=|~)/);
      const combined = parts[0].match(/^\s*(\w+)\s+(or|and)\s+(\w+)\s*$/i);
      let field = combined ? [combined[1], combined[3]] : parts[0];
      let format;
      if (field === "__addr__") field = ["src", "dst"];
      else if (field === "__port__") field = ["srcport", "dstport"];
      else if (field === "interface" || field === "interface_name") {
        format = names[parts[2]];
        field = "interface";
      }
      return { field, operator: parts[1], value: parts[2] ?? "", format };
    });
  return { filters, mode };
}

export function FirewallLiveView() {
  const toast = useToast();
  const [names, setNames] = useState({});
  const [buffer, setBuffer] = useState([]);
  const [loading, setLoading] = useState(true);
  const [poll, setPoll] = useState(true);
  const [lookup, setLookup] = useState(false);
  const [hostnames, setHostnames] = useState({});
  const [mode, setMode] = useState("AND");
  // fw_log.volt: "#field=…&operator=…&value=…" (the rules page's "View log entries") adds that
  // filter once the table is built, then the fragment is dropped (history.replaceState).
  const [filters, setFilters] = useState(() => {
    const params = new URLSearchParams(rawFragment());
    const [field, operator, value] = ["field", "operator", "value"].map((key) => params.get(key));
    if (!(field && operator && value)) return [];
    window.history.replaceState(null, "", `#${routeParts().path}`);
    return [{ field, operator, value }];
  });
  const [query, setQuery] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [field, setField] = useState("action");
  const [operator, setOperator] = useState("~");
  const [value, setValue] = useState("");
  const [iface, setIface] = useState("");
  const [tableSize, setTableSize] = useState(() => Number(stored("fw_live_table_size", "25")));
  const [historySize, setHistorySize] = useState(() => Number(stored("fw_live_history_size", "10000")));
  const [templates, setTemplates] = useState([]);
  // "__choose__": nothing picked yet, the selectpicker title "Choose template".
  const [template, setTemplate] = useState("__choose__");
  const noTemplate = template === "__none__" || template === "__choose__";
  const [staging, setStaging] = useState(false);
  const [templateName, setTemplateName] = useState("");
  const [details, setDetails] = useState(null);
  const [visible, setVisible] = useState(() => {
    const saved = storedJson("fw_live_columns", null);
    return Array.isArray(saved) ? saved : LIVE_COLUMNS.filter((col) => !col.hidden).map((col) => col.id);
  });
  const [widths, setWidths] = useState(() => storedJson("fw_live_widths", {}));
  const bufferRef = useRef([]);
  const historyRef = useRef(historySize);
  historyRef.current = historySize;

  useEffect(() => {
    const id = setTimeout(() => setDebouncedQuery(query), 250);
    return () => clearTimeout(id);
  }, [query]);

  const fetchLog = useCallback(async (digest, limit) => {
    // fw_log.volt: ajaxGet('/api/diagnostics/firewall/log/', {digest, limit}) sends both, empty or not.
    const params = new URLSearchParams({ digest: digest ?? "", limit: limit ? String(limit) : "" });
    const data = await getJson(`/api/diagnostics/firewall/log/?${params}`);
    return Array.isArray(data) ? data : [];
  }, []);

  const push = useCallback((records) => {
    const next = [...records, ...bufferRef.current].slice(0, historyRef.current);
    bufferRef.current = next;
    setBuffer(next);
  }, []);

  // interface names first, then the seed, then poll every second (as the volt does)
  useEffect(() => {
    let live = true;
    getJson("/api/diagnostics/interface/get_interface_names")
      .catch(() => ({}))
      .then(async (map) => {
        if (!live) return;
        setNames(map && !Array.isArray(map) ? map : {});
        const seed = await fetchLog(null, SEED).catch(() => []);
        if (!live) return;
        bufferRef.current = seed.slice(0, historyRef.current);
        setBuffer(bufferRef.current);
        setLoading(false);
      });
    return () => {
      live = false;
    };
  }, [fetchLog]);

  useEffect(() => {
    if (!poll || loading) return undefined;
    let live = true;
    let timer;
    const tick = async () => {
      const last = bufferRef.current[0]?.__digest__ ?? null;
      const data = await fetchLog(last).catch(() => []);
      if (!live) return;
      if (data.length && data[0].__digest__ !== last) {
        if (last) data.pop(); // includes the last seen digest as its last item
        push(data);
      }
      timer = setTimeout(tick, 1000);
    };
    timer = setTimeout(tick, 1000);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [poll, loading, fetchLog, push]);

  const loadTemplates = useCallback(async (select) => {
    const data = await getJson("/api/diagnostics/lvtemplate/search_item").catch(() => ({}));
    setTemplates(Array.isArray(data?.rows) ? data.rows : []);
    setStaging(false);
    setTemplateName("");
    setTemplate(select ?? "__choose__");
  }, []);
  useEffect(() => {
    loadTemplates();
  }, [loadTemplates]);

  // tg-lookup: resolve the addresses in view, at most 50 per reverse_lookup call;
  // an address that does not resolve shows as itself, a failed call is retried.
  useEffect(() => {
    if (!lookup) return;
    const wanted = [...new Set(buffer.slice(0, tableSize).flatMap((row) => [row.src, row.dst]))].filter((ip) => ip && !(ip in hostnames));
    if (!wanted.length) return;
    setHostnames((current) => ({ ...current, ...Object.fromEntries(wanted.map((ip) => [ip, IN_FLIGHT])) }));
    for (let index = 0; index < wanted.length; index += 50) {
      const batch = wanted.slice(index, index + 50);
      const params = batch.map((ip) => `address[]=${encodeURIComponent(ip)}`).join("&");
      getJson(`/api/diagnostics/dns/reverse_lookup?${params}`)
        .then((data) => {
          const ok = data && typeof data === "object" && !Array.isArray(data);
          setHostnames((current) => ({ ...current, ...Object.fromEntries(batch.map((ip) => [ip, ok ? data[ip] || ip : ip])) }));
        })
        .catch(() =>
          setHostnames((current) => {
            const next = { ...current };
            for (const ip of batch) delete next[ip];
            return next;
          }),
        );
    }
  }, [lookup, buffer, tableSize, hostnames]);

  // Lookup swaps the address columns for the hostname columns (unsetColumns / setColumns).
  function toggleLookup(on) {
    setLookup(on);
    setVisible((current) => {
      const [drop, add] = on ? [["src", "dst"], ["srchostname", "dsthostname"]] : [["srchostname", "dsthostname"], ["src", "dst"]];
      return LIVE_COLUMNS.map((col) => col.id).filter((id) => (current.includes(id) && !drop.includes(id)) || add.includes(id));
    });
  }

  function showColumn(id, on) {
    setVisible((current) => {
      const next = LIVE_COLUMNS.map((col) => col.id).filter((key) => (key === id ? on : current.includes(key)));
      storeJson("fw_live_columns", next);
      return next;
    });
  }

  function resize(id, width) {
    setWidths((current) => {
      const next = { ...current, [id]: width };
      storeJson("fw_live_widths", next);
      return next;
    });
  }

  const resolved = (ip) => {
    const name = hostnames[ip];
    return name && name !== IN_FLIGHT ? name : undefined;
  };

  const records = useMemo(
    () => (lookup ? buffer.map((row) => ({ ...row, srchostname: resolved(row.src), dsthostname: resolved(row.dst) })) : buffer),
    [buffer, hostnames, lookup],
  );
  const shown = useMemo(() => {
    const fn = filterFn(filters, mode, debouncedQuery);
    const out = [];
    for (const record of records) {
      if (fn(record)) out.push(record);
      if (out.length >= tableSize) break;
    }
    return out;
  }, [records, filters, mode, debouncedQuery, tableSize]);

  function apply() {
    if (!value.trim() && field !== "interface") return;
    let next;
    if (field === "__addr__") next = { field: ["src", "dst"], operator, value: value.trim() };
    else if (field === "__port__") next = { field: ["srcport", "dstport"], operator, value: value.trim() };
    else if (field === "interface") next = { field, operator, value: iface || Object.keys(names)[0] || "", format: names[iface || Object.keys(names)[0]] };
    else next = { field, operator, value: value.trim() };
    setFilters((current) => [...current, next]);
  }

  function chooseTemplate(id) {
    setTemplate(id);
    if (id === "__new__") return;
    if (id === "__none__") {
      setFilters([]);
      setMode("AND");
      return;
    }
    const found = templates.find((t) => t.uuid === id);
    if (!found) return;
    const parsed = parseTemplate(found, names);
    setFilters(parsed.filters);
    setMode(parsed.mode);
  }

  async function saveTemplate() {
    const serial = filters.map((f) => `${Array.isArray(f.field) ? f.field.join(" or ") : f.field}${f.operator}${f.value}`).join(",");
    const body = { template: { filters: serial, or: mode === "OR" ? "1" : "0" } };
    if (template === "__new__") {
      if (!templateName.trim()) return;
      const data = await postJson("/api/diagnostics/lvtemplate/add_item/", { template: { name: templateName.trim(), ...body.template } });
      if (data?.result === "saved") loadTemplates(data.uuid);
      else {
        toast(`Template save failed. Message: ${data?.result ?? ""}`, "bad");
        loadTemplates();
      }
    } else if (!noTemplate) {
      const current = templates.find((t) => t.uuid === template);
      const data = await postJson(`/api/diagnostics/lvtemplate/set_item/${template}`, { template: { name: current?.name ?? "", ...body.template } });
      if (data?.result === "saved") loadTemplates(template);
      else {
        toast(`Template edit failed. Message: ${data?.result ?? ""}`, "bad");
        loadTemplates(template);
      }
    }
  }

  async function deleteTemplate() {
    if (noTemplate || template === "__new__") return;
    if (!window.confirm("Do you really want to delete this template?")) return;
    const data = await postJson(`/api/diagnostics/lvtemplate/del_item/${template}`);
    if (data?.result === "deleted") {
      setFilters([]);
      loadTemplates();
    } else toast(`Template delete failed. Result: ${data?.result ?? ""}`, "bad");
  }

  const fmtAddr = (row, side) => {
    const ip = row[side];
    const port = row[`${side}port`];
    return port ? `${String(row.ipversion) === "6" ? `[${ip}]` : ip}:${port}` : ip;
  };
  // "lookup" formatter: the hostname (bracketed when it is an IPv6 address) plus the port.
  const fmtHost = (row, side) => {
    const name = row[`${side}hostname`];
    if (!name) return <LoaderCircle size={13} className="spin" aria-label="resolving" />;
    const port = row[`${side}port`];
    return port ? `${name.includes(":") ? `[${name}]` : name}:${port}` : name;
  };
  const columns = LIVE_COLUMNS.filter((col) => visible.includes(col.id));
  const cell = (row, id) => {
    switch (id) {
      case "interface":
        return names[row.interface] ?? row.interface;
      case "dir":
        return row.dir === "in" ? "In" : "Out";
      case "protoname":
        return String(row.protoname ?? "").toUpperCase();
      case "src":
      case "dst":
        return fmtAddr(row, id);
      case "srchostname":
        return fmtHost(row, "src");
      case "dsthostname":
        return fmtHost(row, "dst");
      case "__info__":
        return (
          <button type="button" className="icon" title="Details" aria-label="Details" onClick={() => setDetails(row)}>
            <Info size={14} />
          </button>
        );
      default:
        return row[id] ?? "";
    }
  };

  // Detail dialog search button: resolve the source/destination hostname rows.
  function lookupDetails() {
    if (!details) return;
    for (const side of ["src", "dst"]) {
      const key = `${side}hostname`;
      if (!(key in details)) continue;
      const ip = details[side];
      const known = resolved(ip);
      if (known) {
        setDetails((current) => (current ? { ...current, [key]: known } : current));
        continue;
      }
      getJson(`/api/diagnostics/dns/reverse_lookup?address=${encodeURIComponent(ip)}`)
        .then((data) => {
          if (data?.[ip] !== undefined) {
            setHostnames((current) => ({ ...current, [ip]: data[ip] }));
            setDetails((current) => (current ? { ...current, [key]: data[ip] } : current));
          }
        })
        .catch(() => {});
    }
  }

  return (
    <section className="panel">
      <div className="fw-log-bar">
        <div>
          <span className="fw-log-muted">Filters</span>
          <div className="row">
            <input value={query} placeholder="Quick search (all fields)…" aria-label="Quick search" onChange={(event) => setQuery(event.target.value)} />
            <button
              type="button"
              className="icon"
              title="Refresh"
              aria-label="Refresh"
              onClick={async () => {
                const last = bufferRef.current[0]?.__digest__ ?? null;
                const data = await fetchLog(last).catch(() => []);
                if (data.length && data[0].__digest__ !== last) {
                  if (last) data.pop();
                  push(data);
                }
              }}
            >
              <RefreshCw size={15} />
            </button>
            <button
              type="button"
              className="icon"
              title="Reset all table dimension modifications and reload the page"
              aria-label="Reset all table dimension modifications"
              onClick={() => {
                // #table-reset: drop the persisted column widths and visibility, start over.
                try {
                  localStorage.removeItem("fw_live_widths");
                  localStorage.removeItem("fw_live_columns");
                } catch {
                  // per-viewer convenience only
                }
                setWidths({});
                setVisible(LIVE_COLUMNS.filter((col) => !col.hidden).map((col) => col.id));
              }}
            >
              <Share size={15} />
            </button>
          </div>
          <div className="row">
            <select aria-label="Field" value={field} onChange={(event) => setField(event.target.value)}>
              {FIELDS.map(([key, label]) => <option key={key} value={key}>{label}</option>)}
            </select>
            <select aria-label="Operator" value={operator} onChange={(event) => setOperator(event.target.value)}>
              {OPERATORS.map(([key, label]) => <option key={key} value={key}>{label}</option>)}
            </select>
            {field === "interface" ? (
              <select aria-label="Interface" value={iface} onChange={(event) => setIface(event.target.value)}>
                {Object.entries(names).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
              </select>
            ) : (
              <input value={value} placeholder="Search…" aria-label="Value" onChange={(event) => setValue(event.target.value)} onKeyDown={(event) => event.key === "Enter" && apply()} />
            )}
            <button type="button" className="btn" onClick={apply}>Apply</button>
          </div>
          <span className="fw-log-muted">Active filters:</span>
          <ul className="fw-log-chips">
            {filters.map((f, index) => (
              <li key={`${fieldText(f.field)}-${index}`} className="fw-log-chip">
                {index ? <span className="fw-log-sep">{mode}</span> : null}
                <span>
                  {fieldText(f.field)} {OPERATORS.find(([k]) => k === f.operator)?.[1] ?? f.operator} “{f.format ?? f.value}”
                </span>
                <button type="button" aria-label="Remove filter" title="Remove filter" onClick={() => setFilters((current) => current.filter((_, i) => i !== index))}>
                  <X size={12} />
                </button>
              </li>
            ))}
          </ul>
        </div>
        <div>
          <span className="fw-log-muted">Templates</span>
          <div className="row">
            {template === "__new__" ? (
              <input value={templateName} placeholder="Template name..." aria-label="Template name" onChange={(event) => setTemplateName(event.target.value)} />
            ) : (
              <select aria-label="Choose template" value={template} onChange={(event) => chooseTemplate(event.target.value)}>
                {staging ? <option value="__new__">New</option> : (
                  <>
                    <option value="__choose__" disabled hidden>Choose template</option>
                    <option value="__none__">None</option>
                  </>
                )}
                {templates.map((t) => <option key={t.uuid} value={t.uuid}>{t.name}</option>)}
              </select>
            )}
            {staging ? (
              <>
                <button type="button" className="icon" title="Save" aria-label="Save template" onClick={saveTemplate}><Save size={15} /></button>
                <button type="button" className="icon" title="Cancel" aria-label="Cancel" onClick={() => { setStaging(false); setTemplate("__choose__"); }}><X size={15} /></button>
              </>
            ) : (
              <>
                <button type="button" className="icon" title="Edit or create a template" aria-label="Stage template" onClick={() => { setStaging(true); if (noTemplate) setTemplate("__new__"); }}>»</button>
                <button type="button" className="icon danger" title="Delete template" aria-label="Delete template" onClick={deleteTemplate}><Trash2 size={15} /></button>
              </>
            )}
          </div>
        </div>
        <div className="grow" />
        <div className="fw-log-toggles">
          <span className="fw-log-muted">Options</span>
          <label className="inline-switch"><Switch checked={poll} label="Auto-refresh" onChange={setPoll} /> Auto-refresh</label>
          <label className="inline-switch"><Switch checked={lookup} label="Lookup hostnames" onChange={toggleLookup} /> Lookup hostnames</label>
          <ColumnPicker visible={visible} onChange={showColumn} />
          <label className="inline-switch"><Switch checked={mode === "OR"} label="Select any of given criteria (or)" onChange={(on) => setMode(on ? "OR" : "AND")} /> Select any of given criteria (or)</label>
          <div className="row">
            <select aria-label="Table size" value={tableSize} onChange={(event) => { setTableSize(Number(event.target.value)); store("fw_live_table_size", event.target.value); }}>
              {[25, 50, 75, 100, 1000, 5000, 10000].map((n) => <option key={n} value={n}>{n}</option>)}
            </select>
            <span className="fw-log-muted">Table size</span>
          </div>
          <div className="row">
            <select aria-label="History size" value={historySize} onChange={(event) => { setHistorySize(Number(event.target.value)); store("fw_live_history_size", event.target.value); }}>
              {[10000, 20000, 30000].map((n) => <option key={n} value={n}>{n}</option>)}
            </select>
            <span className="fw-log-muted">History size</span>
          </div>
        </div>
      </div>
      <div className={loading ? "table-wrap stale" : "table-wrap"}>
        <table className="fw-log-table fw-live-table">
          <thead>
            <tr>
              {columns.map((col) => (
                <ResizableHeader key={col.id} column={col} width={widths[col.id] ?? col.width} onResize={(width) => resize(col.id, width)} />
              ))}
            </tr>
          </thead>
          <tbody>
            {shown.map((row) => (
              <tr key={row.__digest__} className={`fw-log-${STATUS[row.action] ?? "pass"}`}>
                {columns.map((col) => (
                  <td key={col.id} className={["src", "dst", "srchostname", "dsthostname"].includes(col.id) ? "fw-mono" : undefined}>
                    {cell(row, col.id)}
                  </td>
                ))}
              </tr>
            ))}
            {!shown.length ? (
              <tr>
                <td colSpan={columns.length || 1} className="empty">{loading ? "Loading…" : "No results found!"}</td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      {details ? (
        <Modal
          title="Detailed rule info"
          onClose={() => setDetails(null)}
          footer={
            <>
              <button type="button" className="btn" title="Lookup hostnames" aria-label="Lookup hostnames" onClick={lookupDetails}>
                <Search size={15} />
              </button>
              <div className="grow" />
              <button type="button" className="btn" onClick={() => setDetails(null)}>Close</button>
            </>
          }
        >
          <table>
            <tbody>
              {Object.keys(details)
                .sort()
                .filter((key) => !["__spec__", "__host__", "__digest__"].includes(key))
                .map((key) => (
                  <tr key={key}>
                    <td>{key}</td>
                    <td className="fw-mono">
                      {key === "rid" ? (
                        String(details.rid ?? "").length >= 32 ? (
                          <a target="_blank" rel="noreferrer" href={`/firewall_rule_lookup.php?rid=${encodeURIComponent(details.rid)}`}>
                            <Search size={13} /> {details.rid}
                          </a>
                        ) : null
                      ) : Array.isArray(details[key]) ? (
                        details[key].join(",")
                      ) : (
                        String(details[key] ?? "")
                      )}
                    </td>
                  </tr>
                ))}
            </tbody>
          </table>
        </Modal>
      ) : null}
    </section>
  );
}

// ---------- Overview ----------

const GROUPS = [
  ["action", "Actions"],
  ["interface", "Interfaces"],
  ["protoname", "Protocols"],
  ["src", "Source IPs"],
  ["dst", "Destination IPs"],
  ["srcport", "Source Ports"],
  ["dstport", "Destination Ports"],
];

function Donut({ rows, hover, setHover }) {
  const total = rows.reduce((sum, row) => sum + row.value, 0) || 1;
  let angle = -Math.PI / 2;
  const radius = 90;
  const inner = radius * 0.35;
  const arc = (start, end) => {
    const large = end - start > Math.PI ? 1 : 0;
    const p = (r, a) => `${100 + r * Math.cos(a)} ${100 + r * Math.sin(a)}`;
    return `M ${p(radius, start)} A ${radius} ${radius} 0 ${large} 1 ${p(radius, end)} L ${p(inner, end)} A ${inner} ${inner} 0 ${large} 0 ${p(inner, start)} Z`;
  };
  return (
    <svg viewBox="0 0 200 200" role="img" aria-label="Distribution">
      {rows.length === 1 ? (
        <circle cx="100" cy="100" r={(radius + inner) / 2} fill="none" stroke="var(--series-1)" strokeWidth={radius - inner} />
      ) : (
        rows.map((row, index) => {
          const start = angle;
          const end = angle + (row.value / total) * Math.PI * 2;
          angle = end;
          const mid = (start + end) / 2;
          const share = row.value / total;
          return (
            <g key={`${row.label}-${index}`} className={hover !== null && hover !== index ? "fw-ov-slice dim" : "fw-ov-slice"} onPointerEnter={() => setHover(index)} onPointerLeave={() => setHover(null)}>
              <path d={arc(start, end)} fill={`var(--series-${(index % 8) + 1})`} stroke="var(--panel)" strokeWidth="1">
                <title>{`${row.label}: ${row.value}`}</title>
              </path>
              {share >= 0.05 ? (
                <text x={100 + ((radius + inner) / 2) * Math.cos(mid)} y={100 + ((radius + inner) / 2) * Math.sin(mid)} textAnchor="middle" dominantBaseline="middle" fontSize="9" fill="#fff">
                  {`${Math.round(share * 100)}%`}
                </text>
              ) : null}
            </g>
          );
        })
      )}
    </svg>
  );
}

export function FirewallOverview() {
  const [group, setGroup] = useState(() => {
    // fw_stats.volt: the fragment picks the tab (`#src`), else #action.
    const linked = routeParts().fragment;
    if (GROUPS.some(([id]) => id === linked)) return linked;
    const saved = stored("fw_overview_tab", "action");
    return GROUPS.some(([id]) => id === saved) ? saved : "action";
  });
  const [rows, setRows] = useState(null);
  const [hover, setHover] = useState(null);
  useEffect(() => {
    let live = true;
    setRows(null);
    getJson(`/api/diagnostics/firewall/stats?group_by=${group}`)
      .then((body) => live && setRows(Array.isArray(body) ? body.map((row) => ({ label: String(row.label), value: Number(row.value) || 0 })) : []))
      .catch(() => live && setRows([]));
    return () => {
      live = false;
    };
  }, [group]);
  const heading = GROUPS.find(([id]) => id === group)?.[1] ?? "";
  return (
    <>
      <Tabs tabs={GROUPS.map(([id, label]) => ({ id, label }))} active={group} onChange={(id) => { setGroup(id); store("fw_overview_tab", id); window.history.replaceState(null, "", `#${routeParts().path}!${id}`); }} />
      <section className="panel">
        {rows === null ? (
          <p className="faint fw-section">Loading…</p>
        ) : (
          <div className="fw-ov">
            {rows.length ? <Donut rows={rows} hover={hover} setHover={setHover} /> : <p className="faint">No log entries.</p>}
            <table>
              <thead>
                <tr>
                  <th>{heading}</th>
                  <th className="num">#</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((row, index) => (
                  <tr key={`${row.label}-${index}`} onPointerEnter={() => setHover(index)} onPointerLeave={() => setHover(null)}>
                    <td>
                      <i className="fw-ov-legend" style={{ background: `var(--series-${(index % 8) + 1})` }} />
                      {row.label}
                    </td>
                    <td className="num">{row.value}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </>
  );
}

const LogFirewall = () => <LogScope module="core" scope="firewall" defaultSeverity="Warning" />;
const LogFilter = () => <LogScope module="core" scope="filter" defaultSeverity="Informational" />;

export const pages = {
  "/ui/diagnostics/log/core/firewall": { feature: null, parts: [{ type: "fwLogGeneral" }] },
  "/ui/diagnostics/firewall/log": { feature: null, parts: [{ type: "fwLiveView" }] },
  "/ui/diagnostics/firewall/stats": { feature: null, parts: [{ type: "fwOverview" }] },
  "/ui/diagnostics/log/core/filter": { feature: null, parts: [{ type: "fwLogPlain" }] },
};

export const parts = {
  fwLogGeneral: LogFirewall,
  fwLogPlain: LogFilter,
  fwLiveView: FirewallLiveView,
  fwOverview: FirewallOverview,
};
