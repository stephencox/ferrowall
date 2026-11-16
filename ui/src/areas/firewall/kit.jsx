// Shared building blocks for the firewall area: a bootgrid-like grid that
// pages and searches on the server (as OPNsense's UIBootgrid does), and an
// edit dialog driven by the 26.7 form XML (forms.json) plus the option lists
// that the API's get_* call returns (`{key: {value, selected}}`, as PHP's
// getNodes()).
import { useCallback, useEffect, useMemo, useRef, useState, useTransition } from "react";
import {
  ArrowDown, ArrowUp, ArrowUpDown, Check, ChevronLeft, ChevronRight, CopyPlus, Info, LoaderCircle, Pencil, Plus,
  RefreshCw, Search, Square, SquareCheck, Trash2, X,
} from "lucide-react";
import { Modal, Switch, useToast } from "../../components/ui.jsx";
import { ChipActions } from "../../components/Field.jsx";
import { failure, getJson, postJson } from "../../lib/api.js";
import forms from "./forms.json";
import "./firewall.css";

export { forms };

/** Fields of a 26.7 form (`Firewall/dialogFilterRule`). */
export const formFields = (name) => forms[name] ?? [];

/** Grid columns from a form's grid_view entries, like UIBootgrid's form-driven header. */
export function columnsFromForm(name) {
  return formFields(name)
    .filter((field) => field.id && field.type !== "header" && field.grid_view?.ignore !== "true")
    .map((field, index) => ({
      id: field.id.split(".").slice(1).join("."),
      label: field.grid_view?.label || field.label,
      visible: field.grid_view?.visible !== "false",
      formatter: field.grid_view?.formatter,
      type: field.grid_view?.type,
      width: field.grid_view?.width,
      sequence: Number(field.grid_view?.sequence ?? index),
    }))
    .sort((a, b) => a.sequence - b.sequence);
}

// ---------- option dicts ----------

export const isOptionDict = (value) =>
  value && typeof value === "object" && !Array.isArray(value) && Object.values(value).every((item) => item && typeof item === "object" && "value" in item);

/** `{key: {value, selected, optgroup}}` -> [{key, label, selected, group}] */
export function optionList(dict) {
  return Object.entries(dict ?? {}).map(([key, item]) => ({ key, label: String(item.value ?? key), selected: Number(item.selected) === 1, group: item.optgroup }));
}

/** Flatten a get_* record into {field: {value, options?}} (PHP mapDataToFormUI). */
export function flattenRecord(record, prefix = "") {
  const out = {};
  for (const [key, value] of Object.entries(record ?? {})) {
    if (key.startsWith("%")) continue;
    const path = prefix ? `${prefix}.${key}` : key;
    if (isOptionDict(value)) {
      const options = optionList(value);
      out[path] = { value: options.filter((opt) => opt.selected).map((opt) => opt.key).join(","), options };
    } else if (value && typeof value === "object" && !Array.isArray(value)) {
      Object.assign(out, flattenRecord(value, path));
    } else if (Array.isArray(value)) {
      out[path] = { value: value.join(","), options: undefined };
    } else {
      out[path] = { value: value == null ? "" : String(value), descr: record[`%${key}`] };
    }
  }
  return out;
}

// ---------- dialog fields ----------

