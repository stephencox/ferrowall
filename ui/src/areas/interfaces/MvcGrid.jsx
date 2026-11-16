// UIBootgrid as the 26.7 MVC pages use it: server-side search/sort/paging
// (POST search with current/rowCount/sort/searchPhrase), columns from the
// dialog form's grid_view, edit/copy/delete commands, the edit dialog built
// from the same form with option lists from get_item, and the Apply button.
import { useEffect, useMemo, useState, useTransition } from "react";
import {
  ArrowDown, ArrowUp, Check, ChevronLeft, ChevronRight, CopyPlus, LoaderCircle, Pencil, Plus, RefreshCw, Search, Trash2, X,
} from "lucide-react";
import { Modal, Skeleton, Switch, useToast } from "../../components/ui.jsx";
import { failure, getJson, postJson } from "../../lib/api.js";
import { ApplyButton, Confirm, FormField, fieldKey, formFields, gridColumns, initialValue, isOptionNode, optionList, pick, styleVisible } from "./lib.jsx";

const PAGE_SIZES = [7, 14, 20, 50, 100, -1];

export function MvcGrid({ spec }) {
  const toast = useToast();
  const columns = useMemo(() => spec.columns ?? [...(spec.extraColumns ?? []), ...gridColumns(spec.form)], [spec.form, spec.extraColumns, spec.columns]);
  const [shown, setShown] = useState(() => columns.filter((column) => column.visible).map((column) => column.id));
  const [query, setQuery] = useState({ current: 1, rowCount: spec.rowCount ?? 50, sort: spec.sort ?? null, searchPhrase: spec.initialSearch ?? "" });
  const [phrase, setPhrase] = useState(spec.initialSearch ?? "");
  const [data, setData] = useState(null);
  const [version, setVersion] = useState(0);
  const [picked, setPicked] = useState(() => new Set());
  const [editing, setEditing] = useState(null);
  const [confirm, setConfirm] = useState(null);
  const [dirty, setDirty] = useState(false);
  const [busy, start] = useTransition();
  const extra = spec.requestExtra?.() ?? {};
  const extraKey = JSON.stringify(extra);

  useEffect(() => {
    let live = true;
    const body = { current: query.current, rowCount: query.rowCount, searchPhrase: query.searchPhrase, ...extra };
    if (query.sort) body.sort = { [query.sort.id]: query.sort.dir };
    else if (spec.defaultSort) body.sort = spec.defaultSort;
    postJson(spec.search, body)
      .catch((error) => ({ errorMessage: String(error.message || error) }))
      .then((result) => {
        if (!live) return;
        setData(result);
        spec.onData?.(result);
      });
    return () => {
      live = false;
    };
  }, [spec.search, query, version, extraKey]);

  useEffect(() => {
    const timer = setTimeout(() => setQuery((current) => (current.searchPhrase === phrase ? current : { ...current, searchPhrase: phrase, current: 1 })), 300);
    return () => clearTimeout(timer);
  }, [phrase]);

  const reload = () => setVersion((value) => value + 1);
  const rows = Array.isArray(data?.rows) ? data.rows : [];
  const total = Number(data?.total ?? 0);
  const pages = query.rowCount === -1 ? 1 : Math.max(1, Math.ceil(total / query.rowCount));
  const visibleColumns = columns.filter((column) => shown.includes(column.id));
  const commandsFor = (row) => (spec.commands ? spec.commands(row) : true);

  const display = (column, row) => {
    const formatter = spec.formatters?.[column.formatter] ?? spec.formatters?.[column.id];
    if (formatter) return formatter(column, row);
    const value = row[`%${column.id}`] ?? row[column.id];
    if (column.formatter === "isodatetime" && value) {
      const date = new Date(value);
      return Number.isNaN(date.getTime()) ? String(value) : date.toLocaleString();
    }
    if (column.formatter === "boolean" || column.type === "boolean") {
      return value === "1" || value === 1 || value === true ? <Check size={15} aria-label="yes" /> : <X size={15} className="faint" aria-label="no" />;
    }
    if (value == null) return "";
    return typeof value === "object" ? JSON.stringify(value) : String(value);
  };

  function remove(uuids) {
    setConfirm({
      title: spec.noun ? `Delete ${spec.noun}` : "Delete",
      message: uuids.length === 1 ? "Do you really want to delete this item?" : `Do you really want to delete the ${uuids.length} selected items?`,
      onYes: async () => {
        for (const uuid of uuids) {
          const response = await postJson(`${spec.del}/${uuid}`);
          if (response?.result !== "deleted") {
            toast(response?.errorTitle ? `${response.errorTitle}: ${response.errorMessage}` : failure(response, "Not deleted."), "bad");
            break;
          }
          setDirty(true);
        }
        setPicked(new Set());
        reload();
      },
    });
  }

  const sortBy = (id) =>
    setQuery((current) => ({
      ...current,
      sort: current.sort?.id !== id ? { id, dir: "asc" } : current.sort.dir === "asc" ? { id, dir: "desc" } : null,
    }));

  const allPicked = rows.length > 0 && rows.every((row) => picked.has(row.uuid));
  return (
    <section className="panel grid">
      <header className="panel-head">
        <h2>{spec.title}</h2>
        <div className="grow" />
        <div className="ifc-toolbar">
          {spec.toolbar ?? null}
          <label className="search-box">
            <Search size={15} />
            <input value={phrase} placeholder="Search" aria-label="Search" onChange={(event) => setPhrase(event.target.value)} />
          </label>
          <button type="button" className="icon" aria-label="Refresh" title="Refresh" onClick={reload}>
            <RefreshCw size={15} className={busy ? "spin" : ""} />
          </button>
          <select aria-label="Rows per page" value={query.rowCount} onChange={(event) => setQuery({ ...query, rowCount: Number(event.target.value), current: 1 })}>
            {PAGE_SIZES.map((size) => <option key={size} value={size}>{size === -1 ? "All" : size}</option>)}
          </select>
          <ColumnPicker columns={columns} shown={shown} setShown={setShown} />
        </div>
      </header>
      {data === null ? (
        <Skeleton rows={4} />
      ) : data?.errorMessage ? (
        <div className="notice bad"><strong>{data.errorTitle || "Error"}</strong><p>{data.errorMessage}</p></div>
      ) : (
        <div className={busy ? "table-wrap stale" : "table-wrap"}>
          <table>
            <thead>
              <tr>
                {spec.readOnly ? null : (
                  <th className="pick">
                    <input type="checkbox" aria-label="Select all" checked={allPicked} onChange={() => setPicked(allPicked ? new Set() : new Set(rows.map((row) => row.uuid)))} />
                  </th>
                )}
                {visibleColumns.map((column) => (
                  <th key={column.id} style={column.width ? { width: column.width } : undefined} aria-sort={query.sort?.id === column.id ? (query.sort.dir === "asc" ? "ascending" : "descending") : "none"}>
                    <button type="button" className="sort" onClick={() => sortBy(column.id)}>
                      {column.label}
                      {query.sort?.id === column.id ? query.sort.dir === "asc" ? <ArrowUp size={13} /> : <ArrowDown size={13} /> : null}
                    </button>
                  </th>
                ))}
                {spec.readOnly && !spec.rowCommands ? null : <th className="actions">Commands</th>}
              </tr>
            </thead>
            <tbody>
              {rows.map((row, rowIndex) => (
                <tr key={spec.rowKey ? spec.rowKey(row, rowIndex) : row.uuid ?? rowIndex}>
                  {spec.readOnly ? null : (
                    <td className="pick">
                      <input
                        type="checkbox"
                        aria-label="Select row"
                        checked={picked.has(row.uuid)}
                        onChange={() => setPicked((current) => {
                          const next = new Set(current);
                          next.has(row.uuid) ? next.delete(row.uuid) : next.add(row.uuid);
                          return next;
                        })}
                      />
                    </td>
                  )}
                  {visibleColumns.map((column) => <td key={column.id}>{display(column, row)}</td>)}
                  {spec.rowCommands ? <td className="actions">{spec.rowCommands(row, reload)}</td> : null}
                  {spec.readOnly ? null : (
                    <td className="actions">
                      {commandsFor(row) ? (
                        <span className="ifc-cmds">
                          <button type="button" className="icon" aria-label="Edit" title="Edit" onClick={() => setEditing({ uuid: row.uuid })}>
                            <Pencil size={15} />
                          </button>
                          {spec.noCopy ? null : (
                            <button type="button" className="icon" aria-label="Clone" title="Clone" onClick={() => setEditing({ uuid: row.uuid, copy: true })}>
                              <CopyPlus size={15} />
                            </button>
                          )}
                          <button type="button" className="icon danger" aria-label="Delete" title="Delete" onClick={() => remove([row.uuid])}>
                            <Trash2 size={15} />
                          </button>
                        </span>
                      ) : null}
                    </td>
                  )}
                </tr>
              ))}
              {!rows.length ? (
                <tr>
                  <td colSpan={visibleColumns.length + 2} className="empty">No results found</td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </div>
      )}
      <footer className="grid-foot">
        {spec.readOnly ? null : (
          <>
            <button type="button" className="btn primary" aria-label="Add" onClick={() => setEditing({ uuid: null })}>
              <Plus size={15} /> Add
            </button>
            <button type="button" className="btn danger" disabled={!picked.size} onClick={() => remove([...picked])}>
              <Trash2 size={15} /> Delete selected
            </button>
          </>
        )}
        {spec.footer ?? null}
        <div className="grow" />
        <span className="faint small">
          {total ? `Showing ${query.rowCount === -1 ? 1 : (query.current - 1) * query.rowCount + 1} to ${query.rowCount === -1 ? total : Math.min(total, query.current * query.rowCount)} of ${total} entries` : "Showing 0 to 0 of 0 entries"}
        </span>
        <span className="ifc-pager">
          <button type="button" className="icon" aria-label="Previous page" disabled={query.current <= 1} onClick={() => setQuery({ ...query, current: query.current - 1 })}>
            <ChevronLeft size={16} />
          </button>
          <span className="small">{query.current} / {pages}</span>
          <button type="button" className="icon" aria-label="Next page" disabled={query.current >= pages} onClick={() => setQuery({ ...query, current: query.current + 1 })}>
            <ChevronRight size={16} />
          </button>
        </span>
      </footer>
      {spec.apply ? <ApplyButton url={spec.apply} dirty={dirty} onDone={() => { setDirty(false); reload(); }} /> : null}
      {editing ? (
        <EditDialog
          spec={spec}
          editing={editing}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            setDirty(true);
            start(reload);
          }}
        />
      ) : null}
      {confirm ? <Confirm {...confirm} onClose={() => setConfirm(null)} /> : null}
    </section>
  );
}

