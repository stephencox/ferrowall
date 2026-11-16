// Building blocks for the Services pages, speaking the PHP API shapes:
// getNodes() (list fields as {key: {value, selected}}), searchBase rows
// (raw value plus "%field" description), bootgrid search requests, and the
// service controller (status/start/stop/restart/reconfigure).
import { useCallback, useEffect, useMemo, useRef, useState, useTransition } from "react";
import {
  ArrowDown, ArrowUp, ArrowUpDown, Check, ChevronLeft, ChevronRight, CopyPlus, LoaderCircle, Pencil, Play, Plus,
  RefreshCw, RotateCcw, RotateCw, Save, Search, Square, Trash2,
} from "lucide-react";
import { Field } from "../../components/Field.jsx";
import { Modal, Skeleton, Switch, useToast } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";
import { useView } from "../../lib/view.js";
import formsJson from "./forms.json";
import "./services.css";
import { routeParts, urlHash, urlTab } from "../../lib/router.js";

export const forms = formsJson;

// ---------------------------------------------------------------- data

/**
 * True for a BaseListField / list-style BaseSetField node: {key: {value, selected}}.
 * json_encode() turns option keys 0..n-1 into a JSON list, so arrays count too (key = index).
 */
export function isListNode(node) {
  if (!node || typeof node !== "object") return false;
  const values = Object.values(node);
  return values.length > 0 && values.every((item) => item && typeof item === "object" && "value" in item && "selected" in item);
}

/** One getNodes() leaf as { value, options, blank, list }. */
export function readLeaf(node) {
  if (isListNode(node)) {
    const entries = Object.entries(node);
    const blank = entries.find(([key]) => key === "");
    const options = entries.filter(([key]) => key !== "").map(([key, item]) => [key, String(item.value), item.optgroup]);
    const value = entries.filter(([key, item]) => key !== "" && Number(item.selected)).map(([key]) => key).join(",");
    return { value, options, blank: blank ? String(blank[1].value) : null, list: true };
  }
  if (node && typeof node === "object") return { value: "", options: [], blank: null, list: true };
  return { value: node == null ? "" : String(node), options: null, blank: null, list: false };
}

/** Walk a getNodes() tree to a dotted path. */
export function nodeAt(tree, path) {
  return path.split(".").reduce((node, step) => (node && typeof node === "object" ? node[step] : undefined), tree);
}

export function nest(values) {
  const root = {};
  for (const [path, value] of Object.entries(values)) {
    const parts = path.split(".");
    let cursor = root;
    for (const part of parts.slice(0, -1)) cursor = cursor[part] ??= {};
    cursor[parts.at(-1)] = value;
  }
  return root;
}

export function message(data, fallback = "The request failed.") {
  if (!data) return fallback;
  if (data.validations && Object.keys(data.validations).length) {
    return Object.entries(data.validations)
      .map(([field, text]) => `${field.split(".").pop()}: ${Array.isArray(text) ? text.join(" ") : text}`)
      .join(" ");
  }
  return String(data.errorMessage || data.status_msg || data.message || fallback);
}

const humanize = (key) => key.replace(/[_.-]+/g, " ").replace(/^\w/, (ch) => ch.toUpperCase());

/** The form XML fields of one form, with the path below the record/root key. */
export function formFields(name) {
  const list = forms[name];
  if (!list) return [];
  return list.map((field) =>
    field.header !== undefined ? field : { ...field, path: field.id.includes(".") ? field.id.split(".").slice(1).join(".") : field.id },
  );
}

/** A Field.jsx descriptor for one form field, with options from getNodes(). */
function fieldFor(field, leaf) {
  const multiple = field.type === "select_multiple";
  const free = field.style?.includes("tokenize") && (field.allownew === "true" || !leaf.options?.length) && field.type === "select_multiple";
  // OptionValues groups (bootstrap-select optgroups) are shown as "group: label".
  const options = leaf.list && !free ? leaf.options.map(([key, label, group]) => [key, group ? `${group}: ${label}` : label]) : null;
  const type = field.type === "checkbox" ? "checkbox" : field.type === "textbox" ? "textbox" : field.type === "password" ? "password" : field.type === "info" ? "info" : "text";
  return {
    id: field.id,
    label: field.label,
    help: field.help,
    hint: leaf.blank ?? field.hint,
    type,
    model: field.type === "checkbox" ? "BooleanField" : undefined,
    options,
    multiple: multiple || (free ? true : undefined),
    required: leaf.list && !multiple ? leaf.blank === null : false,
    advanced: field.advanced,
  };
}