export function FieldControl({ field, state, onChange, id }) {
  const value = state?.value ?? "";
  const options = state?.options;
  if (field.type === "info") return <p className="field-static" id={id}>{state?.descr || value || ""}</p>;
  if (field.type === "checkbox") return <Switch id={id} checked={value === "1"} label={field.label} onChange={(next) => onChange(next ? "1" : "0")} />;
  if (options && (field.type === "select_multiple" || field.multiple)) {
    return <MultiSelect id={id} value={value} options={options} onChange={onChange} allowNew={field.allownew === "true"} />;
  }
  if (options) {
    const groups = [...new Set(options.map((opt) => opt.group).filter(Boolean))];
    const plain = options.filter((opt) => !opt.group);
    return (
      <select id={id} value={value} onChange={(event) => onChange(event.target.value)}>
        {!options.some((opt) => opt.key === value) ? <option value={value}>{value}</option> : null}
        {plain.map((opt) => <option key={opt.key} value={opt.key}>{opt.label}</option>)}
        {groups.map((group) => (
          <optgroup key={group} label={group}>
            {options.filter((opt) => opt.group === group).map((opt) => <option key={opt.key} value={opt.key}>{opt.label}</option>)}
          </optgroup>
        ))}
      </select>
    );
  }
  if (field.type === "select_multiple") return <MultiSelect id={id} value={value} onChange={onChange} allowNew />;
  if (field.type === "textbox") return <textarea id={id} rows={4} value={value} placeholder={field.hint} onChange={(event) => onChange(event.target.value)} />;
  if (field.type === "password") return <input id={id} type="password" value={value} onChange={(event) => onChange(event.target.value)} />;
  return <input id={id} value={value} placeholder={field.hint || ""} spellCheck={false} onChange={(event) => onChange(event.target.value)} />;
}

/** Chips for a multi-select (selectpicker / tokenizer). */
export function MultiSelect({ id, value, options, onChange, allowNew, placeholder }) {
  const [draft, setDraft] = useState("");
  const items = value ? value.split(",").filter(Boolean) : [];
  const labelOf = (key) => options?.find((opt) => opt.key === key)?.label ?? key;
  const set = (next) => onChange(next.join(","));
  const add = (item) => {
    const clean = item.trim();
    if (clean && !items.includes(clean)) set([...items, clean]);
    setDraft("");
  };
  return (
    <>
    <div className="chips">
      {items.map((item) => (
        <span key={item} className="chip">
          {labelOf(item)}
          <button type="button" aria-label={`Remove ${labelOf(item)}`} onClick={() => set(items.filter((x) => x !== item))}>
            <X size={12} />
          </button>
        </span>
      ))}
      {options && !allowNew ? (
        <select id={id} value="" onChange={(event) => add(event.target.value)} aria-label="Add">
          <option value="">{items.length ? "Add…" : placeholder || "Nothing selected"}</option>
          {options.filter((opt) => !items.includes(opt.key) && opt.key !== "").map((opt) => <option key={opt.key} value={opt.key}>{opt.label}</option>)}
        </select>
      ) : (
        <>
          <input
            id={id}
            value={draft}
            list={options ? `${id}-list` : undefined}
            placeholder={items.length ? "" : placeholder || "Type and press Enter"}
            onChange={(event) => setDraft(event.target.value)}
            onBlur={() => draft && add(draft)}
            onKeyDown={(event) => {
              if (event.key === "Enter" || event.key === ",") {
                event.preventDefault();
                add(draft);
              } else if (event.key === "Backspace" && !draft && items.length) set(items.slice(0, -1));
            }}
          />
          {options ? <datalist id={`${id}-list`}>{options.map((opt) => <option key={opt.key} value={opt.key}>{opt.label}</option>)}</datalist> : null}
        </>
      )}
    </div>
    <ChipActions items={items} set={set} all={options && !allowNew ? options.map((opt) => opt.key).filter((key) => key !== "") : null} />
    </>
  );
}

export function FieldRow({ field, state, onChange, error, showHelp, children }) {
  const [help, setHelp] = useState(false);
  const id = `fw-${field.id}`.replace(/[^a-zA-Z0-9_-]/g, "_");
  const open = showHelp || help;
  return (
    <div className={error ? "field invalid" : "field"} data-field={field.id}>
      <div className="field-label">
        <label htmlFor={id}>{field.label}</label>
        {field.help ? (
          <button type="button" className={open ? "icon help on" : "icon help"} aria-label={`Help for ${field.label}`} onClick={() => setHelp(!help)}>
            <Info size={14} />
          </button>
        ) : null}
      </div>
      <div className="field-control">
        {children ?? <FieldControl id={id} field={field} state={state} onChange={onChange} />}
        {error ? <p className="field-error">{error}</p> : null}
        {open && field.help ? <p className="field-help" dangerouslySetInnerHTML={{ __html: field.help }} /> : null}
      </div>
    </div>
  );
}

/** Validation message for a form field id (`rule.source_net`). */
export const errorFor = (errors, id) => {
  const hit = errors?.[id];
  return hit ? (Array.isArray(hit) ? hit.join(" ") : String(hit)) : "";
};

