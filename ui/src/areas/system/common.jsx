// Shared pieces for the System area pages: data hooks, a confirm dialog, and
// a bootgrid-like table that pages through a server-side `search` action.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ChevronLeft, ChevronRight, Columns3, LoaderCircle, RefreshCw, Search } from "lucide-react";
import { Modal } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";

/** Fetch `url` (GET or POST body) and re-fetch on `reload()`; no Suspense. */
export function useApi(url, { method = "GET", body, deps = [], interval } = {}) {
  const [state, setState] = useState({ data: null, loading: true, error: null });
  const [tick, setTick] = useState(0);
  const bodyKey = JSON.stringify(body ?? null);
  useEffect(() => {
    if (!url) return undefined;
    let live = true;
    setState((current) => ({ ...current, loading: true }));
    (method === "GET" ? getJson(url) : postJson(url, body ?? {}))
      .then((data) => live && setState({ data, loading: false, error: null }))
      .catch((error) => live && setState({ data: null, loading: false, error: String(error.message || error) }));
    return () => {
      live = false;
    };
  }, [url, method, bodyKey, tick, ...deps]);
  useEffect(() => {
    if (!interval) return undefined;
    const id = setInterval(() => setTick((value) => value + 1), interval);
    return () => clearInterval(id);
  }, [interval]);
  const reload = useCallback(() => setTick((value) => value + 1), []);
  return { ...state, reload };
}

/** A promise-returning confirm dialog: `const [ask, dialog] = useConfirm(); if (await ask("..."))`. */
export function useConfirm() {
  const [pending, setPending] = useState(null);
  const ask = useCallback((message, { title = "Confirm", yes = "Yes", no = "No", danger = true } = {}) =>
    new Promise((resolve) => setPending({ message, title, yes, no, danger, resolve })), []);
  const close = (answer) => {
    pending?.resolve(answer);
    setPending(null);
  };
  const dialog = pending ? (
    <Modal
      title={pending.title}
      onClose={() => close(false)}
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={() => close(false)}>{pending.no}</button>
          <button type="button" className={pending.danger ? "btn danger" : "btn primary"} onClick={() => close(true)}>{pending.yes}</button>
        </>
      }
    >
      {typeof pending.message === "string" ? <p>{pending.message}</p> : pending.message}
    </Modal>
  ) : null;
  return [ask, dialog];
}

// opnsense_bootgrid.js: 50 rows a page, then 100, 200, 500, 1000 and All.
const pageSizes = [50, 100, 200, 500, 1000, -1];

/**
 * Server-side grid: posts { current, rowCount, searchPhrase, sort, ...extra }
 * to `search`, as UIBootgrid does, and renders `columns`
 * ({ id, label, width?, hidden?, render?(row), mono? }).
 */
