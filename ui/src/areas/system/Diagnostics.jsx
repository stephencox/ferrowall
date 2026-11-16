// System: Diagnostics pages: Services (service.volt), Activity
// (systemactivity.volt) and Statistics (treeview.volt).
import { useMemo, useState } from "react";
import { ChevronDown, ChevronRight, Info, LoaderCircle, Play, RefreshCw, RotateCw, Search, Square } from "lucide-react";
import { useToast } from "../../components/ui.jsx";
import { postJson } from "../../lib/api.js";
import { ServerGrid, useApi } from "./common.jsx";

export function Services() {
  const [busy, setBusy] = useState(null);
  const [version, setVersion] = useState(0);
  const toast = useToast();
  async function run(action, id) {
    setBusy(`${action}:${id}`);
    const response = await postJson(`/api/core/service/${action}/${id}`, {});
    if (response?.result !== "ok") toast(`The service did not ${action}.`, "bad");
    setBusy(null);
    setVersion((value) => value + 1);
  }
  const button = (action, row, Icon, title) => (
    <button key={action} type="button" className="icon" title={title} aria-label={`${title} ${row.name}`} disabled={Boolean(busy)} onClick={() => run(action, row.id)}>
      {busy === `${action}:${row.id}` ? <LoaderCircle size={14} className="spin" /> : <Icon size={14} />}
    </button>
  );
  const columns = [
    { id: "id", label: "ID", hidden: true, sortable: false },
    {
      id: "running",
      label: "",
      width: "70px",
      sortable: false,
      render: (row) => (row.running ? <span className="system-badge ok" title="Running"><Play size={11} /></span> : <span className="system-badge bad" title="Stopped"><Square size={11} /></span>),
    },
    { id: "name", label: "Name" },
    { id: "description", label: "Description" },
    { id: "locked", label: "", hidden: true, sortable: false },
    {
      id: "commands",
      label: "",
      width: "100px",
      sortable: false,
      render: (row) =>
        row.locked
          ? [button("restart", row, RotateCw, "Restart")]
          : row.running
            ? [button("restart", row, RotateCw, "Restart"), button("stop", row, Square, "Stop")]
            : [button("start", row, Play, "Start")],
    },
  ];
  return <ServerGrid search="/api/core/service/search" columns={columns} rowKey="id" version={version} />;
}

const memsize = (value) => {
  const match = String(value ?? "").match(/^([\d.]+)\s*([KMGT]?)/i);
  if (!match) return 0;
  return Number(match[1]) * 1024 ** "KMGT".indexOf(match[2].toUpperCase() || "_") || Number(match[1]);
};

