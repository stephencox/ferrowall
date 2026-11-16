import { use, useActionState, useEffect, useMemo, useRef, useState } from "react";
import { LoaderCircle, RotateCcw, Save } from "lucide-react";
import { Field, fromOptionDict, isOptionDict, localCheck } from "./Field.jsx";
import { ApplyBanner, useToast } from "./ui.jsx";
import { failure, invalidate, postJson, saved, useRead } from "../lib/api.js";
import { humanize, matchSettingsForm } from "../lib/meta.js";
import { legacyLabels, useView } from "../lib/view.js";

/** Flat `path → value`; getNodes list fields become their selected keys, with the
 * option list (and PHP optgroups) collected in `options` when given. */
function flatten(value, prefix, out, options) {
  if (prefix && isOptionDict(value)) {
    const list = fromOptionDict(value);
    out[prefix] = list.value;
    if (options) options[prefix] = list.options;
    return out;
  }
  if (value && typeof value === "object" && !Array.isArray(value)) {
    const keys = Object.keys(value).filter((key) => !key.startsWith("%"));
    if (keys.length > 0 && keys.every((key) => /^[0-9a-f-]{36}$/i.test(key))) return out;
    for (const key of keys) flatten(value[key], prefix ? `${prefix}.${key}` : key, out, options);
    return out;
  }
  if (prefix) out[prefix] = value == null ? "" : String(value);
  return out;
}

function nest(values) {
  const root = {};
  for (const [path, value] of Object.entries(values)) {
    const parts = path.split(".");
    let cursor = root;
    for (const part of parts.slice(0, -1)) cursor = cursor[part] ??= {};
    cursor[parts.at(-1)] = value;
  }
  return root;
}

function legacyField(root, path) {
  const known = legacyLabels[root]?.[path];
  const dns = path.match(/^dns(\d)(gw)?$/);
  const label = known?.[0] ?? (dns ? (dns[2] ? `DNS server ${dns[1]} gateway` : `DNS server ${dns[1]}`) : humanize(path.split(".").pop()));
  return { id: `${root}.${path}`, label, help: known?.[1], type: "text", advanced: dns ? Number(dns[1]) > 2 : !known };
}

/** Build the rows to render: OPNsense's form XML where one matches, else labelled data. */
function layout(form, values, liveOptions = {}) {
  const paths = Object.keys(values);
  const match = matchSettingsForm(form.root, form.section, paths, form.get);
  const rows = [];
  const covered = new Set();
  if (match) {
    for (const field of match.fields) {
      if (field.header) {
        rows.push({ header: field.header, advanced: field.advanced });
        continue;
      }
      const path = field.id.split(".").slice(1).join(".");
      if (!(path in values)) continue;
      covered.add(path);
      rows.push(liveOptions[path] ? { ...field, path, options: liveOptions[path] } : { ...field, path });
    }
  }
  // Legacy pages: the labelled fields in OPNsense's on-screen order, then the rest.
  const order = Object.keys(legacyLabels[form.root] ?? {});
  const rank = (path) => (order.includes(path) ? order.indexOf(path) : order.length);
  const rest = paths.filter((path) => !covered.has(path)).sort((a, b) => rank(a) - rank(b));
  if (rest.length) {
    if (match) rows.push({ header: "Other stored settings", advanced: true });
    for (const path of rest) {
      const field = legacyField(form.root, path);
      if (liveOptions[path]) field.options = liveOptions[path];
      else if (["0", "1"].includes(values[path]) && !/(port|size|count|timeout|ttl|mtu|level|days|hours|minutes)$/i.test(path)) field.type = "checkbox";
      rows.push({ ...field, path, advanced: match ? true : field.advanced });
    }
  }
  return { rows, source: match?.name };
}

export function SettingsForm({ form }) {
  const data = use(useRead(form.get));
  return <SettingsBody key={form.get} form={form} data={data} />;
}

