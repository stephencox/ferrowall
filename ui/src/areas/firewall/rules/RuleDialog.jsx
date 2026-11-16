// "Edit rule" dialog for Firewall: Rules (dialogFilterRule.xml, 26.7), with
// the network/port selectors filter_rule.volt builds from
// list_network_select_options / list_port_select_options, and the
// protocol-dependent ICMP rows.
import { useCallback, useEffect, useState, useTransition } from "react";
import { LoaderCircle, Plus, X } from "lucide-react";
import { Modal, Switch, useToast } from "../../../components/ui.jsx";
import { failure, getJson, postJson } from "../../../lib/api.js";
import { errorFor, FieldRow, flattenRecord, formFields, MultiSelect } from "../kit.jsx";

const API = "/api/firewall/filter";
const FORM = "Firewall/dialogFilterRule";

let selectorCache = null;
/**
 * The pickers' option lists. `fresh` (the rules page opening) fetches them again, as every
 * load of filter_rule.volt does, so a new alias shows up; the dialog reuses that load.
 */
export function loadSelectors(fresh = false) {
  if (fresh) selectorCache = null;
  selectorCache ??= Promise.all([getJson(`${API}/list_network_select_options`), getJson(`${API}/list_port_select_options`)])
    .then(([networks, ports]) => ({ networks, ports }))
    .catch(() => {
      selectorCache = null;
      return { networks: null, ports: null };
    });
  return selectorCache;
}

const groupsOf = (data) =>
  Object.entries(data ?? {})
    .filter(([key]) => key !== "single")
    .map(([key, group]) => ({ key, label: group.label, items: Array.isArray(group.items) ? [] : Object.entries(group.items ?? {}) }));

/** replaceInputWithSelector: pick from aliases/networks or type a single host/network. */
function NetSelector({ id, value, onChange, data, multi }) {
  const [draft, setDraft] = useState("");
  const groups = groupsOf(data);
  const known = new Map(groups.flatMap((group) => group.items));
  const items = value ? value.split(",").filter(Boolean) : [];
  const set = (next) => onChange(next.join(","));
  const add = (item) => {
    const clean = item.trim();
    if (!clean) return;
    // "any" or a typed address stands alone in a multi selector (volt change handler)
    if (!multi) set([clean]);
    else if (clean === "any" || items.includes("any")) set([clean]);
    else if (!items.includes(clean)) set([...items, clean]);
    setDraft("");
  };
  return (
    <div className="fw-r-netsel">
      <div className="chips">
        {items.map((item) => (
          <span key={item} className="chip">
            {known.get(item) ?? item}
            <button type="button" aria-label={`Remove ${item}`} onClick={() => set(items.filter((x) => x !== item))}>
              <X size={12} />
            </button>
          </span>
        ))}
        <select id={id} value="" aria-label="Add" onChange={(event) => add(event.target.value)}>
          <option value="">{items.length ? "Add…" : "Nothing selected"}</option>
          {groups.map((group) => (
            <optgroup key={group.key} label={group.label}>
              {group.items.filter(([key]) => key !== "" && !items.includes(key)).map(([key, label]) => (
                <option key={key} value={key}>{label}</option>
              ))}
            </optgroup>
          ))}
        </select>
      </div>
      <div className="fw-r-single">
        <input
          value={draft}
          placeholder={data?.single?.label ?? "Single host or Network"}
          aria-label={data?.single?.label ?? "Single host or Network"}
          spellCheck={false}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              add(draft);
            }
          }}
        />
        <button type="button" className="icon" aria-label="Add" title="Add" disabled={!draft} onClick={() => add(draft)}>
          <Plus size={15} />
        </button>
      </div>
    </div>
  );
}

/** Port selector: any, a well-known service, a port alias, or a typed port/range. */
function PortSelector({ id, value, onChange, data }) {
  const groups = groupsOf(data);
  const known = groups.some((group) => group.items.some(([key]) => key === value)) || value === "";
  const [custom, setCustom] = useState(!known);
  return (
    <div className="fw-r-portsel">
      <select
        id={id}
        value={custom ? "__single" : value}
        onChange={(event) => {
          if (event.target.value === "__single") {
            setCustom(true);
          } else {
            setCustom(false);
            onChange(event.target.value);
          }
        }}
      >
        <option value="__single">{data?.single?.label ?? "Single port or range"}</option>
        {groups.map((group) => (
          <optgroup key={group.key} label={group.label}>
            {group.items.map(([key, label]) => (
              <option key={key || "any"} value={key}>{label}</option>
            ))}
          </optgroup>
        ))}
      </select>
      {custom ? <input value={value} placeholder="80, 1000-2000" spellCheck={false} aria-label="Port" onChange={(event) => onChange(event.target.value)} /> : null}
    </div>
  );
}