export function ServerGrid({
  title, search, method = "POST", columns, extra, rowKey = "uuid", sizes = pageSizes, initialSize = 50, toolbar, footer,
  tools, refresh, onLoaded, rowClass, emptyText = "No results found!", searchable = true, sortable = true, version = 0,
  initialSearch = "", control, selection,
}) {
  const [phrase, setPhrase] = useState(initialSearch);
  const [query, setQuery] = useState(initialSearch);
  const [size, setSize] = useState(initialSize);
  const [current, setCurrent] = useState(1);
  const [sort, setSort] = useState(null);
  const [hidden, setHidden] = useState(() => new Set(columns.filter((column) => column.hidden).map((column) => column.id)));
  const [picker, setPicker] = useState(false);
  useEffect(() => {
    const id = setTimeout(() => {
      setQuery(phrase);
      setCurrent(1);
    }, 300);
    return () => clearTimeout(id);
  }, [phrase]);
  const extraKey = JSON.stringify(extra ?? {});
  useEffect(() => setCurrent(1), [extraKey]);
  const body = useMemo(() => ({
    current,
    rowCount: size,
    sort: sort ? { [sort.id]: sort.dir } : {},
    searchPhrase: query,
    ...(extra ?? {}),
  }), [current, size, sort, query, extraKey]);
  const { data, loading, error, reload } = useApi(search, { method, body, deps: [version] });
  const loaded = useRef(onLoaded);
  loaded.current = onLoaded;
  useEffect(() => {
    if (data) loaded.current?.(data, { setCurrent, size });
  }, [data]);
  if (control) control.current = { setCurrent, setPhrase, reload, size, phrase: query };
  const rows = Array.isArray(data?.rows) ? data.rows : Array.isArray(data) ? data : [];
  const total = Number(data?.total ?? rows.length) || 0;
  const pages = size ? Math.max(1, Math.ceil(total / size)) : 1;
  const shown = columns.filter((column) => !hidden.has(column.id));
  // UIBootgrid `selection`/`multiSelect`: a checkbox per row and one for the page.
  const picked = selection?.selected ?? [];
  const pageKeys = rows.map((row) => row?.[rowKey]).filter((key) => key != null);
  const allPicked = pageKeys.length > 0 && pageKeys.every((key) => picked.includes(key));
  const pick = (key) => selection.setSelected(picked.includes(key) ? picked.filter((item) => item !== key) : [...picked, key]);
  useEffect(() => {
    if (selection) selection.setSelected((now) => now.filter((key) => pageKeys.includes(key)));
  }, [data]);
  const first = total ? (current - 1) * size + 1 : 0;
  const last = Math.min(total, (current - 1) * size + rows.length);
  const sortBy = (id) =>
    setSort((now) => (now?.id !== id ? { id, dir: "asc" } : now.dir === "asc" ? { id, dir: "desc" } : null));

  return (
    <section className="panel grid">
      <header className="panel-head system-gridhead">
        {title ? <h2>{title}</h2> : null}
        {tools}
        <div className="grow" />
        {searchable ? (
          <label className="search-box">
            <Search size={15} />
            <input value={phrase} placeholder="Search" aria-label="Search" onChange={(event) => setPhrase(event.target.value)} />
          </label>
        ) : null}
        {toolbar}
        {refresh !== false ? (
          <button type="button" className="icon" title="Refresh" aria-label="Refresh" onClick={reload}>
            {loading ? <LoaderCircle size={15} className="spin" /> : <RefreshCw size={15} />}
          </button>
        ) : null}
        <div className="system-picker">
          <button type="button" className={picker ? "icon on" : "icon"} title="Columns" aria-label="Columns" onClick={() => setPicker(!picker)}>
            <Columns3 size={15} />
          </button>
          {picker ? (
            <div className="system-picker-menu" role="menu">
              {columns.filter((column) => column.label).map((column) => (
                <label key={column.id}>
                  <input
                    type="checkbox"
                    checked={!hidden.has(column.id)}
                    onChange={() => setHidden((now) => {
                      const next = new Set(now);
                      next.has(column.id) ? next.delete(column.id) : next.add(column.id);
                      return next;
                    })}
                  />
                  {column.label}
                </label>
              ))}
            </div>
          ) : null}
        </div>
      </header>
      {error ? <div className="notice bad"><p>{error}</p></div> : null}
      {data?.errorMessage ? <div className="notice bad"><p>{data.errorMessage}</p></div> : null}
      <div className={loading ? "table-wrap stale" : "table-wrap"}>
        <table>
          <thead>
            <tr>
              {selection ? (
                <th style={{ width: "2em" }}>
                  <input type="checkbox" aria-label="Select all" checked={allPicked} onChange={() => selection.setSelected(allPicked ? [] : pageKeys)} />
                </th>
              ) : null}
              {shown.map((column) => (
                <th key={column.id} style={column.width ? { width: column.width } : undefined}>
                  {sortable && column.sortable !== false && column.label ? (
                    <button type="button" className="sort" onClick={() => sortBy(column.id)}>
                      {column.label}
                      {sort?.id === column.id ? (sort.dir === "asc" ? " ↑" : " ↓") : ""}
                    </button>
                  ) : column.label}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((row, index) => (
              <tr key={row?.[rowKey] ?? index} className={rowClass?.(row) ?? ""}>
                {selection ? (
                  <td>
                    <input type="checkbox" aria-label="Select row" checked={picked.includes(row?.[rowKey])} onChange={() => pick(row?.[rowKey])} />
                  </td>
                ) : null}
                {shown.map((column) => (
                  <td key={column.id} className={column.mono ? "mono" : column.className ?? ""}>
                    {column.render ? column.render(row, { reload }) : display(row?.[column.id])}
                  </td>
                ))}
              </tr>
            ))}
            {!rows.length && !loading ? (
              <tr>
                <td colSpan={(shown.length || 1) + (selection ? 1 : 0)} className="empty">{emptyText}</td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <footer className="grid-foot">
        {footer}
        <div className="grow" />
        <span className="faint small">{total ? `Showing ${first} to ${last} of ${total} entries` : "Showing 0 to 0 of 0 entries"}</span>
        <select aria-label="Rows per page" value={size} onChange={(event) => { setSize(Number(event.target.value)); setCurrent(1); }}>
          {sizes.map((n) => <option key={n} value={n}>{n === -1 ? "All" : n}</option>)}
        </select>
        <button type="button" className="icon" aria-label="Previous page" disabled={current <= 1} onClick={() => setCurrent(current - 1)}>
          <ChevronLeft size={16} />
        </button>
        <span className="small">{current} / {pages}</span>
        <button type="button" className="icon" aria-label="Next page" disabled={current >= pages} onClick={() => setCurrent(current + 1)}>
          <ChevronRight size={16} />
        </button>
      </footer>
    </section>
  );
}

export function display(value) {
  if (value == null) return "";
  if (typeof value === "object") return Array.isArray(value) ? value.join(", ") : JSON.stringify(value);
  return String(value);
}

/** localStorage that never throws. */
export const store = {
  get(key, fallback = null) {
    try {
      const value = window.localStorage.getItem(key);
      return value == null ? fallback : value;
    } catch {
      return fallback;
    }
  },
  set(key, value) {
    try {
      if (value == null) window.localStorage.removeItem(key);
      else window.localStorage.setItem(key, value);
    } catch {
      /* storage unavailable */
    }
  },
};
