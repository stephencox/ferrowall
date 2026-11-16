// base_form + mapDataToFormUI / saveFormToEndpoint: a settings form from the
// 26.7 form XML, values and option lists from GET <get>, saved with POST <set>.
import { useEffect, useState, useTransition } from "react";
import { LoaderCircle, Play, RotateCw, Square } from "lucide-react";
import { Skeleton, Switch, useToast } from "../../components/ui.jsx";
import { failure, getJson, postJson } from "../../lib/api.js";
import { useView } from "../../lib/view.js";
import { ApplyButton, FormField, fieldKey, formFields, initialValue, isOptionNode, optionList, pick, styleVisible } from "./lib.jsx";
import { nestValues } from "./MvcGrid.jsx";

/**
 * form: { form, get, set, root, apply?, applySaves?, title?, extras?, depth? }
 * `depth` is how many id segments name the model root (1 for "settings.x").
 */
export function MvcForm({ spec, onData }) {
  const toast = useToast();
  const view = useView();
  const fields = formFields(spec.form);
  const [data, setData] = useState(null);
  const [values, setValues] = useState({});
  const [errors, setErrors] = useState({});
  const [dirty, setDirty] = useState(false);
  const [advanced, setAdvanced] = useState(false);
  const [fullHelp, setFullHelp] = useState(false);
  const [version, setVersion] = useState(0);
  const [pending, start] = useTransition();

  useEffect(() => {
    let live = true;
    getJson(spec.get)
      .catch((error) => ({ errorMessage: String(error.message || error) }))
      .then((response) => {
        if (!live) return;
        setData(response);
        onData?.(response);
        const root = response?.[spec.root] ?? {};
        const initial = {};
        for (const field of fields) {
          if (!field.id || field.type === "header") continue;
          initial[fieldKey(field)] = initialValue(field, pick(root, fieldKey(field)));
        }
        setValues(initial);
      });
    return () => {
      live = false;
    };
  }, [spec.get, version]);

  async function save() {
    const posted = {};
    for (const field of fields) {
      if (!field.id || ["header", "info", "ignore"].includes(field.type)) continue;
      posted[fieldKey(field)] = values[fieldKey(field)] ?? "";
    }
    const response = await postJson(spec.set, { [spec.root]: nestValues(posted) });
    if (spec.submit && response?.result === "ok") {
      setErrors({});
      await spec.submit.handle(response);
      return true;
    }
    if (response?.result !== "saved") {
      const found = {};
      for (const [name, message] of Object.entries(response?.validations ?? {})) found[name.split(".").slice(1).join(".")] = message;
      setErrors(found);
      toast(response?.errorMessage ? failure(response) : "Please correct the highlighted fields.", "bad");
      return false;
    }
    setErrors({});
    setDirty(true);
    return true;
  }

  if (data === null) return <section className="panel"><Skeleton rows={6} /></section>;
  if (data?.errorMessage) return <div className="notice bad"><strong>{data.errorTitle || "Error"}</strong><p>{data.errorMessage}</p></div>;
  const root = data?.[spec.root] ?? {};
  const keys = fields.filter((field) => field.id).map((field) => fieldKey(field));
  const hasAdvanced = fields.some((field) => field.advanced === "true");
  let headerAdvanced = false;
  return (
    <section className="panel settings">
      <header className="panel-head">
        <h2>{spec.title}</h2>
        <div className="grow" />
        {hasAdvanced ? (
          <label className="inline-switch">
            <Switch checked={advanced || view.advanced} label="advanced mode" onChange={setAdvanced} /> advanced mode
          </label>
        ) : null}
        <label className="inline-switch">
          <Switch checked={fullHelp || view.fullHelp} label="full help" onChange={setFullHelp} /> full help
        </label>
        {spec.service ? <ServiceControl url={spec.service} /> : null}
      </header>
      <fieldset>
        {fields.map((field, index) => {
          if (field.type === "header") {
            headerAdvanced = field.advanced === "true";
            return headerAdvanced && !advanced ? null : <legend key={`h${index}`}>{field.label}</legend>;
          }
          if (!field.id || field.type === "ignore") return null;
          if ((field.advanced === "true" || headerAdvanced) && !(advanced || view.advanced)) return null;
          if (!styleVisible(field, values, keys)) return null;
          const key = fieldKey(field);
          const node = pick(root, key);
          const options = isOptionNode(node) && field.type !== "text" ? optionList(node) : field.options?.map(([k, label]) => ({ key: k, label })) ?? null;
          return (
            <FormField
              key={field.id}
              field={field}
              value={values[key]}
              options={options}
              error={errors[key]}
              help={fullHelp || view.fullHelp}
              onChange={(value) => setValues((current) => ({ ...current, [key]: value }))}
            >
              {spec.extras?.[key]?.({ values, setValues, data }) ?? null}
            </FormField>
          );
        })}
      </fieldset>
      {spec.submit ? (
        <div className="ifc-apply">
          <span />
          <button type="button" className="btn primary" disabled={pending} onClick={() => start(async () => { await save(); })}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} {spec.submit.label}
          </button>
        </div>
      ) : spec.apply ? (
        <ApplyButton
          url={spec.apply}
          dirty={dirty}
          before={spec.applySaves ? save : undefined}
          onDone={() => {
            setDirty(false);
            setVersion((value) => value + 1);
          }}
        />
      ) : (
        <div className="ifc-apply">
          <span />
          <button type="button" className="btn primary" disabled={pending} onClick={() => start(async () => { if (await save()) toast("Saved."); })}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} Save
          </button>
        </div>
      )}
    </section>
  );
}

/** updateServiceControlUI: status plus start/stop/restart. */
export function ServiceControl({ url }) {
  const toast = useToast();
  const [status, setStatus] = useState(null);
  const [pending, start] = useTransition();
  const refresh = () => postJson(`${url}/status`).then((data) => setStatus(data?.status ?? "unknown")).catch(() => setStatus("unknown"));
  useEffect(() => {
    refresh();
  }, [url]);
  const act = (action) =>
    start(async () => {
      const data = await postJson(`${url}/${action}`);
      if (data?.errorMessage) toast(failure(data), "bad");
      await refresh();
    });
  const running = status === "running";
  return (
    <span className="ifc-toolbar">
      <span className={`ifc-badge ${running ? "ok" : status === "stopped" ? "bad" : ""}`}>{status ?? "…"}</span>
      {status && status !== "disabled" ? (
        <>
          <button type="button" className="icon" aria-label="Restart" title="Restart" disabled={pending} onClick={() => act("restart")}><RotateCw size={15} /></button>
          {running ? (
            <button type="button" className="icon" aria-label="Stop" title="Stop" disabled={pending} onClick={() => act("stop")}><Square size={15} /></button>
          ) : (
            <button type="button" className="icon" aria-label="Start" title="Start" disabled={pending} onClick={() => act("start")}><Play size={15} /></button>
          )}
        </>
      ) : null}
    </span>
  );
}
