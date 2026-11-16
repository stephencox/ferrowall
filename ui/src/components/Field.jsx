import { useEffect, useId, useRef, useState } from "react";
import { Eye, EyeOff, Info, X } from "lucide-react";
import { Switch } from "./ui.jsx";

function maskOf(mask) {
  if (!mask) return null;
  const end = mask.lastIndexOf("/");
  if (!mask.startsWith("/") || end <= 0) return null;
  try {
    return new RegExp(mask.slice(1, end), mask.slice(end + 1).replace(/[^imsu]/g, ""));
  } catch {
    return null;
  }
}

/** Client-side check from the model's own Mask/Required, before the server sees it. */
export function localCheck(field, value) {
  if (!field || field.type === "info") return "";
  if (field.required && field.model !== "BooleanField" && String(value ?? "") === "" && !field.options) return "A value is required.";
  const mask = maskOf(field.mask);
  if (mask && value && !field.multiple && !mask.test(value)) return field.message || "The value does not match the expected format.";
  return "";
}

/**
 * Options are `[key, label]` or `[key, label, group]` pairs (or `{key, label, group}`
 * objects); the group comes from PHP's `optgroup` (getNodes list entries).
 */
export function normalizeOptions(options) {
  return (options ?? []).map((option) =>
    Array.isArray(option)
      ? [String(option[0]), String(option[1] ?? option[0]), option[2] || ""]
      : [String(option.key ?? option.value), String(option.label ?? option.value ?? option.key), option.group || option.optgroup || ""],
  );
}

/** True for a getNodes list field: `{key: {value, selected[, optgroup]}}`. */
export function isOptionDict(value) {
  // PHP's json_encode turns an option map keyed 0, 1, ... into a list; both forms are option lists.
  if (!value || typeof value !== "object") return false;
  const entries = Object.values(value);
  return entries.length > 0 && entries.every((item) => item && typeof item === "object" && "value" in item && "selected" in item);
}

/** A getNodes list field as `{ value, options }`: selected keys joined by "," and the option list in order. */
export function fromOptionDict(dict) {
  const entries = Object.entries(dict ?? {});
  return {
    value: entries.filter(([, item]) => Number(item.selected) === 1 || item.selected === true).map(([key]) => key).join(","),
    options: entries.map(([key, item]) => [key, String(item.value ?? key), item.optgroup || ""]),
  };
}

/** `<option>`s, inside `<optgroup>`s (in first-seen order) when any option names a group. */
export function OptionList({ options }) {
  const list = normalizeOptions(options);
  if (!list.some(([, , group]) => group)) {
    return list.map(([key, label]) => (
      <option key={key} value={key}>
        {label}
      </option>
    ));
  }
  const groups = [];
  for (const option of list) {
    const name = option[2];
    let group = groups.find((item) => item.name === name);
    if (!group) groups.push((group = { name, items: [] }));
    group.items.push(option);
  }
  return groups.map((group) => {
    const items = group.items.map(([key, label]) => (
      <option key={key} value={key}>
        {label}
      </option>
    ));
    return group.name ? (
      <optgroup key={`g:${group.name}`} label={group.name}>
        {items}
      </optgroup>
    ) : (
      items
    );
  });
}

export const isBoolean = (field) =>
  field.type === "checkbox" || field.type === "boolean" || field.model === "BooleanField";

export function Field({ field, value, onChange, error, changed, help, highlight }) {
  const id = useId();
  const [showHelp, setShowHelp] = useState(false);
  const [touched, setTouched] = useState(false);
  const ref = useRef(null);
  // Only nag about a field after the user has been in it; stored values that
  // fail the mask are still flagged straight away.
  const local = value || touched ? localCheck(field, value) : "";
  const message = error || local;

  useEffect(() => {
    if (highlight && ref.current) {
      ref.current.scrollIntoView({ block: "center", behavior: "smooth" });
      ref.current.querySelector("input,select,textarea,button")?.focus({ preventScroll: true });
    }
  }, [highlight]);

  const helpOpen = help || showHelp;
  return (
    <div
      ref={ref}
      className={["field", changed ? "changed" : "", message ? "invalid" : "", highlight ? "flash" : ""].join(" ")}
      data-field={field.id}
      onBlur={() => setTouched(true)}
    >
      <div className="field-label">
        <label htmlFor={id}>
          {field.label}
          {field.required && !isBoolean(field) ? <span className="req" aria-label="required">*</span> : null}
        </label>
        {field.help ? (
          <button
            type="button"
            className={helpOpen ? "icon help on" : "icon help"}
            aria-label={`Help for ${field.label}`}
            aria-expanded={helpOpen}
            onClick={() => setShowHelp((open) => !open)}
          >
            <Info size={14} />
          </button>
        ) : null}
      </div>
      <div className="field-control">
        <Control id={id} field={field} value={value ?? ""} onChange={onChange} />
        {message ? <p className="field-error">{message}</p> : null}
        {helpOpen && field.help ? <p className="field-help">{field.help}</p> : null}
      </div>
    </div>
  );
}