/**
 * Edit dialog: GET `getUrl[/uuid]`, render the form, POST `{recordKey: values}`
 * to set/uuid (edit) or add (new, copy). `renderField(field, state, onChange)`
 * may return a custom control for a field id.
 */
export function RecordDialog({ title, form, recordKey, api, uuid, copy, presets, onClose, onSaved, renderField, wide = true }) {
  const toast = useToast();
  const fields = typeof form === "string" ? formFields(form) : form;
  const [record, setRecord] = useState(null);
  const [errors, setErrors] = useState({});
  const [advanced, setAdvanced] = useState(false);
  const [fullHelp, setFullHelp] = useState(false);
  const [pending, start] = useTransition();

  useEffect(() => {
    let live = true;
    const url = uuid ? `${api.get}/${uuid}${copy ? "?fetchmode=copy" : ""}` : api.get;
    getJson(url)
      .catch(() => ({}))
      .then((data) => {
        if (!live) return;
        const flat = flattenRecord(data?.[recordKey] ?? {}, recordKey);
        for (const [key, value] of Object.entries(presets ?? {})) {
          const path = `${recordKey}.${key}`;
          flat[path] = { ...(flat[path] ?? {}), value };
        }
        setRecord(flat);
      });
    return () => {
      live = false;
    };
  }, [api.get, uuid, copy, recordKey, presets]);

  const change = useCallback((id, value) => setRecord((current) => ({ ...current, [id]: { ...(current[id] ?? {}), value } })), []);

  if (!record) return <Modal title={title} onClose={onClose}><div className="skeleton"><span /><span /><span /></div></Modal>;

  const hasAdvanced = fields.some((field) => field.advanced === "true");
  function save(event) {
    event.preventDefault();
    const payload = {};
    for (const [path, state] of Object.entries(record)) {
      const key = path.slice(recordKey.length + 1);
      const field = fields.find((item) => item.id === path);
      if (field?.type === "info") continue;
      // nested containers (a.b) are posted as nested objects
      const parts = key.split(".");
      let node = payload;
      parts.slice(0, -1).forEach((part) => {
        node[part] = node[part] ?? {};
        node = node[part];
      });
      node[parts.at(-1)] = state.value ?? "";
    }
    start(async () => {
      const url = uuid && !copy ? `${api.set}/${uuid}` : api.add;
      const response = await postJson(url, { [recordKey]: payload });
      if (response?.result !== "saved") {
        setErrors(response?.validations ?? {});
        toast(failure(response, "Save failed."), "bad");
        return;
      }
      onSaved?.(response);
    });
  }

  let header = null;
  return (
    <Modal
      title={title}
      onClose={onClose}
      wide={wide}
      footer={
        <>
          {hasAdvanced ? (
            <label className="inline-switch">
              <Switch checked={advanced} label="advanced mode" onChange={setAdvanced} /> advanced mode
            </label>
          ) : null}
          <label className="inline-switch">
            <Switch checked={fullHelp} label="full help" onChange={setFullHelp} /> full help
          </label>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="submit" form="fw-record-dialog" className="btn primary" disabled={pending}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} Save
          </button>
        </>
      }
    >
      <form id="fw-record-dialog" className="dialog-form" onSubmit={save}>
        {fields.map((field, index) => {
          if (field.type === "header") {
            header = field;
            return field.advanced === "true" && !advanced ? null : <h3 key={`h${index}`} className="dialog-header">{field.label}</h3>;
          }
          if (!field.id || field.type === "hidden" || field.type === "ignore") return null;
          if ((field.advanced === "true" || header?.advanced === "true") && !advanced) return null;
          if (!(field.id in record) && field.type !== "info") return null;
          const state = record[field.id];
          const custom = renderField?.(field, state, (value) => change(field.id, value), record);
          return (
            <FieldRow key={field.id} field={field} state={state} onChange={(value) => change(field.id, value)} error={errorFor(errors, field.id)} showHelp={fullHelp}>
              {custom}
            </FieldRow>
          );
        })}
      </form>
    </Modal>
  );
}

