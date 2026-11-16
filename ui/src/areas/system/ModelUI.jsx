// Model-backed settings forms and grids for the System pages. Values come
// from PHP-style getNodes() replies (option fields as {key: {value, selected}}),
// fields, labels and help from the form XML in meta.json.
import { useEffect, useMemo, useRef, useState } from "react";
import { Check, CopyPlus, LoaderCircle, Pencil, Plus, Save, Square, SquareCheck, Trash2 } from "lucide-react";
import { Field } from "../../components/Field.jsx";
import { Modal, Switch, useToast } from "../../components/ui.jsx";
import { forms } from "../../lib/meta.js";
import { getJson, postJson } from "../../lib/api.js";
import { ServerGrid, useConfirm } from "./common.jsx";
import { gridColumns } from "./grids.js";
import { toRoute, urlHash, useRouteParts } from "../../lib/router.js";

const isOption = (value) => value && typeof value === "object" && !Array.isArray(value) &&
  Object.values(value).length > 0 && Object.values(value).every((item) => item && typeof item === "object" && "selected" in item && "value" in item);
const isUuidMap = (value) => value && typeof value === "object" && Object.keys(value).length > 0 && Object.keys(value).every((key) => /^[0-9a-f-]{36}$/i.test(key));

/** getNodes() -> { values: {path: "a,b"}, options: {path: [[key, label]]} }. */
export function flattenNodes(nodes, prefix = "", out = { values: {}, options: {}, blanks: {} }) {
  if (!nodes || typeof nodes !== "object" || Array.isArray(nodes)) return out;
  for (const [key, value] of Object.entries(nodes)) {
    const path = prefix ? `${prefix}.${key}` : key;
    if (isOption(value)) {
      out.options[path] = Object.entries(value).filter(([option]) => option !== "").map(([option, item]) => [option, String(item.value)]);
      // The blank entry's label (BlankDesc, e.g. "Disabled"), shown for the empty choice.
      if (value[""] && out.blanks) out.blanks[path] = String(value[""].value);
      out.values[path] = Object.entries(value).filter(([, item]) => Number(item.selected) === 1).map(([option]) => option).join(",");
    } else if (value && typeof value === "object" && !Array.isArray(value)) {
      if (!isUuidMap(value)) flattenNodes(value, path, out);
    } else {
      out.values[path] = value == null ? "" : String(value);
    }
  }
  return out;
}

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

const errorFor = (validations, path) => {
  const hit = Object.entries(validations ?? {}).find(([key]) => key === path || key.endsWith(`.${path}`));
  return hit ? (Array.isArray(hit[1]) ? hit[1].join(" ") : String(hit[1])) : "";
};

/**
 * A form header label: the volt prints it as HTML, and some carry a link
 * (hasyncSettings: <a href="/ui/core/hasync_status">Perform synchronization</a>).
 * Only that link markup is turned into an element; anything else stays text.
 */
function headerText(label) {
  const text = String(label ?? "");
  const match = text.match(/^(.*?)<a href="([^"<>]*)">([^<]*)<\/a>(.*)$/s);
  if (!match) return text;
  const [, before, href, inner, after] = match;
  const target = href.startsWith("/") ? `#${toRoute(href)}` : href;
  return <>{before}<a href={target}>{inner.trim()}</a>{after}</>;
}

/** Rows of a form XML with values present in `values`, headers kept. */
function formRows(formName, values, prefixLength = 1, include) {
  const fields = forms[formName] ?? [];
  const rows = [];
  for (const field of fields) {
    if (field.header) {
      rows.push({ header: field.header, advanced: field.advanced });
      continue;
    }
    if (!field.id) continue;
    const path = field.id.split(".").slice(prefixLength).join(".");
    if (include ? include(path) : path in values) rows.push({ ...field, path });
  }
  return rows;
}

function FieldList({ rows, values, options, setValue, validations, advanced, help, readOnly, hidden, blanks = {}, sortByLabel = [] }) {
  let header = null;
  const out = [];
  rows.forEach((row, index) => {
    if (row.header) {
      header = row;
      if (!row.advanced || advanced) out.push(<h3 key={`h${index}`} className="dialog-header">{headerText(row.header)}</h3>);
      return;
    }
    if ((row.advanced || header?.advanced) && !advanced) return;
    if (hidden?.(row.path, values)) return;
    // The form XML type decides multi-select; option lists come from getNodes().
    const field = { ...row, options: options[row.path] ?? (row.type === "dropdown" || row.type === "select_multiple" ? row.options : undefined), multiple: row.type === "select_multiple" };
    if (blanks[row.path] && !field.hint) field.hint = blanks[row.path];
    // SortByValue fields: PHP orders the options by label; our JSON objects come key-sorted.
    if (sortByLabel.includes(row.path) && field.options) field.options = [...field.options].sort((a, b) => String(a[1]).localeCompare(String(b[1])));
    if (readOnly?.includes(row.path)) field.type = "info";
    out.push(
      <Field key={row.path} field={field} value={values[row.path] ?? ""} onChange={(value) => setValue(row.path, value)} error={errorFor(validations, row.path)} help={help} />,
    );
  });
  return out;
}

