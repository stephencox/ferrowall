// Legacy pages: Interfaces: Devices: Point-to-Point (interfaces_ppps.php and
// its edit page), Wireless devices (interfaces_wireless.php), the TAP menu
// entry (no such page in 26.7).
import { useEffect, useState, useTransition } from "react";
import { LoaderCircle, Pencil, Plus, Trash2 } from "lucide-react";
import { Modal, Skeleton, Switch, useToast } from "../../components/ui.jsx";
import { failure, getJson, postJson } from "../../lib/api.js";
import { Confirm, MultiSelect } from "./lib.jsx";
import { leaveLegacy, useRouteParts } from "../../lib/router.js";

function ErrorList({ errors }) {
  if (!errors?.length) return null;
  return (
    <div className="notice bad">
      <ul>{errors.map((error, index) => <li key={index}>{error}</li>)}</ul>
    </div>
  );
}

/** A plain legacy table: rows from search_item, edit/delete per row, add on top. */
function LegacyList({ base, title, columns, noun, confirmText, Editor, editPath, listPath }) {
  const toast = useToast();
  const [data, setData] = useState(null);
  const [version, setVersion] = useState(0);
  const [editing, setEditing] = useState(null);
  // <page>_edit.php[?id=N]: the edit page (add without a valid id), here as the dialog.
  const linked = useRouteParts();
  useEffect(() => {
    if (editPath && linked.path === editPath) setEditing({ id: linked.query.get("id") });
  }, [linked, editPath]);
  const close = () => {
    setEditing(null);
    if (editPath) leaveLegacy(editPath, listPath);
  };
  const [confirm, setConfirm] = useState(null);
  const [errors, setErrors] = useState([]);
  useEffect(() => {
    getJson(`${base}/search_item`).then(setData).catch((error) => setData({ errorMessage: String(error.message || error) }));
  }, [base, version]);
  const reload = () => setVersion((value) => value + 1);
  return (
    <>
      <ErrorList errors={errors} />
      <section className="panel grid">
        <header className="panel-head">
          <h2>{title}</h2>
        </header>
        {data === null ? <Skeleton rows={3} /> : (
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  {columns.map(([id, label]) => <th key={id}>{label}</th>)}
                  <th className="actions">
                    <button type="button" className="btn primary" aria-label="Add" title="Add" onClick={() => setEditing({ id: null })}><Plus size={15} /></button>
                  </th>
                </tr>
              </thead>
              <tbody>
                {(data.rows ?? []).map((row) => (
                  <tr key={row.id}>
                    {columns.map(([id]) => <td key={id}>{row[id]}</td>)}
                    <td className="actions">
                      <span className="ifc-cmds">
                        <button type="button" className="icon" aria-label="Edit" title="Edit" onClick={() => setEditing({ id: row.id })}><Pencil size={15} /></button>
                        <button
                          type="button"
                          className="icon danger"
                          aria-label="Delete"
                          title="Delete"
                          onClick={() =>
                            setConfirm({
                              title: noun,
                              message: confirmText,
                              onYes: async () => {
                                const response = await postJson(`${base}/del_item/${row.id}`);
                                setErrors(response?.input_errors ?? []);
                                if (response?.result !== "deleted" && !response?.input_errors) toast(failure(response, "Not deleted."), "bad");
                                reload();
                              },
                            })
                          }
                        >
                          <Trash2 size={15} />
                        </button>
                      </span>
                    </td>
                  </tr>
                ))}
                {!(data.rows ?? []).length ? <tr><td colSpan={columns.length + 1} className="empty">&nbsp;</td></tr> : null}
              </tbody>
            </table>
          </div>
        )}
      </section>
      {editing ? <Editor key={String(editing.id)} base={base} id={editing.id} onClose={close} onSaved={() => { close(); reload(); }} /> : null}
      {confirm ? <Confirm {...confirm} action="Yes" onClose={() => setConfirm(null)} /> : null}
    </>
  );
}

function Row({ label, help, children }) {
  return (
    <div className="field">
      <div className="field-label"><label>{label}</label></div>
      <div className="field-control">
        {children}
        {help ? <p className="field-help">{help}</p> : null}
      </div>
    </div>
  );
}

const PPP_TYPES = [["ppp", "PPP"], ["pppoe", "PPPoE"], ["pptp", "PPTP"], ["l2tp", "L2TP"]];

const PROVIDERS = "/api/interfaces/ppp_settings/service_providers";