// ---------- grid ----------

const defaultFormat = (value) => {
  if (value == null) return "";
  if (Array.isArray(value)) return value.map((item) => (typeof item === "object" ? item.name ?? item.value ?? "" : item)).join(", ");
  if (typeof value === "object") return "";
  return String(value);
};

export function BoolMark({ value }) {
  return value === "1" || value === true || value === 1 ? <Check size={15} className="yes" aria-label="yes" /> : <X size={15} className="faint" aria-label="no" />;
}

/**
 * Bootgrid-like grid. Each load POSTs `{current, rowCount, sort, searchPhrase, ...params}`
 * to `api.search`, as UIBootgrid does.
 *
 * columns: [{id, label, formatter?, visible?, width?, sortable?}] (formatter: name in
 *   `formatters`, or "boolean"/"rowtoggle")
 * commands: per-row buttons [{title, icon, onClick(row), show?(row)}]; edit/copy/delete
 *   are added from api.get/api.del unless `readOnly`.
 */
export function BootGrid({
  api, recordKey, form, columns, params, formatters = {}, commands = [], toolbar, rowCount = 50, rowCounts = [50, 100, 200, 500, 1000, -1],
  readOnly, noAdd, noCopy, noDelete, selection = true, onChanged, onLoaded, reloadKey, dialogTitle, renderField, rowClass, presets,
  title, sortable = true, footer, noCommands, empty = "No results found!", searchable = true, toggleField = "enabled", treeRows,
  onSelection, initialSearch = "", initialEdit = null, rowId = "uuid", deleteEach = false,
}) {
  const toast = useToast();
  const cols = useMemo(() => (columns ?? columnsFromForm(form)).filter((col) => col.visible !== false), [columns, form]);
  const [data, setData] = useState({ rows: [], total: 0, current: 1, rowCount: 0 });
  const [loading, setLoading] = useState(true);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(rowCount);
  const [sort, setSort] = useState(null);
  const [phrase, setPhrase] = useState(initialSearch);
  const [picked, setPicked] = useState(() => new Set());
  const [editing, setEditing] = useState(initialEdit);
  const [version, setVersion] = useState(0);
  // bootgrid("getSelectedRows") for page commands outside the grid (alias export).
  useEffect(() => onSelection?.([...picked]), [picked, onSelection]);
  const [, start] = useTransition();
  const paramKey = JSON.stringify(params ?? {});
  const timer = useRef(null);
  const [debounced, setDebounced] = useState("");

  useEffect(() => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setDebounced(phrase), 300);
    return () => clearTimeout(timer.current);
  }, [phrase]);

  useEffect(() => {
    let live = true;
    setLoading(true);
    const body = { current: page, rowCount: size, sort: sort ? { [sort.id]: sort.dir } : {}, searchPhrase: debounced, ...JSON.parse(paramKey) };
    postJson(api.search, body)
      .catch((error) => ({ rows: [], total: 0, errorMessage: String(error.message ?? error) }))
      .then((response) => {
        if (!live) return;
        setData(response ?? { rows: [] });
        setLoading(false);
        onLoaded?.(response);
      });
    return () => {
      live = false;
    };
  }, [api.search, page, size, sort, debounced, paramKey, version, reloadKey]);

  const reload = () => setVersion((v) => v + 1);
  const rows = Array.isArray(data?.rows) ? data.rows : [];
  const total = Number(data?.total ?? rows.length);
  const pages = size > 0 ? Math.max(1, Math.ceil(total / size)) : 1;

  function changed() {
    reload();
    onChanged?.();
  }

  function toggle(row) {
    start(async () => {
      const response = await postJson(`${api.toggle}/${row.uuid}`);
      if (response?.result === "failed" || response?.errorMessage) toast(failure(response, "Toggle failed."), "bad");
      changed();
    });
  }

  /** UIBootgrid "enable/disable selected": `toggle/<uuid>/<1|0>` for each selected row. */
  function toggleSelected(enable) {
    const uuids = [...picked];
    if (!uuids.length) return;
    start(async () => {
      await Promise.all(uuids.map((uuid) => postJson(`${api.toggle}/${uuid}/${enable ? 1 : 0}`)));
      changed();
    });
  }

  function remove(uuids) {
    if (!window.confirm(uuids.length === 1 ? "Do you really want to delete this item?" : `Do you really want to delete ${uuids.length} items?`)) return;
    start(async () => {
      if (deleteEach) {
        // UIBootgrid without batchDelete: one `del/<id>` call per selected row.
        await Promise.all(uuids.map((uuid) => postJson(`${api.del}/${uuid}`)));
      } else {
        const response = await postJson(`${api.del}/${uuids.join(",")}`);
        if (response?.result !== "deleted") toast(failure(response, "The item was not deleted."), "bad");
      }
      setPicked(new Set());
      changed();
    });
  }

  const format = (col, row) => {
    const custom = col.formatter && formatters[col.formatter];
    if (custom) return custom(row[col.id], row, col, { toggle, reload: changed });
    if (col.formatter === "rowtoggle") {
      return <Switch checked={row[col.id] === "1"} label={col.label} onChange={() => toggle(row)} />;
    }
    if (col.formatter === "boolean" || col.type === "boolean") return <BoolMark value={row[col.id]} />;
    return defaultFormat(row[`%${col.id}`] ?? row[col.id]);
  };

  const sortBy = (col) => {
    if (!sortable || col.sortable === false) return;
    setSort((current) => (current?.id !== col.id ? { id: col.id, dir: "asc" } : current.dir === "asc" ? { id: col.id, dir: "desc" } : null));
    setPage(1);
  };

  const builtins = readOnly
    ? []
    : [
        api.get && api.set ? { title: "Edit", icon: Pencil, onClick: (row) => setEditing({ uuid: row.uuid }), show: (row) => !row.is_automatic && !row.legacy } : null,
        api.add && !noCopy ? { title: "Clone", icon: CopyPlus, onClick: (row) => setEditing({ uuid: row.uuid, copy: true }), show: (row) => !row.is_automatic && !row.legacy } : null,
        api.del && !noDelete ? { title: "Delete", icon: Trash2, danger: true, onClick: (row) => remove([row.uuid]), show: (row) => !row.is_automatic && !row.legacy } : null,
      ].filter(Boolean);
  const allCommands = [...commands, ...builtins].map((cmd) => ({ ...cmd, show: (row) => !noCommands?.(row) && (!cmd.show || cmd.show(row)) }));
  const visibleRows = treeRows ? treeRows(rows) : rows;
  const selectable = selection && !readOnly && api.del;
  const allPicked = rows.length > 0 && rows.every((row) => picked.has(row[rowId]));

  return (
    <section className="panel grid fw-grid">
      {title || toolbar || searchable ? (
        <header className="panel-head">
          {title ? <h2>{title}</h2> : null}
          {toolbar}
          <div className="grow" />
          {searchable ? (
            <label className="search-box">
              <Search size={15} />
              <input value={phrase} placeholder="Search" aria-label="Search" onChange={(event) => { setPhrase(event.target.value); setPage(1); }} />
            </label>
          ) : null}
          <button type="button" className="icon" aria-label="Refresh" title="Refresh" onClick={reload}>
            <RefreshCw size={15} className={loading ? "spin" : ""} />
          </button>
        </header>
      ) : null}
      {data?.errorMessage ? <div className="notice bad"><p>{data.errorMessage}</p></div> : null}
      <div className={loading ? "table-wrap stale" : "table-wrap"}>
        <table>
          <thead>
            <tr>
              {selectable ? (
                <th className="pick">
                  <input type="checkbox" aria-label="Select all" checked={allPicked} onChange={() => setPicked(allPicked ? new Set() : new Set(rows.map((row) => row[rowId])))} />
                </th>
              ) : null}
              {cols.map((col) => (
                <th key={col.id} style={col.width ? { width: `${col.width}px` } : undefined} aria-sort={sort?.id === col.id ? (sort.dir === "asc" ? "ascending" : "descending") : "none"}>
                  {sortable && col.sortable !== false ? (
                    <button type="button" className="sort" onClick={() => sortBy(col)}>
                      {col.label}
                      {sort?.id === col.id ? sort.dir === "asc" ? <ArrowUp size={13} /> : <ArrowDown size={13} /> : <ArrowUpDown size={13} className="faint" />}
                    </button>
                  ) : col.label}
                </th>
              ))}
              {allCommands.length ? <th className="actions">Commands</th> : null}
            </tr>
          </thead>
          <tbody>
            {visibleRows.map((row, index) => row.__header ? (
              <tr key={`hdr-${index}`} className="fw-group-row">
                <td colSpan={cols.length + (selectable ? 1 : 0) + (allCommands.length ? 1 : 0)}>{row.__header}</td>
              </tr>
            ) : (
              <tr key={row.uuid ?? index} className={[row[toggleField] === "0" ? "off" : "", rowClass?.(row) ?? ""].join(" ")}>
                {selectable ? (
                  <td className="pick">
                    {!row.is_automatic && !row.legacy && !noCommands?.(row) ? (
                      <input
                        type="checkbox"
                        aria-label="Select row"
                        checked={picked.has(row[rowId])}
                        onChange={() => setPicked((current) => {
                          const next = new Set(current);
                          next.has(row[rowId]) ? next.delete(row[rowId]) : next.add(row[rowId]);
                          return next;
                        })}
                      />
                    ) : null}
                  </td>
                ) : null}
                {cols.map((col) => <td key={col.id} className={col.className ?? ""}>{format(col, row)}</td>)}
                {allCommands.length ? (
                  <td className="actions">
                    {allCommands.filter((cmd) => !cmd.show || cmd.show(row)).map((cmd) => {
                      const Icon = cmd.icon;
                      return (
                        <button key={cmd.title} type="button" className={cmd.danger ? "icon danger" : "icon"} title={cmd.title} aria-label={cmd.title} onClick={() => cmd.onClick(row, { reload: changed, setEditing })}>
                          <Icon size={15} />
                        </button>
                      );
                    })}
                  </td>
                ) : null}
              </tr>
            ))}
            {!rows.length && !loading ? (
              <tr>
                <td colSpan={cols.length + 2} className="empty">{empty}</td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <footer className="grid-foot">
        {!readOnly && api.add && !noAdd ? (
          <button type="button" className="btn primary" title="Add" onClick={() => setEditing({ uuid: null })}>
            <Plus size={15} /> Add
          </button>
        ) : null}
        {selectable && api.toggle ? (
          <>
            <button type="button" className="btn" title="Enable selected" disabled={!picked.size} onClick={() => toggleSelected(true)}>
              <SquareCheck size={15} /> Enable selected
            </button>
            <button type="button" className="btn" title="Disable selected" disabled={!picked.size} onClick={() => toggleSelected(false)}>
              <Square size={15} /> Disable selected
            </button>
          </>
        ) : null}
        {selectable ? (
          <button type="button" className="btn danger" title="Delete selected" disabled={!picked.size} onClick={() => remove([...picked])}>
            <Trash2 size={15} /> Delete selected
          </button>
        ) : null}
        {footer}
        <div className="grow" />
        <span className="faint small">
          {total ? `Showing ${size > 0 ? (page - 1) * size + 1 : 1} to ${size > 0 ? Math.min(total, page * size) : total} of ${total} entries` : "0 entries"}
        </span>
        <select aria-label="Rows per page" value={size} onChange={(event) => { setSize(Number(event.target.value)); setPage(1); }}>
          {rowCounts.map((n) => <option key={n} value={n}>{n > 0 ? n : "All"}</option>)}
        </select>
        <button type="button" className="icon" aria-label="Previous page" disabled={page <= 1} onClick={() => setPage(page - 1)}>
          <ChevronLeft size={16} />
        </button>
        <button type="button" className="icon" aria-label="Next page" disabled={page >= pages} onClick={() => setPage(page + 1)}>
          <ChevronRight size={16} />
        </button>
      </footer>
      {editing ? (
        <RecordDialog
          title={dialogTitle ?? (editing.uuid && !editing.copy ? "Edit" : "Add")}
          form={form}
          recordKey={recordKey}
          api={api}
          uuid={editing.uuid}
          copy={editing.copy}
          presets={editing.uuid ? undefined : presets}
          renderField={renderField}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            changed();
          }}
        />
      ) : null}
    </section>
  );
}

