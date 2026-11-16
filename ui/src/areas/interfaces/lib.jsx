// Shared pieces for the Interfaces area: the 26.7 form XML (forms.json,
// extracted from the guest's controllers/*/forms), PHP getNodes() values,
// a form field renderer, an in-page confirm, and the apply button.
import { useEffect, useId, useState, useTransition } from "react";
import { Info, LoaderCircle, X } from "lucide-react";
import forms from "./forms.json";
import { Modal, Switch, useToast } from "../../components/ui.jsx";
import { failure, postJson } from "../../lib/api.js";
import "./interfaces.css";

/** Fields of one form XML ("Interfaces/dialogVlan"). */
export const formFields = (name) => forms[name] ?? [];

/** Field key below the form prefix: "vlan.tag" -> "tag", "ping.settings.fam" -> "settings.fam". */
export const fieldKey = (field, depth = 1) => field.id?.split(".").slice(depth).join(".") ?? "";

/** Bootgrid columns from a dialog form, as base_bootgrid_table renders them. */
export function gridColumns(name) {
  return formFields(name)
    .filter((field) => field.id && field.type !== "header" && field.grid?.ignore !== "true")
    .map((field, index) => ({
      id: field.grid?.["column-id"] || fieldKey(field),
      label: field.label,
      visible: field.grid?.visible !== "false",
      formatter: field.grid?.formatter || (field.type === "checkbox" ? "boolean" : undefined),
      type: field.grid?.type || (field.type === "checkbox" ? "boolean" : "string"),
      width: field.grid?.width,
      sequence: Number(field.grid?.sequence ?? 1000 + index),
      mode: field.grid?.mode,
    }))
    .sort((a, b) => a.sequence - b.sequence);
}

/** A PHP getNodes() leaf: string, or {key: {value, selected}} (object or list). */
export function isOptionNode(node) {
  return node !== null && typeof node === "object";
}

export function optionList(node) {
  if (!isOptionNode(node)) return [];
  const entries = Array.isArray(node) ? node.map((value, index) => [String(index), value]) : Object.entries(node);
  return entries.map(([key, item]) => ({
    key,
    label: typeof item === "object" ? String(item?.value ?? key) : String(item),
    selected: typeof item === "object" ? Number(item?.selected) === 1 : false,
    optgroup: typeof item === "object" ? item?.optgroup : undefined,
  }));
}

/** The value a form posts for a getNodes() leaf. */
export function nodeValue(node) {
  if (!isOptionNode(node)) return node == null ? "" : String(node);
  return optionList(node)
    .filter((option) => option.selected)
    .map((option) => option.key)
    .join(",");
}

/** A form control's starting value: a dropdown with nothing selected shows (and posts) its first option, as a browser select does. */
export function initialValue(field, node) {
  const value = nodeValue(node);
  if (value === "" && field.type === "dropdown" && isOptionNode(node)) {
    const options = optionList(node);
    if (options.length && !options.some((option) => option.key === "")) return options[0].key;
  }
  return value;
}

/** Read a dotted path out of a nested object. */
export function pick(data, path) {
  return path.split(".").reduce((cursor, part) => (cursor == null ? undefined : cursor[part]), data);
}

/** Fields hidden by `style` toggles ("mode mode_carp" shows only when mode is carp). */
export function styleVisible(field, values, keys) {
  const classes = (field.style || "").split(/\s+/).filter(Boolean);
  for (const name of classes) {
    if (!keys.includes(name)) continue;
    const allowed = classes.filter((cls) => cls.startsWith(`${name}_`)).map((cls) => cls.slice(name.length + 1));
    if (allowed.length && !allowed.includes(values[name] ?? "")) return false;
  }
  return true;
}

/** One form row, as base_form / base_dialog render a field. */
export function FormField({ field, value, options, onChange, error, help, children }) {
  const id = useId();
  const [open, setOpen] = useState(false);
  const shownHelp = help || open;
  return (
    <div className={["field", error ? "invalid" : ""].join(" ")} data-field={field.id}>
      <div className="field-label">
        <label htmlFor={id}>{field.label}</label>
        {field.help ? (
          <button type="button" className={shownHelp ? "icon help on" : "icon help"} aria-label={`Help for ${field.label}`} onClick={() => setOpen(!open)}>
            <Info size={14} />
          </button>
        ) : null}
      </div>
      <div className="field-control">
        <Control id={id} field={field} value={value ?? ""} options={options} onChange={onChange} />
        {children}
        {error ? <p className="field-error">{Array.isArray(error) ? error.join(" ") : error}</p> : null}
        {shownHelp && field.help ? <p className="field-help">{field.help}</p> : null}
      </div>
    </div>
  );
}

function grouped(options) {
  const groups = [];
  for (const option of options) {
    const name = option.optgroup ?? "";
    let group = groups.find((item) => item.name === name);
    if (!group) groups.push((group = { name, items: [] }));
    group.items.push(option);
  }
  return groups;
}

