// The PHP MVC page pieces the VPN screens are made of, driven by the 26.7
// form XML (forms.json) and the PHP API shapes: UIBootgrid grids with their
// edit dialogs, base_form settings, the service control widget, the apply
// button and the log viewer.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDown, ArrowUp, Check, ChevronLeft, ChevronRight, Columns3, CopyPlus, Download, Info, KeyRound, LoaderCircle, Pencil, Play,
  Plus, RefreshCw, RotateCw, Search, Square, Trash2, X,
} from "lucide-react";
import { Modal, Switch, useToast } from "../../components/ui.jsx";
import { failure, getJson, postJson } from "../../lib/api.js";
import { useView } from "../../lib/view.js";
import forms from "./forms.json";
import "./vpn.css";
import { urlHash } from "../../lib/router.js";

// ---- PHP node data ----

/** A getNodes() value: plain string, or `{key: {value, selected, optgroup}}` (a list when keys are 0..n). */
export function fromNode(node) {
  if (node && typeof node === "object") {
    const entries = Array.isArray(node) ? node.map((item, index) => [String(index), item]) : Object.entries(node);
    const options = entries.map(([key, item]) => ({ key, label: item?.value ?? "", group: item?.optgroup, selected: Number(item?.selected) === 1 }));
    return { value: options.filter((option) => option.selected).map((option) => option.key).join(","), options };
  }
  return { value: node == null ? "" : String(node), options: null };
}

/** Form fields of a forms.json entry (all tabs flattened when tabbed). */
export function formFields(name) {
  const form = forms[name];
  if (!form) return [];
  if (form.fields) return form.fields;
  return form.tabs.flatMap((tab) => [...tab.fields, ...(tab.subtabs ?? []).flatMap((sub) => sub.fields)]);
}

const lastKey = (id) => id.split(".").slice(1).join(".");
const isTrue = (text) => String(text ?? "").toLowerCase() === "true";

/** Map getNodes() data onto a form's field ids (`instance.role` reads data.instance.role). */
export function mapForm(fields, data) {
  const values = {};
  const options = {};
  for (const field of fields) {
    if (!field.id) continue;
    let cursor = data;
    for (const part of field.id.split(".")) cursor = cursor == null ? undefined : cursor[part];
    const { value, options: list } = fromNode(cursor);
    values[field.id] = value;
    if (list) options[field.id] = list;
  }
  return { values, options };
}

/** Nest `{"ipsec.general.x": v}` into `{ipsec: {general: {x: v}}}` for a POST. */
export function nestValues(values) {
  const root = {};
  for (const [path, value] of Object.entries(values)) {
    const parts = path.split(".");
    let cursor = root;
    for (const part of parts.slice(0, -1)) cursor = cursor[part] ??= {};
    cursor[parts.at(-1)] = value;
  }
  return root;
}

const validationFor = (validations, id) => {
  const hit = validations?.[id];
  return Array.isArray(hit) ? hit.join(" ") : hit || "";
};

// ---- fields ----

export function MvcField({ field, value, options, onChange, error, extra, fullHelp }) {
  const [help, setHelp] = useState(false);
  const free = isTrue(field.allownew) || String(field.style ?? "").includes("tokenize") || (!options && field.type === "select_multiple");
  const showHelp = (fullHelp || help) && field.help;
  return (
    <div className={`field vpn-field${error ? " invalid" : ""}`} data-field={field.id}>
      <div className="field-label">
        <label htmlFor={field.id}>{field.label}</label>
        {field.help ? (
          <button type="button" className={showHelp ? "icon help on" : "icon help"} aria-label={`Help for ${field.label}`} onClick={() => setHelp(!help)}>
            <Info size={14} />
          </button>
        ) : null}
      </div>
      <div className="field-control">
        <div className="vpn-control">
          <Control field={field} value={value ?? ""} options={free ? null : options} free={free} onChange={onChange} />
          {extra}
        </div>
        {error ? <p className="field-error">{error}</p> : null}
        {showHelp ? <p className="field-help">{field.help}</p> : null}
      </div>
    </div>
  );
}