/**
 * interfaces_ppps_edit.php "Service Provider": Country -> Provider -> Plan
 * (getserviceproviders.php); picking a plan fills phone, APN, username and
 * password like the page's script. Lists are sorted as the script sorts them.
 */
function ServiceProvider({ onPick }) {
  const [countries, setCountries] = useState([]);
  const [country, setCountry] = useState("");
  const [providers, setProviders] = useState(null);
  const [provider, setProvider] = useState("");
  const [plans, setPlans] = useState(null);
  const [plan, setPlan] = useState("");
  useEffect(() => {
    getJson(PROVIDERS).then((data) => {
      const lines = (data?.countries ?? []).map((item) => `${item.name}:${item.code}`);
      setCountries(["", ...lines].sort().map((line) => line.split(":")));
    });
  }, []);
  const query = (params) => `${PROVIDERS}?${new URLSearchParams(params).toString()}`;
  const pickCountry = (value) => {
    setCountry(value);
    setProvider("");
    setPlan("");
    setPlans(null);
    getJson(query({ country: value })).then((data) => setProviders(["", ...(data?.providers ?? [])].sort()));
  };
  const pickProvider = (value) => {
    setProvider(value);
    setPlan("");
    getJson(query({ country, provider: value })).then((data) => {
      const lines = (data?.plans ?? []).map((item) => `${item.name}:${item.value}`).sort();
      setPlans(lines.filter((line) => line !== "").map((line) => line.split(":")));
    });
  };
  const pickPlan = (value) => {
    setPlan(value);
    getJson(query({ country, provider, plan: value })).then((data) => {
      const connection = data?.connection ?? {};
      if (!connection.apn) return;
      const cdma = connection.apn === "CDMA";
      onPick({ username: connection.username ?? "", password: connection.password ?? "", phone: cdma ? "#777" : "*99#", apn: cdma ? "" : connection.apn });
    });
  };
  return (
    <div className="ifc-provider">
      <label>
        <span>Country:</span>
        <select value={country} onChange={(event) => pickCountry(event.target.value)}>
          {countries.map(([name, code = ""]) => <option key={`${name}:${code}`} value={code}>{name}</option>)}
        </select>
      </label>
      {providers ? (
        <label>
          <span>Provider:</span>
          <select value={provider} onChange={(event) => pickProvider(event.target.value)}>
            {providers.map((name) => <option key={name} value={name}>{name}</option>)}
          </select>
        </label>
      ) : null}
      {plans ? (
        <label>
          <span>Plan:</span>
          <select value={plan} onChange={(event) => pickPlan(event.target.value)}>
            <option value="" />
            {plans.map(([name, value]) => <option key={`${name}:${value}`} value={value}>{`${name} - ${value}`}</option>)}
          </select>
        </label>
      ) : null}
    </div>
  );
}