/**
 * A model settings form. `mode` "apply" is PHP's SimpleActionButton (save,
 * then the apply endpoint); "save" posts set only.
 */
export function ModelForm({ title, get, set, root, form, apply, mode = apply ? "apply" : "save", applyLabel = "Apply", onApplied, footer, readOnly, hidden, sortByLabel }) {
  const toast = useToast();
  const [data, setData] = useState(null);
  const [values, setValues] = useState({});
  const [baseline, setBaseline] = useState({});
  const [validations, setValidations] = useState({});
  const [advanced, setAdvanced] = useState(false);
  const [help, setHelp] = useState(false);
  const [busy, setBusy] = useState(false);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let live = true;
    getJson(get).then((reply) => {
      if (!live) return;
      const flat = flattenNodes(reply?.[root] ?? {});
      setData(flat);
      setValues(flat.values);
      setBaseline(flat.values);
    });
    return () => {
      live = false;
    };
  }, [get, root, tick]);
  const rows = useMemo(() => (data ? formRows(form, data.values) : []), [form, data]);
  if (!data) return <section className="panel"><p className="faint" style={{ padding: 16 }}>Loading…</p></section>;
  const hasAdvanced = rows.some((row) => row.advanced);
  const changed = Object.keys(values).filter((key) => values[key] !== baseline[key]);

  async function submit() {
    setBusy(true);
    const payload = Object.fromEntries(rows.filter((row) => !row.header).map((row) => [row.path, values[row.path] ?? ""]));
    const saved = await postJson(set, { [root]: nestValues(payload) });
    if (saved?.result !== "saved") {
      setValidations(saved?.validations ?? {});
      toast(saved?.validations ? "Please correct the marked fields." : "Save failed.", "bad");
      setBusy(false);
      return;
    }
    setValidations({});
    setBaseline(values);
    if (mode === "apply" && apply) {
      const applied = await postJson(apply, {});
      if (applied?.status && String(applied.status).toLowerCase().trim() !== "ok") toast(`Apply returned: ${applied.status}`, "bad");
      else toast(`${title || "Settings"} applied.`);
      onApplied?.(applied);
    } else {
      toast(`${title || "Settings"} saved.`);
    }
    setBusy(false);
    setTick((value) => value + 1);
  }
  return (
    <section className="panel settings">
      <header className="panel-head">
        {title ? <h2>{title}</h2> : null}
        <div className="grow" />
        {hasAdvanced ? <label className="inline-switch"><Switch checked={advanced} onChange={setAdvanced} label="advanced mode" /> advanced mode</label> : null}
        <label className="inline-switch"><Switch checked={help} onChange={setHelp} label="full help" /> full help</label>
      </header>
      <div className="dialog-form system-formbody">
        <FieldList rows={rows} values={values} options={data.options} setValue={(path, value) => setValues((now) => ({ ...now, [path]: value }))} validations={validations} advanced={advanced} help={help} readOnly={readOnly} hidden={hidden} blanks={data.blanks} sortByLabel={sortByLabel} />
      </div>
      <div className={changed.length ? "savebar dirty" : "savebar"}>
        <span>{changed.length ? `${changed.length} unsaved ${changed.length === 1 ? "change" : "changes"}` : ""}</span>
        {footer}
        <button type="button" className="btn primary" disabled={busy} onClick={submit}>
          {busy ? <LoaderCircle size={15} className="spin" /> : mode === "apply" ? <Check size={15} /> : <Save size={15} />} {mode === "apply" ? applyLabel : "Save"}
        </button>
      </div>
    </section>
  );
}

/**
 * A bootgrid with an edit dialog (UIBootgrid + base_dialog): columns from the
 * dialog form's grid_view unless `columns` is given.
 */