function Control({ id, field, value, onChange }) {
  if (field.type === "info") {
    return <p className="field-static" id={id}>{value || "—"}</p>;
  }
  if (isBoolean(field)) {
    return <Switch id={id} checked={value === "1"} label={field.label} onChange={(next) => onChange(next ? "1" : "0")} />;
  }
  if (field.options && field.multiple) {
    return <Chips id={id} value={value} onChange={onChange} options={field.options} />;
  }
  if (field.options) {
    const options = normalizeOptions(field.options);
    const known = options.some(([key]) => key === value);
    // getNodes lists already carry their own blank option ("" key).
    const blank = options.some(([key]) => key === "");
    return (
      <select id={id} value={value} onChange={(event) => onChange(event.target.value)}>
        {!blank && (!field.required || !known) ? <option value="">{field.hint || (known ? "None" : value ? value : "None")}</option> : null}
        {!known && value ? <option value={value}>{value}</option> : null}
        <OptionList options={options} />
      </select>
    );
  }
  if (field.multiple || field.type === "select_multiple") {
    return <Chips id={id} value={value} onChange={onChange} placeholder={field.hint} />;
  }
  if (field.type === "textbox") {
    return <textarea id={id} rows={4} value={value} placeholder={field.hint} onChange={(event) => onChange(event.target.value)} />;
  }
  if (field.type === "password") {
    return <Secret id={id} value={value} onChange={onChange} />;
  }
  return (
    <input
      id={id}
      value={value}
      placeholder={field.hint || field.default || ""}
      spellCheck={false}
      onChange={(event) => onChange(event.target.value)}
    />
  );
}

function Secret({ id, value, onChange }) {
  const [shown, setShown] = useState(false);
  return (
    <div className="with-button">
      <input id={id} type={shown ? "text" : "password"} value={value} onChange={(event) => onChange(event.target.value)} />
      <button type="button" className="icon" aria-label={shown ? "Hide" : "Show"} onClick={() => setShown(!shown)}>
        {shown ? <EyeOff size={15} /> : <Eye size={15} />}
      </button>
    </div>
  );
}

/** Comma-separated multi value as removable chips (OPNsense's tokenize/select-picker). */
function Chips({ id, value, onChange, options, placeholder }) {
  const [draft, setDraft] = useState("");
  const items = value ? value.split(",").filter(Boolean) : [];
  const list = options ? normalizeOptions(options) : null;
  const labelOf = (key) => list?.find(([k]) => k === key)?.[1] ?? key;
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
      {list ? (
        <select id={id} value="" onChange={(event) => add(event.target.value)} aria-label="Add">
          <option value="">{items.length ? "Add…" : placeholder || "Nothing selected"}</option>
          <OptionList options={list.filter(([key]) => key !== "" && !items.includes(key))} />
        </select>
      ) : (
        <input
          id={id}
          value={draft}
          placeholder={items.length ? "" : placeholder || "Type and press Enter"}
          onChange={(event) => setDraft(event.target.value)}
          onBlur={() => draft && add(draft)}
          onKeyDown={(event) => {
            if (event.key === "Enter" || event.key === ",") {
              event.preventDefault();
              add(draft);
            } else if (event.key === "Backspace" && !draft && items.length) {
              set(items.slice(0, -1));
            }
          }}
        />
      )}
    </div>
    <ChipActions items={items} set={set} all={list ? list.map(([key]) => key).filter((key) => key !== "") : null} />
    </>
  );
}

/** form_input_tr.volt's helpers under a select_multiple: Clear All always; Select All
 * for option lists (`all`); Copy and Paste for free-entry (tokenize) lists. */
export function ChipActions({ items, set, all }) {
  return (
    <div className="chip-actions">
      <button type="button" className="link danger" disabled={!items.length} onClick={() => set([])}>
        Clear All
      </button>
      {all ? (
        <button type="button" className="link" onClick={() => set(all)}>
          Select All
        </button>
      ) : (
        <>
          <button type="button" className="link" disabled={!items.length} onClick={() => navigator.clipboard?.writeText(items.join("\n")).catch(() => {})}>
            Copy
          </button>
          {navigator.clipboard?.readText ? (
            <button
              type="button"
              className="link"
              onClick={async () => {
                const text = await navigator.clipboard.readText().catch(() => "");
                const pasted = text.split(/[\n,]+/).map((item) => item.trim()).filter(Boolean);
                set([...items, ...pasted.filter((item) => !items.includes(item))]);
              }}
            >
              Paste
            </button>
          ) : null}
        </>
      )}
    </div>
  );
}
