// System: Configuration: Wizard (initial_setup.volt): Welcome, General
// Information, Network [WAN], Network [LAN], Deployment type, Set initial
// password and Finish. "Next" validates through initial_setup/set and only
// moves on when the current step has no errors; Apply posts configure.
import { useEffect, useMemo, useState } from "react";
import { LoaderCircle } from "lucide-react";
import { Field } from "../../components/Field.jsx";
import { useToast } from "../../components/ui.jsx";
import { forms } from "../../lib/meta.js";
import { getJson, postJson } from "../../lib/api.js";
import { flattenNodes, nestValues } from "./ModelUI.jsx";

const steps = [
  { id: "step_0", title: "Welcome", message: "This wizard will guide you through the initial system configuration. The wizard may be stopped at any time by clicking the logo image at the top of the screen." },
  { id: "step_1", title: "General Information", form: "Core/wizard_general_info" },
  { id: "step_2", title: "Network [WAN]", form: "Core/wizard_network_wan" },
  { id: "step_3", title: "Network [LAN]", form: "Core/wizard_network_lan" },
  { id: "step_4", title: "Deployment type", form: "Core/wizard_deployment_type" },
  { id: "step_5", title: "Set initial password", form: "Core/wizard_root_password" },
  { id: "step_final", title: "Finish", message: "This is the last step in the wizard, click apply to reconfigure the firewall." },
];

/** The `wan_options wan_options_<type>` styles of wizard_network_wan.xml. */
const wanOptions = {
  "interfaces.wan.ipaddr": "static",
  "interfaces.wan.gateway": "static",
  "interfaces.wan.dhcphostname": "dhcp",
  "interfaces.wan.pppoe_username": "pppoe",
  "interfaces.wan.pppoe_password": "pppoe",
  "interfaces.wan.pppoe_provider": "pppoe",
};
/** Tokenized fields that accept new entries (`allownew`). */
const freeLists = new Set(["dns_servers"]);

function rowsOf(form, values) {
  const rows = [];
  for (const field of forms[form] ?? []) {
    if (field.header) {
      rows.push({ header: field.header });
      continue;
    }
    if (!field.id) continue;
    const path = field.id.split(".").slice(1).join(".");
    if (path in values) rows.push({ ...field, path });
  }
  return rows;
}

const messageFor = (validations, path) => {
  const hit = validations[`wizard.${path}`];
  return hit ? (Array.isArray(hit) ? hit.join(" ") : String(hit)) : "";
};

export function Wizard() {
  const toast = useToast();
  const [data, setData] = useState(null);
  const [values, setValues] = useState({});
  const [current, setCurrent] = useState(0);
  const [reached, setReached] = useState(0);
  const [validations, setValidations] = useState({});
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    getJson("/api/core/initial_setup/get").then((reply) => {
      const flat = flattenNodes(reply?.wizard ?? {});
      for (const key of freeLists) delete flat.options[key];
      setData(flat);
      setValues(flat.values);
    });
  }, []);
  const stepRows = useMemo(() => steps.map((step) => (step.form && data ? rowsOf(step.form, data.values) : [])), [data]);
  if (!data) return <section className="panel"><p className="faint" style={{ padding: 16 }}>Loading…</p></section>;

  const payload = () => {
    const flat = {};
    for (const rows of stepRows) for (const row of rows) if (!row.header) flat[row.path] = values[row.path] ?? "";
    return { wizard: nestValues(flat) };
  };

  async function next() {
    setBusy(true);
    const reply = await postJson("/api/core/initial_setup/set", payload());
    setBusy(false);
    const found = reply?.validations ?? {};
    setValidations(found);
    const here = stepRows[current].some((row) => !row.header && `wizard.${row.path}` in found);
    if (reply?.result !== "saved" && here) return;
    setCurrent(current + 1);
    setReached(Math.max(reached, current + 1));
  }

  async function apply() {
    setBusy(true);
    const reply = await postJson("/api/core/initial_setup/configure", payload());
    setBusy(false);
    if (reply?.validations || reply?.result === "failed") {
      setValidations(reply?.validations ?? {});
      toast(reply?.errorMessage || "Please correct the marked fields.", "bad");
      return;
    }
    window.location.assign("/");
  }

  async function abort() {
    await postJson("/api/core/initial_setup/abort", {});
    window.location.assign("/");
  }

  const step = steps[current];
  const wanType = values["interfaces.wan.ipv4_type"];
  return (
    <>
      <div className="system-tabs" role="tablist">
        {steps.map((item, index) => (index <= reached ? (
          <button key={item.id} type="button" role="tab" aria-selected={index === current} onClick={() => setCurrent(index)}>{item.title}</button>
        ) : null))}
      </div>
      <section className="panel settings">
        {step.message ? <div className="system-formbody"><p>{step.message}</p></div> : null}
        {step.form ? (
          <div className="dialog-form system-formbody">
            {stepRows[current].map((row, index) => {
              if (row.header) return <h3 key={`h${index}`} className="dialog-header">{row.header}</h3>;
              if (wanOptions[row.path] && wanOptions[row.path] !== wanType) return null;
              const field = { ...row, options: data.options[row.path], multiple: row.type === "select_multiple" };
              return (
                <Field
                  key={row.path}
                  field={field}
                  value={values[row.path] ?? ""}
                  onChange={(value) => setValues((now) => ({ ...now, [row.path]: value }))}
                  error={messageFor(validations, row.path)}
                />
              );
            })}
          </div>
        ) : null}
        <div className="system-actions">
          {current < steps.length - 1 ? (
            <>
              <button type="button" className="btn primary" id={`btn_next_${current + 1}`} disabled={busy} onClick={next}>
                {busy ? <LoaderCircle size={15} className="spin" /> : null} <b>Next</b>
              </button>
              {current === 0 ? <><div className="grow" /><button type="button" className="btn primary" id="abort" onClick={abort}><b>Abort</b></button></> : null}
            </>
          ) : (
            <button type="button" className="btn primary" id="apply" disabled={busy} onClick={apply}>
              <b>Apply</b> {busy ? <LoaderCircle size={15} className="spin" /> : null}
            </button>
          )}
        </div>
      </section>
    </>
  );
}