/** OPNsense's base_apply_button: POST the reconfigure/apply endpoint. */
export function ApplyButton({ url, label = "Apply", dirty, onDone, body }) {
  const toast = useToast();
  const [pending, start] = useTransition();
  return (
    <button
      type="button"
      className={dirty ? "btn primary" : "btn"}
      disabled={pending}
      onClick={() =>
        start(async () => {
          const data = await postJson(url, body);
          const ok = data && (data.status === "ok" || String(data.status ?? "").trim().toUpperCase() === "OK" || data.result === "ok" || (data.status && !/fail|error/i.test(String(data.status))));
          if (ok) {
            toast("Changes applied.");
            onDone?.(data);
          } else toast(failure(data, "Apply failed."), "bad");
        })
      }
    >
      {pending ? <LoaderCircle size={15} className="spin" /> : null}
      {label}
    </button>
  );
}

/** "The configuration has been changed" bar, shown after a save until applied. */
export function DirtyBanner({ url, onDone, message = "The configuration has been changed. You must apply the changes in order for them to take effect.", body }) {
  return (
    <div className="apply-banner" role="alert">
      <span>{message}</span>
      <ApplyButton url={url} dirty onDone={onDone} body={body} />
    </div>
  );
}

/** Simple tabs inside a page (PHP nav-tabs). */
export function Tabs({ tabs, active, onChange }) {
  return (
    <nav className="tabs fw-tabs" aria-label="Sections">
      {tabs.map((tab) => (
        <a
          key={tab.id}
          href={`#${tab.id}`}
          aria-current={tab.id === active ? "page" : undefined}
          onClick={(event) => {
            event.preventDefault();
            onChange(tab.id);
          }}
        >
          {tab.label}
        </a>
      ))}
    </nav>
  );
}