function Grouped({ options }) {
  const groups = [];
  for (const option of options) {
    const last = groups.at(-1);
    if (last && last.name === (option.group ?? null)) last.items.push(option);
    else groups.push({ name: option.group ?? null, items: [option] });
  }
  return groups.map((group, index) =>
    group.name ? (
      <optgroup key={`${group.name}-${index}`} label={group.name}>
        {group.items.map((option) => <option key={option.key} value={option.key}>{option.label ?? option.key}</option>)}
      </optgroup>
    ) : (
      group.items.map((option) => <option key={option.key} value={option.key}>{option.label ?? option.key}</option>)
    ),
  );
}

function Control({ field, value, options, free, onChange }) {
  const id = field.id;
  if (field.type === "info") return <p className="field-static" id={id}>{value || ""}</p>;
  if (field.type === "checkbox") return <Switch id={id} checked={value === "1"} label={field.label} onChange={(next) => onChange(next ? "1" : "0")} />;
  if (field.type === "dropdown" && options) {
    return (
      <select id={id} value={value} onChange={(event) => onChange(event.target.value)}>
        {!options.some((option) => option.key === value) ? <option value={value}>{value}</option> : null}
        <Grouped options={options} />
      </select>
    );
  }
  if (field.type === "select_multiple" || (free && field.type !== "text")) {
    return <Chips id={id} value={value} options={options} onChange={onChange} hint={field.hint} separator={field.separator} />;
  }
  if (field.type === "textbox") return <textarea id={id} rows={5} value={value} placeholder={field.hint} onChange={(event) => onChange(event.target.value)} />;
  if (field.type === "password") return <input id={id} type="password" value={value} autoComplete="new-password" onChange={(event) => onChange(event.target.value)} />;
  return <input id={id} value={value} placeholder={field.hint ?? ""} spellCheck={false} onChange={(event) => onChange(event.target.value)} />;
}

function Chips({ id, value, options, onChange, hint }) {
  const [draft, setDraft] = useState("");
  const items = value ? value.split(",").filter(Boolean) : [];
  const labelOf = (key) => options?.find((option) => option.key === key)?.label ?? key;
  const set = (next) => onChange(next.join(","));
  const add = (item) => {
    const clean = item.trim();
    if (clean && !items.includes(clean)) set([...items, clean]);
    setDraft("");
  };
  return (
    <div className="chips">
      {items.map((item) => (
        <span key={item} className="chip">
          {labelOf(item)}
          <button type="button" aria-label={`Remove ${labelOf(item)}`} onClick={() => set(items.filter((x) => x !== item))}>
            <X size={12} />
          </button>
        </span>
      ))}
      {options ? (
        <select id={id} value="" onChange={(event) => add(event.target.value)} aria-label="Add">
          {/* form_input_tr.volt: a select_multiple carries title="Nothing selected", which
            bootstrap-select shows ahead of the hint (data-none-selected-text). */}
          <option value="">{items.length ? "Add…" : "Nothing selected"}</option>
          <Grouped options={options.filter((option) => option.key !== "" && !items.includes(option.key))} />
        </select>
      ) : (
        <input
          id={id}
          value={draft}
          placeholder={items.length ? "" : hint || "Type and press Enter"}
          onChange={(event) => setDraft(event.target.value)}
          onBlur={() => draft && add(draft)}
          onKeyDown={(event) => {
            if (event.key === "Enter" || event.key === ",") {
              event.preventDefault();
              add(draft);
            } else if (event.key === "Backspace" && !draft && items.length) set(items.slice(0, -1));
          }}
        />
      )}
    </div>
  );
}

/** The fields of a dialog/form in order, with headers; hidden ones filtered by `visible`. */
export function FieldList({ fields, values, options, setValue, errors, advanced, visible, extras, fullHelp }) {
  const out = [];
  let header = null;
  for (const field of fields) {
    if (field.type === "header") {
      header = field;
      if (!isTrue(field.advanced) || advanced) out.push(<h3 key={`h-${out.length}`} className="dialog-header">{field.label}</h3>);
      continue;
    }
    if (!field.id) continue;
    if ((isTrue(field.advanced) || isTrue(header?.advanced)) && !advanced) continue;
    if (String(field.style ?? "").includes("hidden_attr")) continue;
    if (visible && !visible(field, values)) continue;
    out.push(
      <MvcField
        key={field.id}
        field={field}
        value={values[field.id]}
        options={options[field.id]}
        onChange={(next) => setValue(field.id, next)}
        error={validationFor(errors, field.id)}
        extra={extras?.[field.id]?.(values, setValue)}
        fullHelp={fullHelp}
      />,
    );
  }
  return out;
}