export function Activity() {
  const { data, loading, reload } = useApi("/api/diagnostics/activity/get_activity");
  const [showHeader, setShowHeader] = useState(false);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState(null);
  const [size, setSize] = useState(50);
  const [page, setPage] = useState(0);
  const columns = [
    ["PID", "PID"], ["USERNAME", "USERNAME"], ["PRI", "PRI"], ["NICE", "NICE"], ["SIZE", "SIZE"], ["RES", "RES"],
    ["STATE", "STATE"], ["C", "C"], ["TIME", "TIME"], ["WCPU", "WCPU"], ["COMMAND", "COMMAND"],
  ];
  const rows = useMemo(() => {
    let list = Array.isArray(data?.details) ? data.details : [];
    const needle = query.trim().toLowerCase();
    if (needle) list = list.filter((row) => Object.values(row).some((value) => String(value).toLowerCase().includes(needle)));
    if (sort) {
      list = [...list].sort((a, b) => {
        const order = sort.id === "SIZE" || sort.id === "RES"
          ? memsize(a[sort.id]) - memsize(b[sort.id])
          : String(a[sort.id] ?? "").localeCompare(String(b[sort.id] ?? ""), undefined, { numeric: true });
        return sort.dir === "asc" ? order : -order;
      });
    }
    return list;
  }, [data, query, sort]);
  const shown = size ? rows.slice(page * size, page * size + size) : rows;
  const pages = size ? Math.max(1, Math.ceil(rows.length / size)) : 1;
  return (
    <section className="panel grid">
      <header className="panel-head system-gridhead">
        <div className="grow" />
        <label className="search-box">
          <Search size={15} />
          <input value={query} placeholder="Search" aria-label="Search" onChange={(event) => { setQuery(event.target.value); setPage(0); }} />
        </label>
      </header>
      <div className={loading ? "table-wrap stale" : "table-wrap"}>
        <table>
          <thead>
            <tr>
              {columns.map(([id, label]) => (
                <th key={id}>
                  <button type="button" className="sort" onClick={() => setSort((now) => (now?.id !== id ? { id, dir: "asc" } : now.dir === "asc" ? { id, dir: "desc" } : null))}>
                    {label}{sort?.id === id ? (sort.dir === "asc" ? " ↑" : " ↓") : ""}
                  </button>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {shown.map((row, index) => (
              <tr key={`${row.THR ?? row.PID}-${index}`}>
                {columns.map(([id]) => <td key={id} className={id === "COMMAND" ? "mono" : ""}>{row[id]}</td>)}
              </tr>
            ))}
            {!shown.length ? <tr><td colSpan={columns.length} className="empty">{loading ? "Waiting for data..." : "No results found!"}</td></tr> : null}
          </tbody>
        </table>
      </div>
      <footer className="grid-foot">
        <span className="faint small">{rows.length ? `Showing ${page * size + 1} to ${Math.min(rows.length, page * size + size)} of ${rows.length} entries` : ""}</span>
        <div className="grow" />
        <select aria-label="Rows per page" value={size} onChange={(event) => { setSize(Number(event.target.value)); setPage(0); }}>
          {[50, 100, 200, 500, 1000, 0].map((n) => <option key={n} value={n}>{n || "All"}</option>)}
        </select>
        <button type="button" className="icon" aria-label="Previous page" disabled={page === 0} onClick={() => setPage(page - 1)}><ChevronRight size={16} style={{ transform: "rotate(180deg)" }} /></button>
        <button type="button" className="icon" aria-label="Next page" disabled={page >= pages - 1} onClick={() => setPage(page + 1)}><ChevronRight size={16} /></button>
        {data?.headers ? (
          <button type="button" className={showHeader ? "icon on" : "icon"} title="Show header information" aria-label="Show header information" onClick={() => setShowHeader(!showHeader)}>
            <Info size={15} />
          </button>
        ) : null}
        <button type="button" className="btn" onClick={() => { setShowHeader(false); reload(); }}>
          Refresh {loading ? <LoaderCircle size={14} className="spin" /> : <RefreshCw size={14} />}
        </button>
      </footer>
      {showHeader && Array.isArray(data?.headers) ? <pre className="system-pre">{data.headers.join("\n")}</pre> : null}
    </section>
  );
}

/** treeview.volt: one tab per endpoint, a searchable tree of the JSON reply. */
export function TreeView({ tabs }) {
  const [active, setActive] = useState(tabs[0].name);
  const tab = tabs.find((item) => item.name === active) ?? tabs[0];
  const { data, loading, reload } = useApi(tab.endpoint);
  const [query, setQuery] = useState("");
  return (
    <section className="panel">
      <div className="system-tabs" role="tablist">
        {tabs.map((item) => (
          <button key={item.name} type="button" role="tab" aria-selected={item.name === active} onClick={() => (item.name === active ? reload() : setActive(item.name))}>
            {item.caption} {item.name === active ? (loading ? <LoaderCircle size={12} className="spin" /> : <RefreshCw size={12} />) : null}
          </button>
        ))}
      </div>
      <header className="panel-head">
        <div className="grow" />
        <label className="search-box">
          <Search size={15} />
          <input value={query} placeholder="Search" aria-label="Search tree" onChange={(event) => setQuery(event.target.value)} />
        </label>
      </header>
      <div className="system-tree">
        {data ? <TreeNode label={null} value={data} query={query.trim().toLowerCase()} depth={0} /> : <p className="faint">Loading…</p>}
      </div>
    </section>
  );
}

function matches(label, value, query) {
  if (!query) return true;
  if (String(label ?? "").toLowerCase().includes(query)) return true;
  if (value && typeof value === "object") return Object.entries(value).some(([key, item]) => matches(key, item, query));
  return String(value ?? "").toLowerCase().includes(query);
}

function TreeNode({ label, value, query, depth }) {
  const [open, setOpen] = useState(depth < 1);
  if (!matches(label, value, query)) return null;
  if (value && typeof value === "object") {
    const entries = Object.entries(value);
    const expanded = open || Boolean(query);
    return (
      <div className="system-tree-node">
        {label != null ? (
          <button type="button" className="system-tree-toggle" onClick={() => setOpen(!open)} aria-expanded={expanded}>
            {expanded ? <ChevronDown size={13} /> : <ChevronRight size={13} />} {label}
          </button>
        ) : null}
        {expanded ? (
          <div className={label != null ? "system-tree-children" : ""}>
            {entries.map(([key, item]) => <TreeNode key={key} label={key} value={item} query={query} depth={depth + 1} />)}
          </div>
        ) : null}
      </div>
    );
  }
  return (
    <div className="system-tree-leaf">
      <span className="faint">{label}</span>: <span className="mono">{String(value ?? "")}</span>
    </div>
  );
}