// ---------------------------------------------------------------- service bar

export function useServiceStatus(module) {
  const [status, setStatus] = useState(null);
  const refresh = useCallback(async () => {
    if (!module) return;
    const data = await postJson(`/api/${module}/service/status`).catch(() => null);
    setStatus(data?.status ?? null);
  }, [module]);
  useEffect(() => {
    refresh();
  }, [refresh]);
  return [status, refresh];
}

/** The status pill and start/stop/restart buttons of OPNsense's page header. */
export function ServiceBar({ module, refreshKey }) {
  const [status, refresh] = useServiceStatus(module);
  const [busy, start] = useTransition();
  useEffect(() => {
    if (refreshKey) refresh();
  }, [refreshKey, refresh]);
  const run = (command) =>
    start(async () => {
      await postJson(`/api/${module}/service/${command}`);
      await refresh();
    });
  if (status !== "running" && status !== "stopped") return null;
  return (
    <div className="services-bar" aria-label="Service control">
      <span className={`services-pill ${status}`} title={`Service is ${status}`}>
        {status === "running" ? <Play size={12} /> : <Square size={12} />} {status === "running" ? "Running" : "Stopped"}
      </span>
      {busy ? <LoaderCircle size={15} className="spin" /> : null}
      {status === "running" ? (
        <>
          <button type="button" className="icon" title="Restart" aria-label="Restart service" disabled={busy} onClick={() => run("restart")}>
            <RotateCw size={15} />
          </button>
          <button type="button" className="icon" title="Stop" aria-label="Stop service" disabled={busy} onClick={() => run("stop")}>
            <Square size={15} />
          </button>
        </>
      ) : (
        <button type="button" className="icon" title="Start" aria-label="Start service" disabled={busy} onClick={() => run("start")}>
          <Play size={15} />
        </button>
      )}
    </div>
  );
}

// ---------------------------------------------------------------- apply

/** SimpleActionButton: POST the reconfigure action, show what came back. */
export function ApplyButton({ url, label = "Apply", onDone, primary = true }) {
  const toast = useToast();
  const [pending, start] = useTransition();
  return (
    <button
      type="button"
      className={primary ? "btn primary" : "btn"}
      disabled={pending}
      onClick={() =>
        start(async () => {
          const data = await postJson(url).catch((error) => ({ errorMessage: String(error) }));
          const status = String(data?.status ?? data?.result ?? "").trim();
          if (data?.errorMessage || (status && !["ok", "OK", "saved"].includes(status))) toast(message(data, `Result: ${status}`), "bad");
          else toast("Changes applied.");
          onDone?.(data);
        })
      }
    >
      {pending ? <LoaderCircle size={15} className="spin" /> : null}
      {label}
    </button>
  );
}

export function ApplyNotice({ url, onDone }) {
  return (
    <div className="apply-banner" role="alert">
      <span>The configuration has been changed. Apply it for the changes to take effect.</span>
      <ApplyButton url={url} onDone={onDone} />
    </div>
  );
}

// ---------------------------------------------------------------- tabs

/**
 * Page tabs. With `hashTabs` they follow PHP's tab navigation: the URL fragment picks the
 * first tab (`$('a[href="' + window.location.hash + '"]').click()`, "#tab&…"/"#tab?…" as
 * getUrlHash and the Kea/Dnsmasq split), and showing a tab writes its fragment back
 * (`history.pushState(null, null, e.target.hash)`), so a later grid no longer sees the
 * #search=/#edit= of the link that opened the page.
 */
/** Tabbed panes. `keepMounted` keeps every pane mounted (hidden), as volt tab panes whose grids load with the page. */
export function Tabs({ tabs, initial, hashTabs, onPick, keepMounted }) {
  const [active, setActive] = useState(() => (hashTabs ? urlTab(tabs.map((tab) => tab.id), null) : null) ?? initial ?? tabs[0]?.id);
  const current = tabs.find((tab) => tab.id === active) ?? tabs[0];
  const pick = (id) => {
    setActive(id);
    onPick?.(id);
    if (hashTabs) window.history.replaceState(null, "", `#${routeParts().route.split("!")[0]}!${id}`);
  };
  return (
    <>
      <nav className="tabs services-tabs" role="tablist" aria-label="Page sections">
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            aria-selected={tab.id === current.id}
            className={tab.id === current.id ? "active" : ""}
            onClick={() => pick(tab.id)}
          >
            {tab.label}
          </button>
        ))}
      </nav>
      {keepMounted ? (
        tabs.map((tab) => <div key={tab.id} role="tabpanel" className="services-pane" hidden={tab.id !== current.id}>{tab.render()}</div>)
      ) : (
        <div role="tabpanel">{current.render()}</div>
      )}
    </>
  );
}