const hasAdvanced = (fields) => fields.some((field) => isTrue(field.advanced));

// ---- service widget + apply ----

/** `updateServiceControlUI(service)`: status badge with start/restart/stop. */
export function ServiceControl({ service, refresh = 0 }) {
  const [status, setStatus] = useState(null);
  const [busy, setBusy] = useState(false);
  const load = useCallback(() => postJson(`/api/${service}/service/status`, {}).then(setStatus).catch(() => setStatus(null)), [service]);
  useEffect(() => {
    load();
  }, [load, refresh]);
  const act = async (verb) => {
    setBusy(true);
    await postJson(`/api/${service}/service/${verb}`, {}).catch(() => null);
    setBusy(false);
    load();
  };
  const state = status?.status ?? "…";
  return (
    <div className="vpn-service" aria-label={`${service} service`}>
      <span className={`tag vpn-status-${state}`}>{state}</span>
      {state === "running" ? (
        <>
          <button type="button" className="icon" title={status?.widget?.caption_restart ?? "Restart"} disabled={busy} onClick={() => act("restart")}><RotateCw size={15} /></button>
          <button type="button" className="icon" title={status?.widget?.caption_stop ?? "Stop"} disabled={busy} onClick={() => act("stop")}><Square size={15} /></button>
        </>
      ) : state === "stopped" ? (
        <button type="button" className="icon" title={status?.widget?.caption_start ?? "Start"} disabled={busy} onClick={() => act("start")}><Play size={15} /></button>
      ) : null}
    </div>
  );
}

/** `base_apply_button`: POST the reconfigure endpoint (after an optional pre-action). */
export function ApplyButton({ url, before, onDone, label = "Apply" }) {
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const apply = async () => {
    setBusy(true);
    try {
      if (before) await before();
      const response = await postJson(url, {});
      if (response?.status === "ok" || response?.result === "ok") toast("Changes applied.");
      else toast(failure(response, "Apply failed."), "bad");
    } finally {
      setBusy(false);
      onDone?.();
    }
  };
  return (
    <div className="vpn-apply">
      <button type="button" className="btn primary" onClick={apply} disabled={busy}>
        {busy ? <LoaderCircle size={15} className="spin" /> : <Check size={15} />} {label}
      </button>
    </div>
  );
}

// ---- grid ----

const formatters = {
  bytes(value) {
    const number = Number(value);
    if (!value && value !== 0) return "";
    if (!Number.isFinite(number)) return String(value);
    const units = ["B", "KB", "MB", "GB", "TB"];
    let size = number;
    let unit = 0;
    while (size >= 1024 && unit < units.length - 1) {
      size /= 1024;
      unit += 1;
    }
    return `${unit ? size.toFixed(2) : size} ${units[unit]}`;
  },
  boolean: (value) => (value === "1" || value === true ? <Check size={15} className="yes" aria-label="yes" /> : <span className="faint">—</span>),
};

const cell = (row, column) => {
  const value = row[`%${column.id}`] ?? row[column.id];
  if (column.render) return column.render(row);
  if (column.formatter && formatters[column.formatter]) return formatters[column.formatter](row[column.id], row);
  if (value == null) return "";
  if (typeof value === "object") return Array.isArray(value) ? value.join(", ") : JSON.stringify(value);
  return String(value);
};

/** Columns of a form's grid view (getFormGrid), minus the uuid identifier. */
export function gridColumns(name) {
  return (forms[name]?.grid ?? [])
    .filter((column) => column["column-id"] !== "uuid")
    .map((column) => ({ id: column["column-id"], label: column.label, visible: column.visible !== "false", formatter: column.formatter, type: column.type, width: column.width }));
}

/**
 * UIBootgrid: server-side search/sort/paging, rowtoggle/boolean formatters,
 * edit/copy/delete commands and an edit dialog from the form XML.
 */