function PppEditor({ base, id, onClose, onSaved }) {
  const [data, setData] = useState(null);
  const [form, setForm] = useState(null);
  const [errors, setErrors] = useState([]);
  const [advanced, setAdvanced] = useState(false);
  const [pending, start] = useTransition();
  useEffect(() => {
    getJson(id === null ? `${base}/get_item` : `${base}/get_item/${id}`).then((result) => {
      setData(result);
      const ppp = result?.ppp ?? {};
      setForm({ ...ppp, type: ppp.type ?? "ppp", ports: ppp.ports ?? [] });
    });
  }, [base, id]);
  if (!form) return <Modal title="Point-to-Point" onClose={onClose}><Skeleton rows={6} /></Modal>;
  const set = (key, value) => setForm((current) => ({ ...current, [key]: value }));
  const type = form.type;
  const portOptions = (data?.ports ?? []).filter((port) => (type === "ppp" ? port.type === "serial" : port.type === "interface"));
  const perPort = (key, index) => (form[key] ?? [])[index] ?? "";
  const setPerPort = (key, index, value) => setForm((current) => {
    const list = [...(current[key] ?? [])];
    while (list.length <= index) list.push("");
    list[index] = value;
    return { ...current, [key]: list };
  });
  const save = () =>
    start(async () => {
      const url = id === null ? `${base}/set_item` : `${base}/set_item/${id}`;
      const response = await postJson(url, { ppp: form });
      if (response?.result === "saved") onSaved();
      else setErrors(response?.input_errors ?? [failure(response)]);
    });
  const text = (key) => <input value={form[key] ?? ""} onChange={(event) => set(key, event.target.value)} />;
  const check = (key, label) => (
    <label className="inline-switch"><Switch checked={Boolean(form[key])} label={label} onChange={(value) => set(key, value)} /> {label}</label>
  );
  return (
    <Modal
      title="PPPs configuration"
      wide
      onClose={onClose}
      footer={
        <>
          <label className="inline-switch"><Switch checked={advanced} label="Show advanced options" onChange={setAdvanced} /> Show advanced options</label>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="button" className="btn primary" disabled={pending} onClick={save}>{pending ? <LoaderCircle size={15} className="spin" /> : null} Save</button>
        </>
      }
    >
      <ErrorList errors={errors} />
      <div className="dialog-form">
        <Row label="Link Type">
          <select value={type} onChange={(event) => set("type", event.target.value)}>
            {PPP_TYPES.map(([key, label]) => <option key={key} value={key}>{label}</option>)}
          </select>
        </Row>
        <Row label="Link interface(s)" help="Select at least two interfaces for Multilink (MLPPP) connections.">
          <MultiSelect value={form.ports.join(",")} options={portOptions.map((port) => ({ key: port.value, label: port.label }))} onChange={(next) => set("ports", next ? next.split(",") : [])} />
        </Row>
        <Row label="Description" help='You may enter a description here for your reference. Description will appear in the "Interfaces Assign" select lists.'>{text("descr")}</Row>
        {type === "ppp" ? (
          <Row label="Service Provider" help="Select to fill in data for your service provider.">
            <ServiceProvider onPick={(values) => setForm((current) => ({ ...current, ...values }))} />
          </Row>
        ) : null}
        <Row label="Username">{text("username")}</Row>
        <Row label="Password"><input type="password" autoComplete="new-password" value={form.password ?? ""} onChange={(event) => set("password", event.target.value)} /></Row>
        {type === "ppp" ? (
          <>
            <Row label="Phone Number" help="Note: Typically *99# for GSM networks and #777 for CDMA networks">{text("phone")}</Row>
            <Row label="Access Point Name (APN)">{text("apn")}</Row>
          </>
        ) : null}
        {type === "pppoe" ? (
          <>
            <Row label="Service name" help="This field can usually be left empty unless specified by the provider.">{text("provider")}</Row>
            <Row label="Host-Uniq" help="This field can usually be left empty unless specified by the provider.">{text("hostuniq")}</Row>
          </>
        ) : null}
        {type === "pptp" || type === "l2tp" || type === "ppp"
          ? form.ports.map((port, index) => (
              <div key={port}>
                <Row label={`Local IP (${port})`}>
                  <div className="with-button">
                    <input value={perPort("localip", index)} onChange={(event) => setPerPort("localip", index, event.target.value)} />
                    {type !== "ppp" ? (
                      <select value={perPort("subnet", index)} onChange={(event) => setPerPort("subnet", index, event.target.value)}>
                        {Array.from({ length: 31 }, (_, bits) => 31 - bits).map((bits) => <option key={bits} value={String(bits)}>{bits}</option>)}
                      </select>
                    ) : null}
                  </div>
                </Row>
                <Row label={`Gateway (${port})`}>
                  <input value={perPort("gateway", index)} onChange={(event) => setPerPort("gateway", index, event.target.value)} />
                </Row>
              </div>
            ))
          : null}
        {advanced ? (
          <>
            <h3 className="dialog-header">Advanced Options</h3>
            {type === "ppp" ? (
              <>
                <Row label="APN number (optional)" help="Note: Defaults to 1 if you set APN above. Ignored if you set no APN above.">{text("apnum")}</Row>
                <Row label="SIM PIN">{text("simpin")}</Row>
                <Row label="SIM PIN wait" help="Note: Time to wait for SIM to discover network after PIN is sent to SIM (seconds).">{text("pin-wait")}</Row>
                <Row label="Init String" help='Note: Enter the modem initialization string here. Do NOT include the "AT" string at the beginning of the command.'>{text("initstr")}</Row>
                <Row label="Connection Timeout" help="Note: Enter timeout in seconds for connection to be established (sec.) Default is 45 sec.">{text("connect-timeout")}</Row>
                <Row label="Uptime Logging" help="This option causes cumulative uptime to be recorded and displayed on the Status Interfaces page.">{check("uptime", "Enable persistent logging of connection uptime.")}</Row>
              </>
            ) : null}
            <Row label="Dial On Demand" help="This option causes the interface to operate in dial-on-demand mode. Do NOT enable if you want your link to be always up.">{check("ondemand", "Enable Dial-on-Demand mode")}</Row>
            <Row label="Idle Timeout" help="(seconds) Default is 0, which disables the timeout feature.">{text("idletimeout")}</Row>
            <Row label="Compression">{check("vjcomp", "Disable vjcomp(compression) (auto-negotiated by default).")}</Row>
            <Row label="TCPmssFix">{check("tcpmssfix", "Disable tcpmssfix (enabled by default).")}</Row>
            <Row label="ShortSeq">{check("shortseq", "Disable shortseq (auto-negotiated by default).")}</Row>
            <Row label="ACFComp">{check("acfcomp", "Disable acfcomp (compression) (auto-negotiated by default).")}</Row>
            <Row label="ProtoComp">{check("protocomp", "Disable protocomp (compression) (auto-negotiated by default).")}</Row>
            {form.ports.map((port, index) => (
              <Row key={port} label={`Link Parameters (${port})`}>
                {["bandwidth", "mtu", "mru", "mrru"].map((key) => (
                  <label key={key} style={{ display: "flex", gap: 8, alignItems: "center", marginBottom: 4 }}>
                    <span style={{ width: 90 }}>{key === "bandwidth" ? "Bandwidth" : key.toUpperCase()}</span>
                    <input value={perPort(key, index)} onChange={(event) => setPerPort(key, index, event.target.value)} />
                  </label>
                ))}
              </Row>
            ))}
          </>
        ) : null}
      </div>
    </Modal>
  );
}