export function ModelGrid({
  search, get, set, add, del, toggle, recordKey, form, columns, apply, applyLabel = "Apply", noun = "item", rowKey = "uuid",
  toolbar, extra, commands, canEdit = () => true, canDelete = () => true, dialogExtra, onSaved, method = "POST", searchable = true,
  version: outerVersion = 0, initialSize = 10, readOnly, columnsFrom, formatters = {}, copy = true, footerExtra,
  hashSearch, hashEdit, openPath, bulk,
}) {
  const toast = useToast();
  const [ask, dialog] = useConfirm();
  const [version, setVersion] = useState(0);
  const [editing, setEditing] = useState(null);
  // PHP's URL actions on this grid: initialSearchPhrase: getUrlHash('search') (hashSearch),
  // triggerEditFor: getUrlHash('edit') (hashEdit), and a controller action that opens one
  // record's dialog, e.g. /ui/cron/item/open/<uuid> (openPath).
  const [initialSearch] = useState(() => (hashSearch ? urlHash("search") || "" : ""));
  const linked = useRouteParts();
  useEffect(() => {
    if (hashEdit && urlHash("edit")) setEditing({ uuid: urlHash("edit") });
  }, [hashEdit]);
  useEffect(() => {
    if (openPath && linked.path.startsWith(`${openPath}/`) && linked.path.length > openPath.length + 1) setEditing({ uuid: linked.path.slice(openPath.length + 1) });
  }, [openPath, linked.path]);
  const [dirty, setDirty] = useState(false);
  const [applying, setApplying] = useState(false);
  const [selected, setSelected] = useState([]);
  const reload = () => setVersion((value) => value + 1);
  const fields = forms[form] ?? [];
  const specs = gridColumns[columnsFrom ?? form] ?? [];
  const toggleKey = specs.find((column) => column.formatter === "rowtoggle")?.id;
  const toggleRender = (column) => (row) => {
    const inverted = column.id === "disabled";
    const on = inverted ? row[column.id] !== "1" && row[column.id] !== true : row[column.id] === "1";
    return (
      <Switch
        checked={on}
        label={on ? "Disable" : "Enable"}
        onChange={async () => {
          await postJson(`${toggle}/${row[rowKey]}/${inverted ? (on ? "0" : "1") : on ? "0" : "1"}`, {});
          if (apply) setDirty(true);
          reload();
        }}
      />
    );
  };
  const auto = specs.map((column) => {
    const custom = formatters[column.formatter] ?? formatters[column.id];
    const render = custom
      ? (row) => custom(row, column)
      : column.formatter === "rowtoggle"
        ? toggleRender(column)
        : column.formatter === "boolean" || column.type === "boolean"
          ? (row) => (row[column.id] === "1" ? <Check size={14} className="yes" /> : "")
          : (row) => row[`%${column.id}`] ?? row[column.id] ?? "";
    return { id: column.id, label: column.label, hidden: !column.visible, sortable: column.sortable !== false, width: column.formatter === "rowtoggle" ? "5em" : undefined, render };
  });
  const shown = [...(columns ?? auto)];
  shown.push({
    id: "commands",
    label: "Commands",
    sortable: false,
    className: "system-nowrap",
    render: (row) => (
      <span className="system-inline system-nowrap">
        {commands?.(row, { reload })}
        {set && canEdit(row) ? <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => setEditing({ uuid: row[rowKey] })}><Pencil size={14} /></button> : null}
        {add && copy && canEdit(row) ? <button type="button" className="icon" title="Clone" aria-label="Clone" onClick={() => setEditing({ uuid: row[rowKey], clone: true })}><CopyPlus size={14} /></button> : null}
        {del && canDelete(row) ? (
          <button
            type="button"
            className="icon danger"
            title="Delete"
            aria-label="Delete"
            onClick={async () => {
              if (!(await ask(`Remove selected ${noun}?`, { title: "Remove" }))) return;
              const response = await postJson(`${del}/${row[rowKey]}`, {});
              if (response?.result !== "deleted") toast(response?.message || response?.errorMessage || `This ${noun} was not deleted.`, "bad");
              else if (apply) setDirty(true);
              reload();
            }}
          >
            <Trash2 size={14} />
          </button>
        ) : null}
      </span>
    ),
  });
  // command_delete_selected / command_toggle_selected: batches of 40 keys,
  // comma separated, in one call each.
  const batches = () => Array.from({ length: Math.ceil(selected.length / 40) }, (_, index) => selected.slice(index * 40, index * 40 + 40).join(","));
  async function deleteSelected() {
    if (!selected.length || !(await ask("Remove selected item(s)?", { title: "Remove" }))) return;
    await Promise.all(batches().map((ids) => postJson(`${del}/${ids}`, {})));
    if (apply) setDirty(true);
    setSelected([]);
    reload();
  }
  async function toggleSelected(on) {
    if (!selected.length) return;
    await Promise.all(batches().map((ids) => postJson(`${toggle}/${ids}/${on ? "1" : "0"}`, {})));
    if (apply) setDirty(true);
    reload();
  }
  async function applyNow() {
    setApplying(true);
    const response = await postJson(apply, {});
    setApplying(false);
    const status = String(response?.status ?? "").toLowerCase().trim();
    if (status && status !== "ok") toast(`Apply returned: ${response.status}`, "bad");
    else {
      setDirty(false);
      toast("Changes applied.");
    }
    reload();
  }
  return (
    <>
      <ServerGrid
        search={search}
        method={method}
        columns={shown}
        rowKey={rowKey}
        extra={extra}
        toolbar={toolbar}
        version={version + outerVersion}
        searchable={searchable}
        initialSearch={initialSearch}
        initialSize={initialSize}
        selection={bulk ? { selected, setSelected } : undefined}
        rowClass={(row) => (toggleKey && (toggleKey === "disabled" ? row[toggleKey] === "1" : row[toggleKey] === "0") ? "off" : "")}
        footer={
          <>
            {add ? <button type="button" className="btn primary" onClick={() => setEditing({ uuid: null })}><Plus size={15} /> Add</button> : null}
            {bulk?.toggle && toggle ? (
              <>
                <button type="button" className="btn" title="Enable selected" disabled={!selected.length} onClick={() => toggleSelected(true)}><SquareCheck size={15} /> Enable selected</button>
                <button type="button" className="btn" title="Disable selected" disabled={!selected.length} onClick={() => toggleSelected(false)}><Square size={15} /> Disable selected</button>
              </>
            ) : null}
            {bulk?.del && del ? <button type="button" className="btn" title="Delete selected" disabled={!selected.length} onClick={deleteSelected}><Trash2 size={15} /> Delete selected</button> : null}
            {footerExtra}
            {apply ? (
              <button type="button" className={dirty ? "btn primary" : "btn"} disabled={applying} onClick={applyNow}>
                {applying ? <LoaderCircle size={15} className="spin" /> : null} {applyLabel}
              </button>
            ) : null}
            {dirty ? <span className="small">The configuration has been changed. You must apply the changes in order for them to take effect.</span> : null}
          </>
        }
      />
      {editing ? (
        <RecordDialog
          get={get}
          set={set}
          add={add}
          recordKey={recordKey}
          form={form}
          noun={noun}
          editing={editing}
          extra={dialogExtra}
          readOnly={readOnly}
          onClose={() => setEditing(null)}
          onSaved={(response) => {
            setEditing(null);
            if (apply) setDirty(true);
            onSaved?.(response);
            reload();
          }}
        />
      ) : null}
      {dialog}
    </>
  );
}