export function MvcGrid({
  title, search, get, set, add, del, toggle, recordKey, form, columns: given, request, noun = "item", commands = true, selection = true,
  copy = true, visible, extras, onChanged, refresh = 0, rowCount = 50, rowActions, header, addUrl, onEdit, method = "POST", searchable = true,
  initialSearch = "",
}) {
  const toast = useToast();
  const view = useView();
  const columns = useMemo(() => given ?? gridColumns(form), [given, form]);
  const [shown, setShown] = useState(() => new Set(columns.filter((column) => column.visible !== false).map((column) => column.id)));
  const [data, setData] = useState(null);
  const [phrase, setPhrase] = useState(initialSearch);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(rowCount);
  const [sort, setSort] = useState(null);
  const [picked, setPicked] = useState(() => new Set());
  const [editing, setEditing] = useState(null);
  const [chooser, setChooser] = useState(false);
  const [version, setVersion] = useState(0);
  const requestKey = JSON.stringify(request ?? {});

  useEffect(() => {
    let live = true;
    const body = { current: page, rowCount: size, sort: sort ? { [sort.id]: sort.dir } : {}, searchPhrase: phrase, ...(request ?? {}) };
    const call = method === "GET" ? getJson(search) : postJson(search, body);
    call.then((response) => live && setData(response)).catch(() => live && setData({ rows: [], total: 0 }));
    return () => {
      live = false;
    };
  }, [search, page, size, sort, phrase, version, refresh, requestKey, method]);

  const reload = () => {
    setVersion((value) => value + 1);
    onChanged?.();
  };
  const rows = Array.isArray(data?.rows) ? data.rows : [];
  const total = data?.total ?? rows.length;
  const pages = size > 0 ? Math.max(1, Math.ceil(total / size)) : 1;
  const visibleColumns = columns.filter((column) => shown.has(column.id));

  async function flip(row, column) {
    const response = await postJson(`${toggle}/${row.uuid}`, {});
    if (response?.result === "failed" || response?.errorMessage) toast(failure(response, "Toggle failed."), "bad");
    reload();
  }

  async function toggleMany(uuids, enabled) {
    const response = await postJson(`${toggle}/${uuids.join(",")}/${enabled}`, {});
    if (response?.result === "failed" || response?.errorMessage) toast(failure(response, "Toggle failed."), "bad");
    setPicked(new Set());
    reload();
  }

  async function remove(uuids) {
    if (!window.confirm(uuids.length === 1 ? `Remove this ${noun}?` : `Remove ${uuids.length} selected ${noun} entries?`)) return;
    for (const uuid of uuids) {
      const response = await postJson(`${del}/${uuid}`, {});
      if (response?.result !== "deleted") {
        toast(failure(response, `This ${noun} was not removed.`), "bad");
        break;
      }
    }
    setPicked(new Set());
    reload();
  }

  const open = (target) => (onEdit ? onEdit(target, reload) : setEditing(target));

  return (
    <section className="panel grid vpn-grid">
      <header className="panel-head">
        {title ? <h2>{title}</h2> : null}
        {header}
        <div className="grow" />
        {searchable ? (
          <label className="search-box">
            <Search size={15} />
            <input value={phrase} placeholder="Search" aria-label={`Search ${noun}`} onChange={(event) => { setPhrase(event.target.value); setPage(1); }} />
          </label>
        ) : null}
        <button type="button" className="icon" title="Refresh" aria-label="Refresh" onClick={reload}><RefreshCw size={15} /></button>
        <div className="vpn-chooser">
          <button type="button" className="icon" title="Columns" aria-label="Columns" aria-expanded={chooser} onClick={() => setChooser(!chooser)}><Columns3 size={15} /></button>
          {chooser ? (
            <div className="vpn-chooser-menu" role="menu">
              {columns.map((column) => (
                <label key={column.id}>
                  <input
                    type="checkbox"
                    checked={shown.has(column.id)}
                    onChange={() => setShown((current) => {
                      const next = new Set(current);
                      next.has(column.id) ? next.delete(column.id) : next.add(column.id);
                      return next;
                    })}
                  />{" "}
                  {column.label}
                </label>
              ))}
            </div>
          ) : null}
        </div>
      </header>
      <div className={data ? "table-wrap" : "table-wrap stale"}>
        <table>
          <thead>
            <tr>
              {selection && del ? <th className="pick"><input type="checkbox" aria-label="Select all" checked={rows.length > 0 && rows.every((row) => picked.has(row.uuid))} onChange={(event) => setPicked(event.target.checked ? new Set(rows.map((row) => row.uuid)) : new Set())} /></th> : null}
              {visibleColumns.map((column) => (
                <th key={column.id} style={column.width ? { width: column.width } : undefined} aria-sort={sort?.id === column.id ? (sort.dir === "asc" ? "ascending" : "descending") : "none"}>
                  <button type="button" className="sort" onClick={() => setSort((current) => (current?.id !== column.id ? { id: column.id, dir: "asc" } : current.dir === "asc" ? { id: column.id, dir: "desc" } : null))}>
                    {column.label}
                    {sort?.id === column.id ? (sort.dir === "asc" ? <ArrowUp size={13} /> : <ArrowDown size={13} />) : null}
                  </button>
                </th>
              ))}
              {commands || rowActions ? <th className="actions">Commands</th> : null}
            </tr>
          </thead>
          <tbody>
            {rows.map((row, index) => (
              <tr key={row.uuid ?? row.id ?? index} className={row.enabled === "0" ? "off" : ""}>
                {selection && del ? (
                  <td className="pick">
                    <input type="checkbox" aria-label="Select row" checked={picked.has(row.uuid)} onChange={() => setPicked((current) => {
                      const next = new Set(current);
                      next.has(row.uuid) ? next.delete(row.uuid) : next.add(row.uuid);
                      return next;
                    })} />
                  </td>
                ) : null}
                {visibleColumns.map((column) => (
                  <td key={column.id} className={column.mono ? "mono" : ""}>
                    {column.formatter === "rowtoggle" && toggle ? <Switch checked={row[column.id] === "1"} label={column.label} onChange={() => flip(row, column)} /> : cell(row, column)}
                  </td>
                ))}
                {commands || rowActions ? (
                  <td className="actions">
                    {rowActions?.(row, reload)}
                    {commands && get ? <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => open({ uuid: row.uuid })}><Pencil size={15} /></button> : null}
                    {commands && copy && get ? <button type="button" className="icon" title="Clone" aria-label="Clone" onClick={() => open({ uuid: row.uuid, copy: true })}><CopyPlus size={15} /></button> : null}
                    {commands && del ? <button type="button" className="icon danger" title="Delete" aria-label="Delete" onClick={() => remove([row.uuid])}><Trash2 size={15} /></button> : null}
                  </td>
                ) : null}
              </tr>
            ))}
            {!rows.length ? (
              <tr>
                <td colSpan={visibleColumns.length + 2} className="empty">{data ? "No results found!" : "Loading…"}</td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <footer className="grid-foot">
        {add || addUrl ? <button type="button" className="btn primary" title="Add" onClick={() => open({ uuid: null })}><Plus size={15} /> Add</button> : null}
        {selection && toggle && picked.size ? (
          <>
            <button type="button" className="btn" onClick={() => toggleMany([...picked], "1")}><Check size={15} /> Enable selected</button>
            <button type="button" className="btn" onClick={() => toggleMany([...picked], "0")}><Square size={15} /> Disable selected</button>
          </>
        ) : null}
        {selection && del && picked.size ? <button type="button" className="btn danger" onClick={() => remove([...picked])}><Trash2 size={15} /> Delete {picked.size}</button> : null}
        <div className="grow" />
        <span className="faint small">{total ? `Showing ${size > 0 ? (page - 1) * size + 1 : 1} to ${size > 0 ? Math.min(total, page * size) : total} of ${total} entries` : "0 entries"}</span>
        <select aria-label="Rows per page" value={size} onChange={(event) => { setSize(Number(event.target.value)); setPage(1); }}>
          {[7, 10, 25, 50, 100, -1].map((n) => <option key={n} value={n}>{n > 0 ? n : "All"}</option>)}
        </select>
        <button type="button" className="icon" aria-label="Previous page" disabled={page <= 1} onClick={() => setPage(page - 1)}><ChevronLeft size={16} /></button>
        <button type="button" className="icon" aria-label="Next page" disabled={page >= pages} onClick={() => setPage(page + 1)}><ChevronRight size={16} /></button>
      </footer>
      {editing ? (
        <MvcDialog
          title={`${editing.uuid && !editing.copy ? "Edit" : "Add"} ${noun}`}
          form={form}
          recordKey={recordKey}
          getUrl={editing.uuid ? `${get}/${editing.uuid}${editing.copy ? "?fetchmode=copy" : ""}` : get}
          saveUrl={editing.uuid && !editing.copy ? `${set}/${editing.uuid}` : addUrl ?? add}
          visible={visible}
          extras={extras}
          advanced={view.advanced}
          fullHelp={view.fullHelp}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            reload();
          }}
        />
      ) : null}
    </section>
  );
}