function ColumnPicker({ columns, shown, setShown }) {
  const [open, setOpen] = useState(false);
  return (
    <span style={{ position: "relative" }}>
      <button type="button" className="btn" aria-expanded={open} onClick={() => setOpen(!open)}>Columns</button>
      {open ? (
        <div className="menu-pop" style={{ position: "absolute", right: 0, zIndex: 5, background: "var(--panel)", border: "1px solid var(--line)", borderRadius: 6, padding: 8, minWidth: 220 }}>
          {columns.map((column) => (
            <label key={column.id} className="inline-switch" style={{ display: "flex", padding: "3px 0" }}>
              <input
                type="checkbox"
                checked={shown.includes(column.id)}
                onChange={() => setShown(shown.includes(column.id) ? shown.filter((id) => id !== column.id) : [...shown, column.id])}
              />
              {column.label}
            </label>
          ))}
        </div>
      ) : null}
    </span>
  );
}

/** Values to post for a nested getNodes() tree and the form's fields. */
export function nestValues(values) {
  const out = {};
  for (const [path, value] of Object.entries(values)) {
    const parts = path.split(".");
    let cursor = out;
    for (const part of parts.slice(0, -1)) cursor = cursor[part] ??= {};
    cursor[parts.at(-1)] = value;
  }
  return out;
}

