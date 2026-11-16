// System: Firmware (firmware.volt): Status, Settings, Changelog, Updates,
// Plugins and Packages, one tab per menu URL, all from /api/core/firmware/*.
import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import {
  BookOpen, Check, Copy, Info, LoaderCircle, Lock, LockOpen, Plus, Recycle, RefreshCw, Save, Scale, ShieldCheck, Trash2, X,
} from "lucide-react";
import { Modal, Switch, useToast } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";
import { useApi, useConfirm } from "./common.jsx";

/**
 * The firmware backend runner (backend() and trackStatus() in the volt). The volt is one page,
 * here its tabs are separate menu pages that remount on every switch, so the job being followed
 * lives outside them: it keeps polling across tab switches and stops when the firmware pages
 * are left, as a PHP page unload would.
 */
const runner = { log: null, running: false, onDone: null };
let runnerSnapshot = { log: null, running: false };
const runnerListeners = new Set();
function setRunner(patch) {
  Object.assign(runner, patch);
  runnerSnapshot = { log: runner.log, running: runner.running };
  for (const listener of runnerListeners) listener();
}
const subscribeRunner = (listener) => {
  runnerListeners.add(listener);
  return () => runnerListeners.delete(listener);
};
const onFirmwarePage = () => window.location.hash.startsWith("#/ui/core/firmware");
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// trackStatus(): poll every 500 ms until "done" (or "reboot"), a failed poll retries after 1 s.
async function follow(action) {
  setRunner({ running: true });
  let status = "";
  while (onFirmwarePage()) {
    const data = await getJson(`/api/core/firmware/upgradestatus?v=${Date.now()}`).catch(() => null);
    if (!data) {
      await wait(1000);
      continue;
    }
    if (data.log) setRunner({ log: data.log });
    status = data.status;
    if (status === "done" || status === "reboot") break;
    await wait(500);
  }
  if (!onFirmwarePage()) return setRunner({ running: false, log: null });
  setRunner({ running: false });
  return runner.onDone?.(action, status);
}

// backend(type): show the Updates tab with the log, post the action, follow it from 500 ms on.
async function runAction(path) {
  setRunner({ log: "" });
  if (!window.location.hash.endsWith("!updates")) window.location.hash = "#/ui/core/firmware!updates";
  const response = await postJson(`/api/core/firmware/${path}`, {});
  if (response?.status !== "ok" && !response?.msg_uuid) {
    setRunner({ log: `The ${path} action was not started.` });
    return;
  }
  await wait(500);
  await follow(path);
}

/** Reattach to a job already running: post the action, then follow it whatever it answers. */
async function attachAction(path) {
  if (runner.running) return;
  setRunner({ log: "" });
  await postJson(`/api/core/firmware/${path}`, {}).catch(() => null);
  await wait(500);
  await follow(path);
}

function useBackend(onDone) {
  const state = useSyncExternalStore(subscribeRunner, () => runnerSnapshot);
  useEffect(() => {
    runner.onDone = onDone;
  });
  return { log: state.log, running: state.running, run: runAction, follow, attach: attachAction };
}

/** Drop active content from configd's changelog HTML before it is rendered. */
function cleanHtml(html) {
  const doc = new DOMParser().parseFromString(String(html ?? ""), "text/html");
  doc.querySelectorAll("script,style,iframe,object,embed,link,meta,form").forEach((node) => node.remove());
  doc.querySelectorAll("*").forEach((node) => {
    for (const attr of [...node.attributes]) {
      if (/^on/i.test(attr.name) || (/^(href|src)$/i.test(attr.name) && /^\s*javascript:/i.test(attr.value))) node.removeAttribute(attr.name);
    }
  });
  return doc.body.innerHTML;
}

function Pre({ text }) {
  return <pre className="system-pre">{text}</pre>;
}

/**
 * firmware.volt is one page whose tabs are the menu entries: on load it calls
 * packagesInfo(true) (info, then upgradestatus), running, and fillOptions()
 * (get_options, then get), whichever tab the hash selects.
 */