/** base_dialog: GET the record (or defaults), POST `{recordKey: values}`. */
export function MvcDialog({ title, form, recordKey, getUrl, saveUrl, visible, extras, advanced: pageAdvanced, fullHelp, onClose, onSaved, prepare }) {
  const toast = useToast();
  const fields = formFields(form);
  const [state, setState] = useState(null);
  const [errors, setErrors] = useState({});
  const [advanced, setAdvanced] = useState(pageAdvanced);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    getJson(getUrl)
      .catch(() => ({}))
      .then((data) => live && setState(mapForm(fields, data)));
    return () => {
      live = false;
    };
  }, [getUrl]);
  if (!state) return <Modal title={title} onClose={onClose}><p className="faint">Loading…</p></Modal>;
  const setValue = (id, value) => setState((current) => ({ ...current, values: { ...current.values, [id]: value } }));
  async function save(event) {
    event.preventDefault();
    setBusy(true);
    const record = {};
    for (const [id, value] of Object.entries(state.values)) record[lastKey(id)] = value;
    const body = prepare ? prepare(record) : { [recordKey]: record };
    const response = await postJson(saveUrl, body).catch(() => null);
    setBusy(false);
    if (response?.result !== "saved") {
      setErrors(response?.validations ?? {});
      toast(failure(response, "Save failed."), "bad");
      return;
    }
    onSaved(response);
  }
  return (
    <Modal
      title={title}
      onClose={onClose}
      wide
      footer={
        <>
          {hasAdvanced(fields) ? <label className="inline-switch"><Switch checked={advanced} label="Advanced mode" onChange={setAdvanced} /> Advanced mode</label> : null}
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="submit" form="vpn-dialog" className="btn primary" disabled={busy}>{busy ? <LoaderCircle size={15} className="spin" /> : null} Save</button>
        </>
      }
    >
      <form id="vpn-dialog" className="dialog-form" onSubmit={save}>
        <FieldList fields={fields} values={state.values} options={state.options} setValue={setValue} errors={errors} advanced={advanced} visible={visible} extras={extras} fullHelp={fullHelp} />
      </form>
    </Modal>
  );
}