// ---------------------------------------------------------------- form

/** A form XML rendered against getNodes() of `get`, saved with `{root: values}` to `set`. */
export function MvcForm({ title, get, set, root, form, apply, mode = "save", autosave, hide, onSaved, onLoaded, data: given, reloadKey, applyLabel = "Apply", footer, extra }) {
  const toast = useToast();
  const view = useView();
  const [data, setData] = useState(given ?? null);
  const [values, setValues] = useState({});
  const [baseline, setBaseline] = useState({});
  const [errors, setErrors] = useState({});
  const [needsApply, setNeedsApply] = useState(false);
  const [saving, start] = useTransition();
  const fields = useMemo(() => formFields(form), [form]);

  const load = useCallback(async () => {
    const response = given ?? (await getJson(get).catch(() => ({})));
    const tree = response?.[root] ?? {};
    const next = {};
    for (const field of fields) if (field.path) next[field.path] = readLeaf(nodeAt(tree, field.path)).value;
    setData(tree);
    setValues(next);
    setBaseline(next);
    onLoaded?.(next, tree);
  }, [get, root, fields, given]);
  useEffect(() => {
    load();
  }, [load, reloadKey]);

  const advancedCount = fields.filter((field) => field.advanced && !field.header).length;
  useEffect(() => view.setAdvancedCount?.(`${get}#${form}`, advancedCount), [advancedCount, get, form]);

  if (data === null) return <section className="panel"><Skeleton rows={6} /></section>;

  const changed = Object.keys(values).filter((path) => values[path] !== baseline[path]);
  const hidden = new Set(hide?.(values) ?? []);
  async function store(current, quiet) {
    const response = await postJson(set, { [root]: nest(current) });
    if (response?.result !== "saved") {
      setErrors(response?.validations ?? {});
      toast(message(response, "Save failed."), "bad");
      return false;
    }
    setErrors({});
    setBaseline(current);
    if (!quiet) toast(`${title || "Settings"} saved.`);
    onSaved?.(current);
    return true;
  }
  function save(event) {
    event.preventDefault();
    start(async () => {
      if ((await store(values, mode === "apply")) && apply) {
        if (mode === "apply") {
          const data = await postJson(apply).catch((error) => ({ errorMessage: String(error) }));
          const status = String(data?.status ?? "").trim();
          if (data?.errorMessage || (status && status !== "ok" && status !== "OK")) toast(message(data, `Result: ${status}`), "bad");
          else toast("Changes applied.");
          setNeedsApply(false);
          onSaved?.(values, data);
        } else setNeedsApply(true);
      }
    });
  }
  function change(path, value) {
    const next = { ...values, [path]: value };
    setValues(next);
    if (autosave?.includes(path)) {
      start(async () => {
        if ((await store(next, true)) && apply) setNeedsApply(true);
      });
    }
  }
  const errorFor = (path) => {
    const hit = Object.entries(errors).find(([key]) => key === `${root}.${path}`);
    return hit ? (Array.isArray(hit[1]) ? hit[1].join(" ") : hit[1]) : "";
  };

  const groups = [];
  let headerAdvanced = false;
  for (const field of fields) {
    if (field.header !== undefined) {
      headerAdvanced = Boolean(field.advanced);
      if (headerAdvanced && !view.advanced) continue;
      groups.push({ header: field.header, items: [] });
      continue;
    }
    if ((field.advanced || headerAdvanced) && !view.advanced) continue;
    if (hidden.has(field.path) || field.type === "hidden") continue;
    if (!groups.length) groups.push({ header: null, items: [] });
    groups.at(-1).items.push(field);
  }

  return (
    <form className="panel settings" onSubmit={save}>
      {title ? (
        <header className="panel-head">
          <h2>{title}</h2>
        </header>
      ) : null}
      {needsApply && apply ? <ApplyNotice url={apply} onDone={() => setNeedsApply(false)} /> : null}
      {groups.map((group, index) =>
        group.items.length ? (
          <fieldset key={index}>
            {group.header ? <legend>{group.header}</legend> : null}
            {group.items.map((field) => {
              const leaf = readLeaf(nodeAt(data, field.path));
              const parts = field.path.split(".");
              // "%name" siblings (e.g. dhcp.%domain, ha.%this_server_name) are PHP's placeholders.
              const placeholder = nodeAt(data, [...parts.slice(0, -1), `%${parts.at(-1)}`].join("."));
              const descriptor = fieldFor(field, leaf);
              if (typeof placeholder === "string" && !descriptor.hint) descriptor.hint = placeholder;
              return (
                <Field
                  key={field.path}
                  field={descriptor}
                  value={values[field.path]}
                  onChange={(value) => change(field.path, value)}
                  error={errorFor(field.path)}
                  changed={changed.includes(field.path)}
                  help={view.fullHelp}
                />
              );
            })}
          </fieldset>
        ) : null,
      )}
      {extra}
      {footer === false ? null : (
        <div className={changed.length ? "savebar dirty" : "savebar"}>
          <span>{changed.length ? `${changed.length} unsaved ${changed.length === 1 ? "change" : "changes"}` : "All changes saved"}</span>
          <button type="button" className="btn" disabled={!changed.length || saving} onClick={() => setValues(baseline)}>
            <RotateCcw size={15} /> Revert
          </button>
          <button type="submit" className="btn primary" disabled={saving}>
            {saving ? <LoaderCircle size={15} className="spin" /> : <Save size={15} />} {mode === "apply" ? applyLabel : "Save"}
          </button>
          {apply && mode !== "apply" ? <ApplyButton url={apply} primary={false} onDone={() => setNeedsApply(false)} /> : null}
        </div>
      )}
    </form>
  );
}