export function Firmware({ tab }) {
  const stamp = useMemo(() => Date.now(), []);
  const info = useApi("/api/core/firmware/info");
  const options = useApi("/api/core/firmware/get_options");
  // Each second call goes out when the first has answered, as the volt chains them.
  // One runner for the page, as the volt's backend(): every action shows the Updates tab.
  // A finished check does updateStatus(): the package list there, or the "Firmware status"
  // dialog; any other action reloads the package information.
  const [updateData, setUpdateData] = useState({});
  const [statusResult, setStatusResult] = useState(null);
  const backend = useBackend(async (action) => {
    if (action === "check") {
      const data = await getJson("/api/core/firmware/status").catch(() => null);
      if (data?.status === "update" || data?.status === "upgrade") {
        setUpdateData(data);
        return;
      }
      if (data) setStatusResult(data);
    } else {
      setUpdateData({});
    }
    info.reload();
  });
  const shared = {
    info,
    running: useApi("/api/core/firmware/running"),
    options,
    config: useApi(options.data || options.error ? "/api/core/firmware/get" : null),
    upgrade: useApi(info.data || info.error ? `/api/core/firmware/upgradestatus?v=${stamp}` : null),
    backend,
    runCheck: () => backend.run("check"),
    updateData,
    setUpdateData,
  };
  // "if action is already running reattach now": backend('audit') shows the Updates tab.
  const busy = shared.running.data?.status === "busy";
  useEffect(() => {
    if (busy && tab !== "updates") window.location.hash = "#/ui/core/firmware!updates";
  }, [busy, tab]);
  const pages = {
    settings: <FirmwareSettings {...shared} />,
    changelog: <FirmwareChangelog {...shared} />,
    updates: <FirmwareUpdates {...shared} />,
    plugins: <FirmwarePackages kind="plugin" {...shared} />,
    packages: <FirmwarePackages kind="package" {...shared} />,
  };
  return (
    <>
      {pages[tab] ?? <FirmwareStatus {...shared} />}
      {statusResult ? (
        <Modal title="Firmware status" onClose={() => setStatusResult(null)} footer={<><div className="grow" /><button type="button" className="btn" onClick={() => setStatusResult(null)}>Close</button></>}>
          <div className={statusResult.status === "error" ? "notice bad" : "notice ok"}><p>{statusResult.status_msg}</p></div>
        </Modal>
      ) : null}
    </>
  );
}