function Control({ id, field, value, options, onChange }) {
  const type = field.type;
  if (type === "info") return <p className="field-static mono" id={id}>{value || " "}</p>;
  if (type === "checkbox") return <Switch id={id} checked={value === "1"} label={field.label} onChange={(next) => onChange(next ? "1" : "0")} />;
  if (type === "textbox") return <textarea id={id} rows={4} value={value} placeholder={field.hint} onChange={(event) => onChange(event.target.value)} />;
  if (type === "password") return <input id={id} type="password" value={value} autoComplete="new-password" onChange={(event) => onChange(event.target.value)} />;
  if ((field.style || "").includes("tokenize")) {
    return <Tokens id={id} value={value} onChange={onChange} hint={field.hint} />;
  }
  if (type === "select_multiple" && options) {
    return <MultiSelect id={id} value={value} options={options} onChange={onChange} />;
  }
  if (type === "select_multiple") {
    return <Tokens id={id} value={value} onChange={onChange} hint={field.hint} />;
  }
  if (type === "dropdown" && options) {
    const groups = grouped(options);
    return (
      <select id={id} value={value} onChange={(event) => onChange(event.target.value)}>
        {options.some((option) => option.key === value) ? null : <option value={value}>{value}</option>}
        {groups.map((group) =>
          group.name ? (
            <optgroup key={group.name} label={group.name}>
              {group.items.map((option) => <option key={option.key} value={option.key}>{option.label}</option>)}
            </optgroup>
          ) : (
            group.items.map((option) => <option key={option.key} value={option.key}>{option.label}</option>)
          ),
        )}
      </select>
    );
  }
  return <input id={id} value={value} placeholder={field.hint || ""} spellCheck={false} onChange={(event) => onChange(event.target.value)} />;
}

export function MultiSelect({ id, value, options, onChange }) {
  const items = value ? value.split(",").filter(Boolean) : [];
  const labelOf = (key) => options.find((option) => option.key === key)?.label ?? key;
  const set = (next) => onChange(next.join(","));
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
      <select id={id} value="" aria-label="Add" onChange={(event) => event.target.value && set([...items, event.target.value])}>
        {/* form_input_tr.volt: a select_multiple carries title="Nothing selected", which
          bootstrap-select shows ahead of the hint (data-none-selected-text). */}
        <option value="">{items.length ? "Add…" : "Nothing selected"}</option>
        {options.filter((option) => !items.includes(option.key) && option.key !== "").map((option) => (
          <option key={option.key} value={option.key}>{option.label}</option>
        ))}
      </select>
    </div>
  );
}

function Tokens({ id, value, onChange, hint }) {
  const [draft, setDraft] = useState("");
  const items = value ? value.split(",").filter(Boolean) : [];
  const set = (next) => onChange(next.join(","));
  const add = (text) => {
    const clean = text.trim();
    if (clean && !items.includes(clean)) set([...items, clean]);
    setDraft("");
  };
  return (
    <div className="chips">
      {items.map((item) => (
        <span key={item} className="chip">
          {item}
          <button type="button" aria-label={`Remove ${item}`} onClick={() => set(items.filter((x) => x !== item))}>
            <X size={12} />
          </button>
        </span>
      ))}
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
    </div>
  );
}

/** In-page confirmation (no native confirm()). */
export function Confirm({ title, message, action = "Yes", danger = true, onYes, onClose }) {
  const [pending, start] = useTransition();
  return (
    <Modal
      title={title}
      onClose={onClose}
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="button" className={danger ? "btn danger" : "btn primary"} disabled={pending} onClick={() => start(async () => { await onYes(); onClose(); })}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} {action}
          </button>
        </>
      }
    >
      <p className="ifc-pre">{message}</p>
    </Modal>
  );
}

/** base_apply_button + SimpleActionButton: POST the endpoint, show the result. */
export function ApplyButton({ url, label = "Apply", dirty, onDone, before }) {
  const toast = useToast();
  const [pending, start] = useTransition();
  return (
    <div className={dirty ? "ifc-apply dirty" : "ifc-apply"}>
      {dirty ? <span>The configuration has been changed. You must apply the changes in order for them to take effect.</span> : <span />}
      <button
        type="button"
        className="btn primary"
        disabled={pending}
        onClick={() =>
          start(async () => {
            if (before && !(await before())) return;
            const data = await postJson(url);
            if (data?.status && String(data.status).toLowerCase() !== "failed" && !data.errorMessage) {
              toast(`${label}: ${data.status}`);
              onDone?.(data);
            } else {
              toast(failure(data, `${label} failed.`), "bad");
            }
          })
        }
      >
        {pending ? <LoaderCircle size={15} className="spin" /> : null} {label}
      </button>
    </div>
  );
}

/** Fetch JSON once per key change; returns [data, reload, loading]. */
export function useJson(load, deps) {
  const [state, setState] = useState({ data: undefined, loading: true, version: 0 });
  useEffect(() => {
    let live = true;
    setState((current) => ({ ...current, loading: true }));
    Promise.resolve(load())
      .catch((error) => ({ errorMessage: String(error.message || error) }))
      .then((data) => live && setState((current) => ({ ...current, data, loading: false })));
    return () => {
      live = false;
    };
  }, [...deps, state.version]);
  return [state.data, () => setState((current) => ({ ...current, version: current.version + 1 })), state.loading];
}

export const errorText = (data, fallback) => failure(data, fallback);