export function RecordDialog({ get, set, add, recordKey, form, noun, editing, onClose, onSaved, extra, readOnly }) {
  const toast = useToast();
  const [data, setData] = useState(null);
  const [values, setValues] = useState({});
  const [validations, setValidations] = useState({});
  const [advanced, setAdvanced] = useState(false);
  const [busy, setBusy] = useState(false);
  const valuesRef = useRef(values);
  valuesRef.current = values;
  useEffect(() => {
    let live = true;
    getJson(editing.uuid ? `${get}/${editing.uuid}` : get).then((reply) => {
      if (!live) return;
      const flat = flattenNodes(reply?.[recordKey] ?? {});
      setData(flat);
      setValues(flat.values);
    });
    return () => {
      live = false;
    };
  }, [get, editing, recordKey]);
  const title = `${editing.uuid && !editing.clone ? "Edit" : "Add"} ${noun}`;
  if (!data) return <Modal title={title} onClose={onClose}><p className="faint">Loading…</p></Modal>;
  const rows = formRows(form, data.values);
  const hasAdvanced = rows.some((row) => row.advanced);
  async function save() {
    setBusy(true);
    const payload = Object.fromEntries(rows.filter((row) => !row.header).map((row) => [row.path, valuesRef.current[row.path] ?? ""]));
    const url = editing.uuid && !editing.clone ? `${set}/${editing.uuid}` : add;
    const response = await postJson(url, { [recordKey]: nestValues(payload) });
    setBusy(false);
    if (response?.result !== "saved") {
      setValidations(response?.validations ?? {});
      toast(response?.message || response?.errorMessage || "Please correct the marked fields.", "bad");
      return;
    }
    onSaved(response);
  }
  return (
    <Modal
      title={title}
      onClose={onClose}
      wide={rows.length > 8}
      footer={
        <>
          {hasAdvanced ? <label className="inline-switch"><Switch checked={advanced} onChange={setAdvanced} label="advanced mode" /> advanced mode</label> : null}
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="button" className="btn primary" disabled={busy} onClick={save}>{busy ? <LoaderCircle size={15} className="spin" /> : null} Save</button>
        </>
      }
    >
      <div className="dialog-form">
        <FieldList rows={rows} values={values} options={data.options} setValue={(path, value) => setValues((now) => ({ ...now, [path]: value }))} validations={validations} advanced={advanced} readOnly={readOnly} />
        {extra?.({ values, setValues, editing })}
      </div>
    </Modal>
  );
}