export function RuleDialog({ uuid, copy, presets, onClose, onSaved }) {
  const toast = useToast();
  const fields = formFields(FORM);
  const [record, setRecord] = useState(null);
  const [selectors, setSelectors] = useState({ networks: null, ports: null });
  const [errors, setErrors] = useState({});
  const [advanced, setAdvanced] = useState(false);
  const [fullHelp, setFullHelp] = useState(false);
  const [pending, start] = useTransition();

  useEffect(() => {
    let live = true;
    loadSelectors().then((data) => live && setSelectors(data));
    const url = uuid ? `${API}/get_rule/${uuid}${copy ? "?fetchmode=copy" : ""}` : `${API}/get_rule`;
    getJson(url)
      .catch(() => ({}))
      .then((data) => {
        if (!live) return;
        const flat = flattenRecord(data?.rule ?? {}, "rule");
        for (const [key, value] of Object.entries(presets ?? {})) {
          const path = `rule.${key}`;
          flat[path] = { ...(flat[path] ?? {}), value };
        }
        setRecord(flat);
      });
    return () => {
      live = false;
    };
  }, [uuid, copy, presets]);

  const change = useCallback((id, value) => setRecord((current) => ({ ...current, [id]: { ...(current[id] ?? {}), value } })), []);
  const title = "Edit rule";

  if (!record) {
    return (
      <Modal title={title} onClose={onClose}>
        <div className="skeleton"><span /><span /><span /></div>
      </Modal>
    );
  }

  const protocol = String(record["rule.protocol"]?.value ?? "").toLowerCase();
  function save(event) {
    event.preventDefault();
    const payload = {};
    for (const [path, state] of Object.entries(record)) {
      const field = fields.find((item) => item.id === path);
      if (field?.type === "info") continue;
      payload[path.slice(5)] = state.value ?? "";
    }
    start(async () => {
      const url = uuid && !copy ? `${API}/set_rule/${uuid}` : `${API}/add_rule`;
      const response = await postJson(url, { rule: payload });
      if (response?.result !== "saved") {
        setErrors(response?.validations ?? {});
        toast(failure(response, "Save failed."), "bad");
        return;
      }
      onSaved?.(response);
    });
  }

  let header = null;
  let subheader = null;
  return (
    <Modal
      title={title}
      onClose={onClose}
      wide
      footer={
        <>
          <label className="inline-switch">
            <Switch checked={advanced} label="advanced mode" onChange={setAdvanced} /> advanced mode
          </label>
          <label className="inline-switch">
            <Switch checked={fullHelp} label="full help" onChange={setFullHelp} /> full help
          </label>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="submit" form="fw-rule-dialog" className="btn primary" disabled={pending}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} Save
          </button>
        </>
      }
    >
      <form id="fw-rule-dialog" className="dialog-form" onSubmit={save}>
        {fields.map((field, index) => {
          if (field.type === "header") {
            header = field;
            subheader = null;
            return field.advanced === "true" && !advanced ? null : <h3 key={`h${index}`} className="dialog-header">{field.label}</h3>;
          }
          if (field.type === "subheader") {
            subheader = field;
            return field.advanced === "true" && !advanced ? null : <h4 key={`s${index}`} className="fw-r-subheader">{field.label}</h4>;
          }
          if (!field.id || field.type === "hidden" || field.type === "ignore") return null;
          if ((field.advanced === "true" || header?.advanced === "true" || subheader?.advanced === "true") && !advanced) return null;
          if (!(field.id in record)) return null;
          const style = field.style ?? "";
          if (style.includes("rule_protocol") && !style.split(/\s+/).includes(`protocol_${protocol}`)) return null;
          const state = record[field.id];
          const onChange = (value) => change(field.id, value);
          let custom;
          if (style.includes("net_selector")) {
            custom = <NetSelector id={`fw-${field.id.replace(/\W/g, "_")}`} value={state?.value ?? ""} onChange={onChange} data={selectors.networks} multi={style.includes("net_selector_multi")} />;
          } else if (style.includes("port_selector")) {
            custom = <PortSelector id={`fw-${field.id.replace(/\W/g, "_")}`} value={state?.value ?? ""} onChange={onChange} data={selectors.ports} />;
          } else if (field.type === "select_multiple" && !state?.options) {
            // an empty option list arrives as [] (PHP json of an empty array): a picker with nothing to pick
            custom = <MultiSelect id={`fw-${field.id.replace(/\W/g, "_")}`} value={state?.value ?? ""} options={[]} onChange={onChange} />;
          }
          return (
            <FieldRow key={field.id} field={field} state={state} onChange={onChange} error={errorFor(errors, field.id)} showHelp={fullHelp}>
              {custom}
            </FieldRow>
          );
        })}
      </form>
    </Modal>
  );
}