// ---------------------------------------------------------------- grid

/** Columns as getFormGrid() builds them from the dialog form. */
export function gridColumns(form) {
  return formFields(form)
    .filter((field) => field.path && field.grid?.ignore !== "true" && field.type !== "hidden")
    .map((field, index) => ({
      id: field.path,
      label: field.label,
      visible: field.grid?.visible !== "false",
      formatter: field.grid?.formatter,
      type: field.grid?.type,
      sequence: field.grid?.sequence ? Number(field.grid.sequence) : 9999999,
      index,
    }))
    .sort((a, b) => a.sequence - b.sequence || a.index - b.index);
}

const cellText = (row, id) => {
  const value = row[`%${id}`] ?? row[id];
  if (value == null) return "";
  if (typeof value === "object") return Array.isArray(value) ? value.join(", ") : JSON.stringify(value);
  return String(value);
};

function Confirm({ title, text, onYes, onClose, yes = "Delete" }) {
  return (
    <Modal
      title={title}
      onClose={onClose}
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn danger"
            onClick={() => {
              onClose();
              onYes();
            }}
          >
            {yes}
          </button>
        </>
      }
    >
      <p>{text}</p>
    </Modal>
  );
}

export function useConfirm() {
  const [asking, setAsking] = useState(null);
  const ask = useCallback((options) => setAsking(options), []);
  const node = asking ? <Confirm {...asking} onClose={() => setAsking(null)} /> : null;
  return [ask, node];
}

/**
 * UIBootgrid against a PHP searchBase endpoint.
 * api: { search, get, set, add, del, toggle } (full URLs, uuid appended)
 * record: the getBase key ("host"); form: dialog form name for columns and the edit dialog.
 */