/** A small "generate" button placed next to a field (key generation hooks). */
export function GenerateButton({ title, onClick }) {
  const [busy, setBusy] = useState(false);
  return (
    <button type="button" className="icon" title={title} aria-label={title} disabled={busy} onClick={async () => { setBusy(true); try { await onClick(); } finally { setBusy(false); } }}>
      {busy ? <LoaderCircle size={15} className="spin" /> : <KeyRound size={15} />}
    </button>
  );
}

// ---- settings form ----

/** base_form / base_tabs: GET `get`, POST `{root: values}` to `set`. */
export function MvcForm({ title, form, get, set, root, tabs: extraTabs, apply, applyLabel, onSaved, refresh = 0, hideSave }) {
  const toast = useToast();
  const view = useView();
  const spec = forms[form];
  const fields = formFields(form);
  const [state, setState] = useState(null);
  const [errors, setErrors] = useState({});
  const [tab, setTab] = useState(spec?.tabs?.[0]?.id ?? null);
  const [busy, setBusy] = useState(false);
  const stateRef = useRef(null);
  stateRef.current = state;
  useEffect(() => {
    getJson(get).then((data) => setState(mapForm(fields, data))).catch(() => setState({ values: {}, options: {} }));
  }, [get, refresh]);
  const setValue = (id, value) => setState((current) => ({ ...current, values: { ...current.values, [id]: value } }));
  const save = async () => {
    const current = stateRef.current;
    if (!current) return null;
    const nested = nestValues(current.values);
    const response = await postJson(set, { [root]: nested[root] ?? {} });
    if (response?.result !== "saved") {
      setErrors(response?.validations ?? {});
      toast(failure(response, "Save failed."), "bad");
      throw new Error("not saved");
    }
    setErrors({});
    return response;
  };
  if (!state) return <section className="panel"><p className="faint pad">Loading…</p></section>;
  const tabs = [...(spec?.tabs ?? []).map((item) => ({ id: item.id, label: item.description, fields: [...item.fields, ...(item.subtabs ?? []).flatMap((sub) => sub.fields)] })), ...(extraTabs ?? [])];
  const active = tabs.find((item) => item.id === tab);
  const shownFields = spec?.tabs ? active?.fields ?? [] : fields;
  return (
    <section className="panel settings vpn-form">
      {title ? <header className="panel-head"><h2>{title}</h2></header> : null}
      {tabs.length ? (
        <nav className="tabs vpn-subtabs" aria-label="Form sections">
          {tabs.map((item) => <a key={item.id} href="#" aria-current={item.id === tab ? "page" : undefined} onClick={(event) => { event.preventDefault(); setTab(item.id); }}>{item.label}</a>)}
        </nav>
      ) : null}
      {active?.render ? active.render() : (
        <div className="vpn-form-body">
          <FieldList fields={shownFields} values={state.values} options={state.options} setValue={setValue} errors={errors} advanced={view.advanced} fullHelp={view.fullHelp} />
        </div>
      )}
      {!active?.render ? (
        <div className="savebar">
          {!hideSave ? (
            <button type="button" className="btn" disabled={busy} onClick={async () => { setBusy(true); try { await save(); toast(`${title ?? "Settings"} saved.`); onSaved?.(); } catch { /* reported */ } finally { setBusy(false); } }}>
              {busy ? <LoaderCircle size={15} className="spin" /> : <Check size={15} />} Save
            </button>
          ) : null}
          {apply ? <ApplyButton url={apply} label={applyLabel} before={save} onDone={onSaved} /> : null}
        </div>
      ) : null}
    </section>
  );
}