export function EditDialog({ spec, editing, onClose, onSaved }) {
  const toast = useToast();
  const fields = formFields(spec.form);
  const [nodes, setNodes] = useState(null);
  const [values, setValues] = useState({});
  const [errors, setErrors] = useState({});
  const [advanced, setAdvanced] = useState(false);
  const [pending, start] = useTransition();

  useEffect(() => {
    let live = true;
    getJson(editing.uuid ? `${spec.get}/${editing.uuid}` : spec.get)
      .catch(() => ({}))
      .then((response) => {
        if (!live) return;
        const record = response?.[spec.key] ?? {};
        setNodes(record);
        const initial = {};
        for (const field of fields) {
          if (!field.id || field.type === "header") continue;
          const key = fieldKey(field);
          initial[key] = initialValue(field, pick(record, key));
        }
        setValues(initial);
      });
    return () => {
      live = false;
    };
  }, [editing.uuid]);

  const keys = fields.filter((field) => field.id).map((field) => fieldKey(field));
  const title = `${editing.uuid && !editing.copy ? "Edit" : "Add"} ${spec.noun ?? ""}`.trim();

  function save(event) {
    event.preventDefault();
    start(async () => {
      const posted = {};
      for (const field of fields) {
        if (!field.id || ["header", "info", "ignore"].includes(field.type)) continue;
        posted[fieldKey(field)] = values[fieldKey(field)] ?? "";
      }
      const url = editing.uuid && !editing.copy ? `${spec.set}/${editing.uuid}` : spec.add;
      const response = await postJson(url, { [spec.key]: nestValues(posted) });
      if (response?.result !== "saved") {
        const found = {};
        for (const [name, message] of Object.entries(response?.validations ?? {})) found[name.split(".").slice(1).join(".")] = message;
        setErrors(found);
        toast(response?.errorMessage ? failure(response) : "Please correct the highlighted fields.", "bad");
        return;
      }
      onSaved();
    });
  }

  if (nodes === null) {
    return (
      <Modal title={title} onClose={onClose}>
        <Skeleton rows={6} />
      </Modal>
    );
  }
  const hasAdvanced = fields.some((field) => field.advanced === "true");
  let headerAdvanced = false;
  return (
    <Modal
      title={title}
      onClose={onClose}
      wide
      footer={
        <>
          {hasAdvanced ? (
            <label className="inline-switch">
              <Switch checked={advanced} label="advanced mode" onChange={setAdvanced} /> advanced mode
            </label>
          ) : null}
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="submit" form="ifc-edit" className="btn primary" disabled={pending}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} Save
          </button>
        </>
      }
    >
      <form id="ifc-edit" className="dialog-form" onSubmit={save}>
        {fields.map((field, index) => {
          if (field.type === "header") {
            headerAdvanced = field.advanced === "true";
            return headerAdvanced && !advanced ? null : <h3 key={`h${index}`} className="dialog-header">{field.label}</h3>;
          }
          if (!field.id || field.type === "ignore") return null;
          if ((field.advanced === "true" || headerAdvanced) && !advanced) return null;
          if (!styleVisible(field, values, keys)) return null;
          const key = fieldKey(field);
          const node = pick(nodes, key);
          const options = isOptionNode(node) ? optionList(node) : field.options?.map(([k, label]) => ({ key: k, label })) ?? null;
          const shownValue = field.type === "info" ? nodes[`%${key}`] ?? values[key] : values[key];
          return (
            <FormField
              key={field.id}
              field={field}
              value={shownValue}
              options={options}
              error={errors[key]}
              onChange={(value) => setValues((current) => ({ ...current, [key]: value }))}
            >
              {spec.fieldExtras?.[key]?.({ values, setValues, nodes }) ?? null}
            </FormField>
          );
        })}
      </form>
    </Modal>
  );
}