export function Ppps() {
  return (
    <LegacyList
      base="/api/interfaces/ppp_settings"
      title="Point-to-Point"
      noun="Point-to-Point"
      confirmText="Do you really want to delete this PPP interface?"
      columns={[["if", "Interface"], ["ports", "Interface(s)/Port(s)"], ["descr", "Description"]]}
      Editor={PppEditor}
      editPath="/interfaces_ppps_edit.php"
      listPath="/interfaces_ppps.php"
    />
  );
}

function WirelessEditor({ base, id, onClose, onSaved }) {
  const [data, setData] = useState(null);
  const [form, setForm] = useState(null);
  const [errors, setErrors] = useState([]);
  const [pending, start] = useTransition();
  useEffect(() => {
    getJson(id === null ? `${base}/get_item` : `${base}/get_item/${id}`).then((result) => {
      setData(result);
      setForm(result?.clone ?? { if: "", mode: "bss", descr: "" });
    });
  }, [base, id]);
  if (!form) return <Modal title="Wireless clone configuration" onClose={onClose}><Skeleton rows={3} /></Modal>;
  return (
    <Modal
      title="Wireless clone configuration"
      onClose={onClose}
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button
            type="button"
            className="btn primary"
            disabled={pending}
            onClick={() => start(async () => {
              const response = await postJson(id === null ? `${base}/set_item` : `${base}/set_item/${id}`, { clone: form });
              if (response?.result === "saved") onSaved();
              else setErrors(response?.input_errors ?? [failure(response)]);
            })}
          >
            Save
          </button>
        </>
      }
    >
      <ErrorList errors={errors} />
      <div className="dialog-form">
        <Row label="Parent interface">
          <select value={form.if ?? ""} onChange={(event) => setForm({ ...form, if: event.target.value })}>
            {/* An optionless selectpicker reads "Nothing selected"; it adds no value to the form. */}
            {(data?.parents ?? []).length ? null : <option value="" disabled>Nothing selected</option>}
            {(data?.parents ?? []).map((name) => <option key={name} value={name}>{name}</option>)}
          </select>
        </Row>
        <Row label="Description" help="You may enter a description here for your reference (not parsed).">
          <input value={form.descr ?? ""} onChange={(event) => setForm({ ...form, descr: event.target.value })} />
        </Row>
      </div>
    </Modal>
  );
}

export function Wireless() {
  return (
    <LegacyList
      base="/api/interfaces/wireless_settings"
      title="Wireless"
      noun="Wireless"
      confirmText="Do you really want to delete this wireless clone?"
      columns={[["cloneif", "Interface"], ["mode", "Mode"], ["descr", "Description"]]}
      Editor={WirelessEditor}
      editPath="/interfaces_wireless_edit.php"
      listPath="/ui/interfaces/wireless"
    />
  );
}

export function TapNotIn267() {
  return (
    <section className="panel">
      <header className="panel-head"><h2>Page not found</h2></header>
      <p>
        OPNsense 26.7 has no TAP device page: <code>/ui/interfaces/tap</code> answers "Page not found" on the reference GUI, and its menu lists no TAP entry.
        The entry here comes from the newer core menu this UI is generated from.
      </p>
    </section>
  );
}