/** Small JSON loader hook (GET or POST), with reload. */
export function useApi(url, { method = "GET", body, deps = [], interval } = {}) {
  const [state, setState] = useState({ data: null, loading: true, error: null });
  const [version, setVersion] = useState(0);
  const bodyKey = JSON.stringify(body ?? null);
  useEffect(() => {
    if (!url) return undefined;
    let live = true;
    setState((current) => ({ ...current, loading: true }));
    (method === "POST" ? postJson(url, JSON.parse(bodyKey) ?? {}) : getJson(url))
      .then((data) => live && setState({ data, loading: false, error: null }))
      .catch((error) => live && setState({ data: null, loading: false, error: String(error.message ?? error) }));
    return () => {
      live = false;
    };
  }, [url, method, bodyKey, version, ...deps]);
  useEffect(() => {
    if (!interval) return undefined;
    const id = setInterval(() => setVersion((v) => v + 1), interval);
    return () => clearInterval(id);
  }, [interval]);
  return { ...state, reload: () => setVersion((v) => v + 1) };
}

/** Footer buttons for PHP's CSV import (SimpleFileUploadDlg) and export (window.open download). */
export function CsvButtons({ download, upload, onImported }) {
  const toast = useToast();
  const input = useRef(null);
  async function pick(event) {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    const payload = await file.text();
    const response = await postJson(upload, { payload });
    const problems = response?.validations ?? [];
    if (problems.length) {
      toast(problems.map((item) => `#${item.sequence ?? "?"} ${item.field ? `${item.field}: ` : ""}${item.message}`).join(" "), "bad");
    } else if (response?.status === "failed") {
      toast("Import failed.", "bad");
    } else {
      toast(`Imported: ${response?.inserted ?? 0} added, ${response?.updated ?? 0} updated.`);
    }
    onImported?.(response);
  }
  return (
    <>
      {upload ? (
        <>
          <input ref={input} type="file" accept=".csv,text/csv" hidden onChange={pick} />
          <button type="button" className="btn" title="Import csv" onClick={() => input.current?.click()}>Import csv</button>
        </>
      ) : null}
      {download ? (
        <a className="btn" title="Export as csv" href={download} target="_blank" rel="noreferrer">Export as csv</a>
      ) : null}
    </>
  );
}