function FirmwareStatus({ info, running, backend, runCheck }) {
  const [menu, setMenu] = useState(null);
  const [plain, setPlain] = useState(null);
  const product = info.data?.product ?? {};
  const license = product.product_license && typeof product.product_license === "object" ? product.product_license : {};
  const plugins = Array.isArray(info.data?.plugin) ? info.data.plugin : [];
  const missing = plugins.some((row) => row.installed === "0" && row.configured === "1");
  const misconfigured = plugins.some((row) => row.installed === "1" && row.configured === "0");
  const rows = [
    ["Type", product.product_id],
    ["Version", product.product_version],
    ["Architecture", product.product_arch],
    ["Commit", product.product_hash],
    ["Mirror", product.product_mirror],
    ["Repositories", product.product_repos],
    ["Updated on", product.product_time],
    ["Checked on", product.product_check ? product.product_check.last_check : "N/A"],
  ];
  for (const [key, value] of Object.entries(license)) rows.push([key === "valid_to" ? "Licensed until" : key, value]);

  async function showUpgradeLog() {
    const data = await postJson("/api/core/firmware/log/0", {});
    setPlain({ title: "Upgrade", text: data?.log ?? "" });
  }
  const busy = backend.running || running.data?.status === "busy";
  // Dashboard link (#checkupdate): once `running` says idle, wait 2s as the volt
  // does, ask again, then run the check unless the backend became busy.
  const idle = Boolean(running.data) && running.data.status !== "busy";
  useEffect(() => {
    if (!idle || !window.location.hash.endsWith("!checkupdate")) return undefined;
    const timer = setTimeout(async () => {
      const state = await getJson("/api/core/firmware/running").catch(() => null);
      if (state?.status !== "busy") runCheck();
    }, 2000);
    return () => clearTimeout(timer);
  }, [idle]);
  const pick = (action) => {
    setMenu(null);
    backend.run(action);
  };
  return (
    <section className="panel">
      <header className="panel-head">
        <h2>Status</h2>
        {info.loading ? <LoaderCircle size={15} className="spin" /> : null}
        <div className="grow" />
      </header>
      <dl className="system-kv">
        {rows.map(([label, value]) => (
          <div key={label} style={{ display: "contents" }}>
            <dt>{label}</dt>
            <dd className="mono">{value ?? ""}</dd>
          </div>
        ))}
      </dl>
      <div className="system-actions">
        <button type="button" className="btn primary" disabled={busy} onClick={runCheck}>
          {busy ? <LoaderCircle size={15} className="spin" /> : <RefreshCw size={15} />} Check for updates
        </button>
        {info.data ? (
          <div className="system-picker">
            <button type="button" className="btn" onClick={() => setMenu(menu === "audit" ? null : "audit")}>
              <ShieldCheck size={15} /> Run an audit
            </button>
            {menu === "audit" ? (
              <div className="system-picker-menu" style={{ left: 0, right: "auto" }}>
                <button type="button" className="btn small" onClick={() => pick("cleanup")}>Cleanup</button>
                <button type="button" className="btn small" onClick={() => pick("connection")}>Connectivity</button>
                <button type="button" className="btn small" onClick={() => pick("health")}>Health</button>
                <button type="button" className="btn small" onClick={() => pick("audit")}>Security</button>
                {product.product_log ? <button type="button" className="btn small" onClick={() => { setMenu(null); showUpgradeLog(); }}>Upgrade</button> : null}
              </div>
            ) : null}
          </div>
        ) : null}
        {missing || misconfigured ? (
          <div className="system-picker">
            <button type="button" className="btn" onClick={() => setMenu(menu === "plugins" ? null : "plugins")}>Resolve plugin conflicts</button>
            {menu === "plugins" ? (
              <div className="system-picker-menu" style={{ left: 0, right: "auto" }}>
                <a className="btn small" href="#/ui/core/firmware!plugins">View and edit local conflicts</a>
                {missing ? <button type="button" className="btn small" onClick={() => pick("syncPlugins")}>Run the automatic resolver</button> : null}
                <button type="button" className="btn small" onClick={() => pick("resyncPlugins")}>Reset all local conflicts</button>
              </div>
            ) : null}
          </div>
        ) : null}
      </div>
      {plain ? (
        <Modal title={plain.title} onClose={() => setPlain(null)} wide>
          <Pre text={plain.text || "No previous action log found."} />
        </Modal>
      ) : null}
    </section>
  );
}