function SettingsBody({ form, data }) {
  const toast = useToast();
  const view = useView();
  const [initial, liveOptions] = useMemo(() => {
    const options = {};
    const all = flatten(data?.[form.root] ?? {}, "", {}, options);
    if (!form.section) return [all, options];
    return [Object.fromEntries(Object.entries(all).filter(([path]) => path.startsWith(`${form.section}.`))), options];
  }, [data, form.root, form.section]);
  const [baseline, setBaseline] = useState(initial);
  const [values, setValues] = useState(initial);
  const [needsApply, setNeedsApply] = useState(false);
  const valuesRef = useRef(values);
  valuesRef.current = values;
  const { rows, source } = useMemo(() => layout(form, initial, liveOptions), [form, initial, liveOptions]);

  const advancedCount = rows.filter((row) => !row.header && row.advanced).length;
  useEffect(() => view.setAdvancedCount?.(form.get, advancedCount), [advancedCount, form.get]);

  const [result, saveAction, saving] = useActionState(async () => {
    const response = await postJson(form.set, { [form.root]: nest(valuesRef.current) });
    if (!saved(response)) {
      toast(failure(response, "Save failed."), "bad");
      return { validations: response?.validations ?? {} };
    }
    invalidate(form.get);
    setBaseline(valuesRef.current);
    if (form.apply) setNeedsApply(true);
    toast(`${form.title} saved.`);
    return { validations: {} };
  }, { validations: {} });

  const changed = Object.keys(values).filter((path) => values[path] !== baseline[path]);
  const errorFor = (path) => {
    const entries = Object.entries(result.validations || {});
    const hit = entries.find(([key]) => key === path || key.endsWith(`.${path}`) || path.endsWith(`.${key}`));
    return hit ? (Array.isArray(hit[1]) ? hit[1].join(" ") : hit[1]) : "";
  };
  const blocking = rows.some((row) => !row.header && changed.includes(row.path) && localCheck(row, values[row.path]));

  // Hide headers whose fields are all hidden.
  const visible = [];
  for (const row of rows) {
    if (row.header) {
      if (row.advanced && !view.advanced) continue;
      visible.push({ ...row, items: [] });
      continue;
    }
    if (row.advanced && !view.advanced && view.focus !== row.id) continue;
    if (!visible.length || !visible.at(-1).items) visible.push({ header: null, items: [] });
    visible.at(-1).items.push(row);
  }

  return (
    <form className="panel settings" action={saveAction}>
      <header className="panel-head">
        <h2>{form.title}</h2>
        {source ? <span className="tag quiet" title="Labels, help and options come from this OPNsense form definition.">{source}.xml</span> : null}
      </header>
      {needsApply && form.apply ? <ApplyBanner url={form.apply} onDone={() => setNeedsApply(false)} /> : null}
      {visible.map((group, index) =>
        group.items.length ? (
          <fieldset key={index}>
            {group.header ? <legend>{group.header}</legend> : null}
            {group.items.map((row) => (
              <Field
                key={row.path}
                field={row}
                value={values[row.path]}
                onChange={(value) => setValues((current) => ({ ...current, [row.path]: value }))}
                error={errorFor(row.path)}
                changed={changed.includes(row.path)}
                help={view.fullHelp}
                highlight={view.focus === row.id}
              />
            ))}
          </fieldset>
        ) : null,
      )}
      <div className={changed.length ? "savebar dirty" : "savebar"}>
        <span>
          {changed.length
            ? `${changed.length} unsaved ${changed.length === 1 ? "change" : "changes"}`
            : "All changes saved"}
        </span>
        <button type="button" className="btn" disabled={!changed.length || saving} onClick={() => setValues(baseline)}>
          <RotateCcw size={15} /> Revert
        </button>
        <button type="submit" className="btn primary" disabled={!changed.length || saving || blocking}>
          {saving ? <LoaderCircle size={15} className="spin" /> : <Save size={15} />} Save
        </button>
      </div>
    </form>
  );
}