export function MvcGrid({
  title, api, record, form, apply, params, columns: override, noun = "item", rowActions, toolbar, onChanged, reloadKey,
  readOnly, selectable = true, initialSort, pageSizes = [50, 100, 200, 500, 1000], rowClass, onEditSaved, dialogTitle, children,
  rowApi, hide, onData, footerNote, empty = "No results found!", sortable = true, initialSearch = "", openOnMount, groupBy, addPreset, custom, idKey = "uuid",
}) {
  const rowId = (row) => row?.[idKey];
  const toast = useToast();
  const [ask, confirmNode] = useConfirm();
  const columns = useMemo(() => override ?? gridColumns(form), [override, form]);
  const [shown, setShown] = useState(() => new Set(columns.filter((column) => column.visible).map((column) => column.id)));
  const [query, setQuery] = useState(initialSearch);
  const [phrase, setPhrase] = useState(initialSearch);
  const [sort, setSort] = useState(initialSort ?? null);
  const [size, setSize] = useState(pageSizes[0]);
  const [page, setPage] = useState(1);
  const [data, setData] = useState(null);
  const [picked, setPicked] = useState(() => new Set());
  const [editing, setEditing] = useState(openOnMount ?? null);
  const [needsApply, setNeedsApply] = useState(false);
  const [version, setVersion] = useState(0);
  const [busy, start] = useTransition();
  const paramKey = JSON.stringify(params ?? {});

  useEffect(() => {
    const timer = setTimeout(() => {
      setPhrase(query);
      setPage(1);
    }, 250);
    return () => clearTimeout(timer);
  }, [query]);

  useEffect(() => {
    let live = true;
    const body = { current: page, rowCount: size, searchPhrase: phrase, ...(sort ? { sort: { [sort.id]: sort.dir } } : {}), ...(params ?? {}) };
    postJson(api.search, body)
      .catch((error) => ({ errorMessage: String(error) }))
      .then((response) => {
        if (!live) return;
        setData(response);
        onData?.(response);
      });
    return () => {
      live = false;
    };
  }, [api.search, page, size, phrase, sort, paramKey, version, reloadKey]);

  const reload = () => setVersion((current) => current + 1);
  const changed = () => {
    if (apply) setNeedsApply(true);
    onChanged?.();
    reload();
  };

  const top = Array.isArray(data?.rows) ? data.rows : [];
  const rows = top.flatMap((row) => [row, ...(Array.isArray(row._children) ? row._children.map((child) => ({ ...child, __child: true })) : [])]);
  const base = { api, record, form, noun, hide, title: dialogTitle, custom };
  const specOf = (row) => (row ? rowApi?.(row) : null) ?? base;
  const total = Number(data?.total ?? rows.length);
  const pages = size > 0 ? Math.max(1, Math.ceil(total / size)) : 1;
  const toggleColumn = columns.find((column) => column.formatter === "rowtoggle");
  const visible = columns.filter((column) => shown.has(column.id));

  function toggle(row) {
    start(async () => {
      const response = await postJson(`${specOf(row).api.toggle}/${rowId(row)}`);
      if (response?.result === "failed" || response?.errorMessage) toast(message(response, "Toggle failed."), "bad");
      changed();
    });
  }
  function remove(uuids, spec = base) {
    ask({
      title: `Delete ${noun}`,
      text: uuids.length === 1 ? `Remove this ${noun}?` : `Remove ${uuids.length} selected entries?`,
      onYes: () =>
        start(async () => {
          for (const uuid of uuids) {
            const response = await postJson(`${spec.api.del}/${uuid}`);
            if (response?.result !== "deleted") {
              toast(message(response, `This ${noun} was not deleted.`), "bad");
              break;
            }
          }
          setPicked(new Set());
          changed();
        }),
    });
  }
  const sortBy = (id) => setSort((current) => (current?.id !== id ? { id, dir: "asc" } : current.dir === "asc" ? { id, dir: "desc" } : null));
  const allPicked = rows.length > 0 && rows.every((row) => picked.has(rowId(row)));
  const showCommands = rowActions || (!readOnly && (api.set || api.del));

  return (
    <section className="panel grid services-grid">
      <header className="panel-head">
        {title ? <h2>{title}</h2> : null}
        <div className="grow" />
        {toolbar}
        <label className="search-box">
          <Search size={15} />
          <input value={query} placeholder="Search" aria-label={`Search ${noun}`} onChange={(event) => setQuery(event.target.value)} />
        </label>
        <button type="button" className="icon" title="Refresh" aria-label="Refresh" onClick={reload}>
          <RefreshCw size={15} />
        </button>
        <ColumnPicker columns={columns} shown={shown} setShown={setShown} />
      </header>
      {children}
      {needsApply && apply ? <ApplyNotice url={apply} onDone={() => setNeedsApply(false)} /> : null}
      {data?.errorMessage ? <div className="notice bad">{data.errorMessage}</div> : null}
      <div className={busy ? "table-wrap stale" : "table-wrap"}>
        <table>
          <thead>
            <tr>
              {selectable && !readOnly ? (
                <th className="pick">
                  <input type="checkbox" aria-label="Select all" checked={allPicked} onChange={() => setPicked(allPicked ? new Set() : new Set(rows.map((row) => rowId(row))))} />
                </th>
              ) : null}
              {visible.map((column) => (
                <th key={column.id} aria-sort={sort?.id === column.id ? (sort.dir === "asc" ? "ascending" : "descending") : "none"}>
                  {sortable && column.sortable !== false ? (
                    <button type="button" className="sort" onClick={() => sortBy(column.id)}>
                      {column.label || humanize(column.id)}
                      {sort?.id === column.id ? sort.dir === "asc" ? <ArrowUp size={13} /> : <ArrowDown size={13} /> : <ArrowUpDown size={13} className="faint" />}
                    </button>
                  ) : (
                    column.label
                  )}
                </th>
              ))}
              {showCommands ? <th className="actions">Commands</th> : null}
            </tr>
          </thead>
          <tbody>
            {data === null ? (
              <tr>
                <td colSpan={visible.length + 2}>
                  <Skeleton rows={3} />
                </td>
              </tr>
            ) : null}
            {rows.map((row, index) => [
              groupBy && (index === 0 || cellText(rows[index - 1], groupBy.id) !== cellText(row, groupBy.id)) ? (
                <tr key={`group-${index}`} className="services-group">
                  <td colSpan={visible.length + 2}>
                    {cellText(row, groupBy.id) || groupBy.empty} <span className="tag quiet">{rows.filter((other) => cellText(other, groupBy.id) === cellText(row, groupBy.id)).length}</span>
                  </td>
                </tr>
              ) : null,
              <tr key={rowId(row) ?? index} className={[toggleColumn && row[toggleColumn.id] !== "1" ? "off" : "", row.__child ? "services-child" : "", rowClass?.(row) ?? ""].join(" ")}>
                {selectable && !readOnly ? (
                  <td className="pick">
                    <input
                      type="checkbox"
                      aria-label="Select row"
                      checked={picked.has(rowId(row))}
                      onChange={() =>
                        setPicked((current) => {
                          const next = new Set(current);
                          next.has(rowId(row)) ? next.delete(rowId(row)) : next.add(rowId(row));
                          return next;
                        })
                      }
                    />
                  </td>
                ) : null}
                {visible.map((column) => (
                  <td key={column.id} className={column.mono ? "mono" : ""}>
                    <Cell column={column} row={row} onToggle={readOnly || !specOf(row).api.toggle ? null : () => toggle(row)} />
                  </td>
                ))}
                {showCommands ? (
                  <td className="actions">
                    {rowActions?.(row, { reload: changed, edit: setEditing, toast })}
                    {specOf(row).api.set && rowId(row) ? (
                      <button type="button" className="icon" aria-label="Edit" title="Edit" onClick={() => setEditing({ uuid: rowId(row), spec: specOf(row) })}>
                        <Pencil size={15} />
                      </button>
                    ) : null}
                    {specOf(row).api.add && rowId(row) ? (
                      <button type="button" className="icon" aria-label="Clone" title="Clone" onClick={() => setEditing({ uuid: rowId(row), clone: true, spec: specOf(row) })}>
                        <CopyPlus size={15} />
                      </button>
                    ) : null}
                    {specOf(row).api.del && rowId(row) ? (
                      <button type="button" className="icon danger" aria-label="Delete" title="Delete" onClick={() => remove([rowId(row)], specOf(row))}>
                        <Trash2 size={15} />
                      </button>
                    ) : null}
                  </td>
                ) : null}
              </tr>,
            ])}
            {data !== null && !rows.length ? (
              <tr>
                <td colSpan={visible.length + 2} className="empty">
                  {empty}
                </td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <footer className="grid-foot">
        {api.add && !readOnly ? (
          <button type="button" className="btn primary" onClick={() => setEditing({ uuid: null, preset: addPreset })} aria-label={`Add ${noun}`}>
            <Plus size={15} /> Add
          </button>
        ) : null}
        {api.del && !readOnly && picked.size ? (
          <button type="button" className="btn danger" onClick={() => remove([...picked])}>
            <Trash2 size={15} /> Delete selected ({picked.size})
          </button>
        ) : null}
        <div className="grow" />
        <span className="faint small">
          {total ? `Showing ${(page - 1) * Math.max(size, 0) + 1} to ${size > 0 ? Math.min(total, page * size) : total} of ${total} entries` : "0 entries"}
        </span>
        <select aria-label="Rows per page" value={size} onChange={(event) => { setSize(Number(event.target.value)); setPage(1); }}>
          {[...new Set([...pageSizes, -1])].map((n) => (
            <option key={n} value={n}>
              {n > 0 ? n : "All"}
            </option>
          ))}
        </select>
        <button type="button" className="icon" aria-label="Previous page" disabled={page <= 1} onClick={() => setPage(page - 1)}>
          <ChevronLeft size={16} />
        </button>
        <span className="small">{page} / {pages}</span>
        <button type="button" className="icon" aria-label="Next page" disabled={page >= pages} onClick={() => setPage(page + 1)}>
          <ChevronRight size={16} />
        </button>

      </footer>
      {footerNote ? <p className="services-note">{footerNote}</p> : null}
      {editing ? (
        <EditDialog
          api={(editing.spec ?? base).api}
          record={(editing.spec ?? base).record}
          form={(editing.spec ?? base).form}
          hide={(editing.spec ?? base).hide}
          custom={(editing.spec ?? base).custom}
          editing={editing}
          noun={(editing.spec ?? base).noun}
          title={(editing.spec ?? base).title}
          params={params}
          onClose={() => setEditing(null)}
          onSaved={(response) => {
            setEditing(null);
            onEditSaved?.(response);
            changed();
          }}
        />
      ) : null}
      {confirmNode}
    </section>
  );
}

function ColumnPicker({ columns, shown, setShown }) {
  const [open, setOpen] = useState(false);
  const ref = useRef(null);
  useEffect(() => {
    if (!open) return undefined;
    const close = (event) => !ref.current?.contains(event.target) && setOpen(false);
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, [open]);
  return (
    <div className="services-colpick" ref={ref}>
      <button type="button" className="btn small" aria-expanded={open} onClick={() => setOpen(!open)}>
        Columns
      </button>
      {open ? (
        <div className="services-colmenu" role="menu">
          {columns.map((column) => (
            <label key={column.id}>
              <input
                type="checkbox"
                checked={shown.has(column.id)}
                onChange={() =>
                  setShown((current) => {
                    const next = new Set(current);
                    next.has(column.id) ? next.delete(column.id) : next.add(column.id);
                    return next;
                  })
                }
              />
              {column.label || humanize(column.id)}
            </label>
          ))}
        </div>
      ) : null}
    </div>
  );
}

function Cell({ column, row, onToggle }) {
  if (column.render) return column.render(row);
  const raw = row[column.id];
  if (column.formatter === "rowtoggle") {
    return onToggle ? <Switch checked={raw === "1"} label="Enabled" onChange={onToggle} /> : raw === "1" ? <Check size={15} className="yes" /> : <span className="faint">—</span>;
  }
  if (column.formatter === "boolean" || column.type === "boolean") {
    return raw === "1" || raw === true ? <Check size={15} className="yes" aria-label="yes" /> : <span className="faint">—</span>;
  }
  return cellText(row, column.id);
}

/** The bootgrid edit dialog: getBase() nodes, form XML layout, set/add on save. */
export function EditDialog({ api, record, form, editing, noun, title, onClose, onSaved, params, extraBody, hide, custom }) {
  const toast = useToast();
  const [tree, setTree] = useState(null);
  const [values, setValues] = useState({});
  const [errors, setErrors] = useState({});
  const [advanced, setAdvanced] = useState(false);
  const [pending, start] = useTransition();
  const fields = useMemo(() => formFields(form), [form]);
  const heading = title ?? `${editing.uuid && !editing.clone ? "Edit" : "Add"} ${noun}`;

  useEffect(() => {
    let live = true;
    const query = editing.query ? `?${editing.query}` : "";
    const url = editing.uuid ? `${api.get}/${editing.uuid}` : `${api.get}${query}`;
    getJson(url)
      .catch(() => ({}))
      .then((response) => {
        if (!live) return;
        const node = (record ? response?.[record] : response) ?? {};
        const next = {};
        for (const field of fields) if (field.path) next[field.path] = readLeaf(nodeAt(node, field.path)).value;
        Object.assign(next, editing.preset ?? {});
        setTree(node);
        setValues(next);
      });
    return () => {
      live = false;
    };
  }, [api.get, editing, record, fields]);

  if (tree === null) {
    return (
      <Modal title={heading} onClose={onClose}>
        <Skeleton rows={6} />
      </Modal>
    );
  }
  const advancedCount = fields.filter((field) => field.advanced).length;
  const hidden = new Set(hide?.(values) ?? []);
  function save(event) {
    event.preventDefault();
    start(async () => {
      const url = editing.uuid && !editing.clone ? `${api.set}/${editing.uuid}` : api.add;
      const response = await postJson(url, record ? { [record]: nest(values), ...(extraBody ?? {}) } : { ...values, ...(extraBody ?? {}) });
      if (response?.result !== "saved") {
        setErrors(response?.validations ?? {});
        toast(message(response, "Save failed."), "bad");
        return;
      }
      toast(`${noun[0].toUpperCase()}${noun.slice(1)} saved.`);
      onSaved(response);
    });
  }
  const errorFor = (path) => {
    const hit = Object.entries(errors).find(([key]) => key === `${record}.${path}`);
    return hit ? (Array.isArray(hit[1]) ? hit[1].join(" ") : hit[1]) : "";
  };
  let headerAdvanced = false;
  return (
    <Modal
      title={heading}
      onClose={onClose}
      wide={fields.length > 8}
      footer={
        <>
          {advancedCount ? (
            <label className="inline-switch">
              <Switch checked={advanced} label="Advanced mode" onChange={setAdvanced} /> Advanced mode
            </label>
          ) : null}
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" form="services-edit" className="btn primary" disabled={pending}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} Save
          </button>
        </>
      }
    >
      <form id="services-edit" onSubmit={save} className="dialog-form">
        {fields.map((field, index) => {
          if (field.header !== undefined) {
            headerAdvanced = Boolean(field.advanced);
            return headerAdvanced && !advanced ? null : <h3 key={`h${index}`} className="dialog-header">{field.header}</h3>;
          }
          if ((field.advanced || headerAdvanced) && !advanced) return null;
          if (custom?.[field.path]) {
            return (
              <div key={field.path}>
                {custom[field.path]({ field, node: nodeAt(tree, field.path), value: values[field.path], onChange: (value) => setValues((current) => ({ ...current, [field.path]: value })) })}
              </div>
            );
          }
          if (hidden.has(field.path) || field.type === "hidden") return null;
          const leaf = readLeaf(nodeAt(tree, field.path));
          return (
            <Field
              key={field.path}
              field={fieldFor(field, leaf)}
              value={values[field.path]}
              onChange={(value) => setValues((current) => ({ ...current, [field.path]: value }))}
              error={errorFor(field.path)}
            />
          );
        })}
      </form>
    </Modal>
  );
}

// ---------------------------------------------------------------- plain tables

/** A searchRecordsetBase grid (leases, sessions): server search, sort and paging. */
export function RecordGrid({ title, url, columns, params, toolbar, onData, reloadKey, pageSizes = [50, 100, 200, 500, 1000], empty, rowActions, footerNote, sortable, initialSort, initialSearch, children }) {
  return (
    <MvcGrid
      title={title}
      api={{ search: url }}
      columns={columns}
      params={params}
      readOnly={!rowActions}
      selectable={false}
      toolbar={toolbar}
      reloadKey={reloadKey}
      pageSizes={pageSizes}
      onData={onData}
      empty={empty}
      rowActions={rowActions}
      footerNote={footerNote}
      sortable={sortable}
      initialSort={initialSort}
      initialSearch={initialSearch}
    >
      {children}
    </MvcGrid>
  );
}

export function col(id, label, extra = {}) {
  return { id, label, visible: true, ...extra };
}

/** A compact multi-select dropdown (bootstrap-select with `multiple`). options: [[value, label, group?]]. */
export function MultiSelect({ label, options, value, onChange, width = 200 }) {
  const [open, setOpen] = useState(false);
  const ref = useRef(null);
  useEffect(() => {
    if (!open) return undefined;
    const close = (event) => !ref.current?.contains(event.target) && setOpen(false);
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, [open]);
  const chosen = options.filter(([key]) => value.includes(key)).map(([, text]) => text);
  let lastGroup = null;
  return (
    <div className="services-colpick" ref={ref}>
      <button type="button" className="btn small" aria-expanded={open} onClick={() => setOpen(!open)} style={{ minWidth: width / 2 }}>
        {chosen.length ? chosen.join(", ") : label}
      </button>
      {open ? (
        <div className="services-colmenu" role="listbox" aria-label={label}>
          {options.length ? null : <span className="faint small">Nothing to select</span>}
          {options.map(([key, text, group]) => {
            const header = group && group !== lastGroup ? <strong key={`g-${group}`} className="small faint">{group}</strong> : null;
            lastGroup = group;
            return [
              header,
              <label key={key}>
                <input
                  type="checkbox"
                  checked={value.includes(key)}
                  onChange={() => onChange(value.includes(key) ? value.filter((item) => item !== key) : [...value, key])}
                />
                {text}
              </label>,
            ];
          })}
        </div>
      ) : null}
    </div>
  );
}

/** Move a value between pages (PHP passes these in the URL hash). */
export const handoff = {
  put(key, value) {
    try {
      sessionStorage.setItem(`services-${key}`, JSON.stringify(value));
    } catch {
      /* storage unavailable */
    }
  },
  take(key) {
    try {
      const text = sessionStorage.getItem(`services-${key}`);
      sessionStorage.removeItem(`services-${key}`);
      return text ? JSON.parse(text) : null;
    } catch {
      return null;
    }
  },
};

/** Hide dialog rows by their form `style` class, as the volt scripts toggle `.style_*` rows. */
export function hideByStyle(form, rules) {
  const fields = formFields(form);
  return (values) => {
    const hidden = [];
    for (const field of fields) {
      if (!field.path || !field.style) continue;
      for (const [cls, visible] of Object.entries(rules(values))) {
        if (field.style.split(/\s+/).includes(cls) && !visible) hidden.push(field.path);
      }
    }
    return hidden;
  };
}