function FirmwareSettings({ options, config }) {
  const toast = useToast();
  const [values, setValues] = useState(null);
  const [advanced, setAdvanced] = useState(false);
  const [help, setHelp] = useState(false);
  const [custom, setCustom] = useState({ mirror: false, flavour: false });
  const [errors, setErrors] = useState([]);
  const [saving, setSaving] = useState(false);
  const stored = config.data?.firmware;
  useEffect(() => {
    if (!stored || !options.data) return;
    const next = {
      mirror: stored.mirror ?? "", flavour: stored.flavour ?? "", type: stored.type ?? "", subscription: stored.subscription ?? "",
      reboot: stored.reboot ?? "0", aux: stored.aux ?? "0",
    };
    setValues(next);
    setCustom({ mirror: !(next.mirror in (options.data.mirrors ?? {})), flavour: !(next.flavour in (options.data.flavours ?? {})) });
  }, [stored, options.data]);
  if (!values || !options.data) return <section className="panel"><p className="faint">Loading…</p></section>;
  const opts = options.data;
  const set = (key) => (value) => setValues((now) => ({ ...now, [key]: value }));
  const subscription = (opts.mirrors_has_subscription ?? []).includes(values.mirror) || custom.mirror;

  async function save() {
    setSaving(true);
    const response = await postJson("/api/core/firmware/set", { firmware: values });
    setSaving(false);
    if (response?.status === "ok") {
      setErrors([]);
      toast("Firmware settings saved.");
      config.reload();
    } else {
      setErrors(Array.isArray(response?.status_msg) ? response.status_msg : [response?.status_msg || "Save failed."]);
    }
  }
  const select = (key, list, withCustom) => (
    <>
      <select
        value={custom[key] ? "__custom" : values[key]}
        onChange={(event) => {
          if (event.target.value === "__custom") setCustom((now) => ({ ...now, [key]: true }));
          else {
            setCustom((now) => ({ ...now, [key]: false }));
            set(key)(event.target.value);
          }
        }}
      >
        {/* firmware.volt puts "(custom)" right after the first entry. */}
        {Object.entries(list ?? {}).flatMap(([value, label], index) => [
          <option key={value} value={value}>{label}</option>,
          withCustom && index === 0 ? <option key="__custom" value="__custom">(custom)</option> : null,
        ])}
      </select>
      {custom[key] ? <input type="text" value={values[key]} onChange={(event) => set(key)(event.target.value)} style={{ marginTop: 6 }} /> : null}
    </>
  );
  const row = (label, control, text, adv) =>
    adv && !advanced ? null : (
      <div className="system-row" key={label}>
        <label>{label}</label>
        <div>
          {control}
          {help && text ? <div className="help">{text}</div> : null}
        </div>
      </div>
    );
  return (
    <section className="panel system-form">
      <header className="panel-head">
        <label className="inline-switch"><Switch checked={advanced} onChange={setAdvanced} label="advanced mode" /> advanced mode</label>
        <div className="grow" />
        <label className="inline-switch"><Switch checked={help} onChange={setHelp} label="full help" /> full help</label>
      </header>
      {row("Mirror", select("mirror", opts.mirrors, true), "Select an alternate firmware mirror.")}
      {row("Flavour", select("flavour", opts.flavours, true), "Select an alternate firmware flavour.", true)}
      {row("Type", (
        <select value={values.type} onChange={(event) => set("type")(event.target.value)}>
          {Object.entries(opts.families ?? {}).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select>
      ), "Select the release type.")}
      {subscription ? row("Subscription", <input type="text" value={values.subscription} onChange={(event) => set("subscription")(event.target.value)} />, "Provide subscription key.") : null}
      {row("Reboot", <label className="system-check"><input type="checkbox" checked={values.reboot === "1"} onChange={(event) => set("reboot")(event.target.checked ? "1" : "0")} /> Always reboot after a successful update</label>, null, true)}
      {row("Repository", <label className="system-check"><input type="checkbox" checked={values.aux === "1"} onChange={(event) => set("aux")(event.target.checked ? "1" : "0")} /> Activate the auxiliary packages repository</label>, null, true)}
      {row("Usage", <span>In order to apply these settings a firmware update must be performed after save, which can include a reboot of the system.</span>)}
      {errors.length ? <div className="notice bad">{errors.map((error) => <p key={error}>{error}</p>)}</div> : null}
      <div className="system-actions">
        <button type="button" className="btn primary" onClick={save} disabled={saving}>{saving ? <LoaderCircle size={15} className="spin" /> : <Save size={15} />} Save</button>
        <button type="button" className="btn" onClick={() => config.reload()}><X size={15} /> Cancel</button>
      </div>
    </section>
  );
}

function FirmwareChangelog({ info }) {
  const [full, setFull] = useState(false);
  const [view, setView] = useState(null);
  const list = Array.isArray(info.data?.changelog) ? info.data.changelog : [];
  const installed = String(info.data?.product_version ?? "").replace(/[p_-].*/, "");
  const shown = full ? list : list.slice(0, 15);
  async function open(version) {
    const data = await postJson(`/api/core/firmware/changelog/${version}`, {});
    setView({ version, html: data?.html ?? "", date: data?.date ?? "" });
  }
  return (
    <section className="panel">
      <div className="table-wrap">
        <table>
          <thead><tr><th>Version</th><th>Date</th><th className="actions" /></tr></thead>
          <tbody>
            {shown.map((row) => {
              const mine = row.version === installed;
              return (
                <tr key={row.version}>
                  <td>{mine ? <b>{row.version} (installed)</b> : row.version}</td>
                  <td>{mine ? <b>{row.date}</b> : row.date}</td>
                  <td className="actions"><button type="button" className="icon" title="View" aria-label={`View ${row.version}`} onClick={() => open(row.version)}><BookOpen size={14} /></button></td>
                </tr>
              );
            })}
            {!list.length ? <tr><td colSpan={3} className="empty">{info.loading ? "Loading…" : "Check for updates to view changelog history."}</td></tr> : null}
            {list.length > 15 && !full ? <tr><td colSpan={3}><button type="button" className="btn small" onClick={() => setFull(true)}>Click to view full changelog history.</button></td></tr> : null}
          </tbody>
        </table>
      </div>
      {view ? (
        <Modal title={view.version} onClose={() => setView(null)} wide>
          {/* configd returns the changelog as HTML from the release notes; scripts and handlers are stripped. */}
          <div className="system-changelog" dangerouslySetInnerHTML={{ __html: cleanHtml(view.html) }} />
        </Modal>
      ) : null}
    </section>
  );
}

function FirmwareUpdates({ upgrade, running, backend, updateData: data, setUpdateData: setData }) {
  // Only a finished check fetches `status` (updateStatus()); on load the tab
  // shows the last action log, as packagesInfo(true) does.
  const attached = useRef(false);
  useEffect(() => {
    if (running.data?.status !== "busy" || attached.current) return;
    attached.current = true;
    backend.attach("audit");
  }, [running.data]);
  const [ask, dialog] = useConfirm();
  const list = Object.values((data.status === "upgrade" ? data.all_sets : data.all_packages) ?? {});
  const hasList = (data.status === "update" || data.status === "upgrade") && list.length > 0;
  async function start(major) {
    const reboot = data.status_reboot === "1";
    if (reboot && !(await ask("The firewall will reboot directly after this firmware update.", { title: "Update", yes: "OK", no: "Cancel", danger: false }))) return;
    backend.run(major ? "upgrade" : "update");
  }
  const log = backend.log ?? upgrade.data?.log ?? "";
  return (
    <section className="panel">
      {hasList && backend.log == null ? (
        <div className="table-wrap">
          <table>
            <thead><tr><th>Package name</th><th>Current version</th><th>New version</th><th>Required action</th><th>Repository</th></tr></thead>
            <tbody>
              {list.map((row) => (
                <tr key={row.name}>
                  <td>{row.name}</td><td>{row.old}</td><td>{row.new}</td><td>{row.reason}</td><td>{row.repository}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <div className="system-actions">
            {data.status === "update" ? <button type="button" className="btn primary" onClick={() => start(false)}><Check size={15} /> Update</button> : null}
            {data.status === "upgrade" ? <button type="button" className="btn primary" onClick={() => start(true)}><Check size={15} /> Upgrade</button> : null}
            <button type="button" className="btn" onClick={() => setData({})}><X size={15} /> Cancel</button>
            <strong>{data.status_msg}</strong>
          </div>
        </div>
      ) : (
        <>
          {data.status_msg ? <p className="faint" style={{ padding: "12px 16px 0" }}>{data.status_msg}</p> : null}
          <Pre text={log || "No previous action log found."} />
          <p className="faint small" style={{ padding: "0 16px 12px" }}>
            Output shown here for diagnostic purposes. There is no general need for manual system intervention.{" "}
            <button type="button" className="btn small" onClick={() => navigator.clipboard?.writeText(log)}><Copy size={12} /> Click here to copy to clipboard.</button>
          </p>
        </>
      )}
      {dialog}
    </section>
  );
}

function FirmwarePackages({ kind, info, backend }) {
  const [ask, dialog] = useConfirm();
  const [query, setQuery] = useState("");
  const [community, setCommunity] = useState(false);
  const [text, setText] = useState(null);
  const rows = useMemo(() => {
    const list = Array.isArray(info.data?.[kind]) ? info.data[kind] : [];
    return kind === "package" ? list.filter((row) => row.installed === "1") : list;
  }, [info.data, kind]);
  const needle = query.trim().toLowerCase();
  const visible = rows.filter((row) => {
    if (needle && !String(row.name).toLowerCase().includes(needle)) return false;
    if (kind === "plugin" && !community && !needle) return ["1", "2"].includes(String(row.tier)) || row.installed === "1" || row.configured === "1";
    return true;
  });
  async function details(action, name) {
    const data = await postJson(`/api/core/firmware/${action}/${name}`, {});
    setText({ title: name, text: data?.[action] ?? "" });
  }
  async function act(action, row) {
    if (action === "remove" && !(await ask(<p>Do you really want to remove this plugin? <strong>{row.name}</strong></p>, { title: "Confirm removal" }))) return;
    if (action === "install" && !["OPNsense", "SunnyValley"].includes(row.repository) &&
      !(await ask("This software package is provided by an external vendor, for more information contact the author", { title: "Third party software", yes: "Install", no: "Cancel", danger: false }))) return;
    if (action === "reinstall" && !(await ask(<p>Reinstall <strong>{row.name}</strong>?</p>, { title: "Reinstall", danger: false }))) return;
    backend.run(`${action}/${row.name}`);
  }
  const status = (row) => {
    if (row.installed === "1" && row.configured === "0") return " (misconfigured)";
    if (row.installed === "0" && row.configured === "1") return " (missing)";
    if (row.installed === "1") return row.provided === "0" ? " (orphaned)" : " (installed)";
    return "";
  };
  return (
    <section className="panel">
      <div className="table-wrap">
        <table>
          <thead>
            <tr>
              <th><input type="text" value={query} placeholder="Name" aria-label="Filter by name" onChange={(event) => setQuery(event.target.value)} /></th>
              <th>Version</th><th>Size</th>
              {kind === "plugin" ? <th>Tier</th> : null}
              <th>Repository</th>
              {kind === "package" ? <th>License</th> : null}
              <th>Comment</th><th className="actions" />
            </tr>
          </thead>
          <tbody>
            {visible.map((row) => {
              const strong = kind === "plugin" && row.installed === "1";
              const missing = kind === "plugin" && row.installed === "0" && row.configured === "1";
              const cell = (value) => (missing ? <b className="system-missing">{value}</b> : strong || (kind === "plugin" && row.configured === "1") ? <b>{value}</b> : value);
              return (
                <tr key={row.name}>
                  <td>{cell(kind === "plugin" ? `${row.name}${status(row)}` : row.name)}</td>
                  <td>{cell(row.version)}</td>
                  <td>{cell(row.flatsize)}</td>
                  {kind === "plugin" ? <td>{cell(row.tier)}</td> : null}
                  <td>{cell(row.repository)}</td>
                  {kind === "package" ? <td>{row.license}</td> : null}
                  <td>{cell(row.comment)}</td>
                  <td className="actions">
                    {kind === "package" ? (
                      <>
                        <button type="button" className="icon" title="License" aria-label={`License of ${row.name}`} onClick={() => details("license", row.name)}><Scale size={14} /></button>
                        <button type="button" className="icon" title="Reinstall" aria-label={`Reinstall ${row.name}`} disabled={backend.running} onClick={() => act("reinstall", row)}><Recycle size={14} /></button>
                        {row.locked === "1"
                          ? <button type="button" className="icon" title="Unlock" aria-label={`Unlock ${row.name}`} disabled={backend.running} onClick={() => backend.run(`unlock/${row.name}`)}><Lock size={14} /></button>
                          : <button type="button" className="icon" title="Lock" aria-label={`Lock ${row.name}`} disabled={backend.running} onClick={() => backend.run(`lock/${row.name}`)}><LockOpen size={14} /></button>}
                      </>
                    ) : (
                      <>
                        <button type="button" className="icon" title="Info" aria-label={`Info on ${row.name}`} onClick={() => details("details", row.name)}><Info size={14} /></button>
                        {row.installed === "1"
                          ? <button type="button" className="icon danger" title="Remove" aria-label={`Remove ${row.name}`} disabled={backend.running} onClick={() => act("remove", row)}><Trash2 size={14} /></button>
                          : <button type="button" className="icon" title="Install" aria-label={`Install ${row.name}`} disabled={backend.running} onClick={() => act("install", row)}><Plus size={14} /></button>}
                      </>
                    )}
                  </td>
                </tr>
              );
            })}
            {!rows.length ? (
              <tr><td colSpan={7} className="empty">{info.loading ? "Loading…" : kind === "plugin" ? "Check for updates to view available plugins." : "No packages were found on your system. Please call for help."}</td></tr>
            ) : null}
            {kind === "plugin" && rows.some((row) => row.provided === "1") && !community ? (
              <tr><td colSpan={7}><button type="button" className="btn small" onClick={() => setCommunity(true)}>Click to view the community plugins.</button></td></tr>
            ) : null}
          </tbody>
        </table>
      </div>
      {backend.log != null ? <Pre text={backend.log || "Waiting…"} /> : null}
      {text ? <Modal title={text.title} onClose={() => setText(null)} wide><Pre text={text.text || "No information available."} /></Modal> : null}
      {dialog}
    </section>
  );
}