// ---- read-only recordset grid ----

/** A searchRecordsetBase grid (status pages). */
export function RecordGrid(props) {
  return <MvcGrid commands={false} selection={false} copy={false} {...props} />;
}

// ---- log viewer ----

const SEVERITIES = ["Emergency", "Alert", "Critical", "Error", "Warning", "Notice", "Informational", "Debug"];
const OFFSETS = { day: 86400, week: 604800, month: 2592000 };

/** Diagnostics/log.volt for one scope. */
export function LogView({ scope, module = "core", service }) {
  // log.volt: initialSearchPhrase: getUrlHash('search').
  const [initialSearch] = useState(() => urlHash("search") || "");
  const [severity, setSeverity] = useState("Warning");
  const [exact, setExact] = useState(false);
  const [history, setHistory] = useState("day");
  const [refresh, setRefresh] = useState(0);
  const severities = exact ? [severity] : SEVERITIES.slice(0, SEVERITIES.indexOf(severity) + 1);
  const validFrom = OFFSETS[history] ? Math.floor(Date.now() / 1000) - OFFSETS[history] : undefined;
  const request = { severity: severities, ...(validFrom ? { validFrom } : {}) };
  const url = `/api/diagnostics/log/${module}/${scope}`;
  const columns = [
    { id: "timestamp", label: "Date" },
    { id: "facility", label: "Facility", visible: false },
    { id: "severity", label: "Severity" },
    { id: "process_name", label: "Process" },
    { id: "pid", label: "PID", visible: false },
    { id: "line", label: "Line" },
  ];
  const download = () => {
    const params = new URLSearchParams({ severity: severities.join(","), ...(validFrom ? { validFrom: String(validFrom) } : {}) });
    window.open(`${url}/export?${params}`, "_blank");
  };
  const clear = async () => {
    if (!window.confirm("Do you really want to flush this log?")) return;
    await postJson(`${url}/clear`, {});
    setRefresh((value) => value + 1);
  };
  return (
    <>
      {service ? <div className="vpn-toolbar"><ServiceControl service={service} /></div> : null}
      <RecordGrid
        title="Log"
        search={url}
        columns={columns}
        request={request}
        refresh={refresh}
        rowCount={50}
        noun="log line"
        initialSearch={initialSearch}
        header={
          <div className="vpn-filters">
            <label className="inline-field">
              Severity
              <select value={severity} onChange={(event) => setSeverity(event.target.value)}>
                {SEVERITIES.map((name) => <option key={name} value={name}>{name}</option>)}
              </select>
            </label>
            <label className="inline-switch"><Switch checked={exact} label="Exact severity" onChange={setExact} /> Multiselect</label>
            <label className="inline-field">
              History
              <select value={history} onChange={(event) => setHistory(event.target.value)}>
                <option value="day">Last day</option>
                <option value="week">Last week</option>
                <option value="month">Last month</option>
                <option value="all">No limit</option>
              </select>
            </label>
          </div>
        }
      />
      <div className="vpn-toolbar">
        <button type="button" className="btn" onClick={download}><Download size={15} /> Download selection</button>
        <button type="button" className="btn danger" onClick={clear}><Trash2 size={15} /> Clear log</button>
      </div>
    </>
  );
}
