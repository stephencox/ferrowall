// System: Configuration: Backups (diag_backup.php): the local backup count,
// download (RRD data, encryption), restore (areas, reboot, console, history,
// decryption) and one section per installed backup provider.
import { useEffect, useState } from "react";
import { CloudDownload, LoaderCircle, Save, Upload } from "lucide-react";
import { postJson, session } from "../../lib/api.js";
import { useApi, useConfirm } from "./common.jsx";

function Messages({ result }) {
  if (!result) return null;
  const errors = result.input_errors ?? [];
  return (
    <>
      {result.savemsg ? <div className="notice" role="status" style={{ background: "var(--ok-soft)" }}><p>{result.savemsg}</p></div> : null}
      {errors.length ? (
        <div className="notice bad" role="alert">
          <div>
            <p>The following input errors were detected:</p>
            <ul>{errors.map((error) => <li key={error}>{error}</li>)}</ul>
          </div>
        </div>
      ) : null}
    </>
  );
}

function Check({ id, checked, onChange, children }) {
  return (
    <label className="system-check" htmlFor={id}>
      <input id={id} type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} />
      {children}
    </label>
  );
}

/** One provider's getConfigurationFields() as the page renders them. */
function Provider({ id, provider, onResult }) {
  const [values, setValues] = useState(() => Object.fromEntries((provider.fields ?? []).map((field) => [field.name, field.value ?? ""])));
  const [shown, setShown] = useState({});
  const [busy, setBusy] = useState(false);
  const set = (name, value) => setValues((now) => ({ ...now, [name]: value }));
  async function setup() {
    setBusy(true);
    onResult(await postJson(`/api/core/backup/legacy_setup/${id}`, values));
    setBusy(false);
  }
  return (
    <section className="panel">
      <header className="panel-head"><h2>{provider.name}</h2></header>
      {(provider.fields ?? []).map((field) => (
        <div className="system-row" key={field.name}>
          <label htmlFor={`${id}_${field.name}`}>{field.label}</label>
          <div>
            {field.type === "checkbox" ? (
              <input id={`${id}_${field.name}`} type="checkbox" checked={!!values[field.name] && values[field.name] !== "0"} onChange={(event) => set(field.name, event.target.checked ? "on" : "")} />
            ) : field.type === "file" ? (
              <input id={`${id}_${field.name}`} type="file" onChange={async (event) => set(field.name, event.target.files?.[0] ? await event.target.files[0].text() : null)} />
            ) : field.type === "textarea" || (field.type === "passwordarea" && shown[field.name]) ? (
              <textarea id={`${id}_${field.name}`} rows={10} value={values[field.name] ?? ""} onChange={(event) => set(field.name, event.target.value)} />
            ) : field.type === "passwordarea" ? (
              <button type="button" className="btn" onClick={() => setShown((now) => ({ ...now, [field.name]: true }))}>Click to edit</button>
            ) : (
              <input id={`${id}_${field.name}`} type={field.type === "password" ? "password" : "text"} autoComplete="new-password" value={values[field.name] ?? ""} onChange={(event) => set(field.name, event.target.value)} />
            )}
            {field.help ? <div className="help">{String(field.help).replace(/<[^>]*>/g, "")}</div> : null}
          </div>
        </div>
      ))}
      <div className="system-actions">
        <button type="button" className="btn primary" disabled={busy} onClick={setup}>
          {busy ? <LoaderCircle size={15} className="spin" /> : null} Setup/Test {provider.name}
        </button>
      </div>
    </section>
  );
}

export function Backups() {
  const state = useApi("/api/core/backup/legacy_get");
  const data = state.data;
  const [ask, dialog] = useConfirm();
  const [result, setResult] = useState(null);
  const [count, setCount] = useState("");
  const [download, setDownload] = useState({ donotbackuprrd: true, encrypt: false, encrypt_password: "", encrypt_passconf: "" });
  const [restore, setRestore] = useState({ restorearea: [], rebootafterrestore: true, keepconsole: true, flush_history: true, decrypt: false, decrypt_password: "" });
  const [file, setFile] = useState(null);
  const [warned, setWarned] = useState(false);
  const [busy, setBusy] = useState("");
  useEffect(() => {
    if (!data) return;
    setCount(data.backupcount ?? "");
    setRestore((now) => ({ ...now, rebootafterrestore: !!data.rebootafterrestore, keepconsole: !!data.keepconsole, flush_history: !!data.flush_history, decrypt: !!data.decrypt }));
  }, [data]);

  async function saveCount() {
    setBusy("save");
    setResult(await postJson("/api/core/backup/legacy_save", { backupcount: count }));
    setBusy("");
    state.reload();
  }

  async function startDownload() {
    setBusy("download");
    const headers = new Headers({ "content-type": "application/json" });
    if (session.token()) headers.set("authorization", `Bearer ${session.token()}`);
    const response = await fetch("/api/core/backup/legacy_download", { method: "POST", headers, body: JSON.stringify(download) });
    setBusy("");
    if ((response.headers.get("content-type") ?? "").includes("json")) {
      setResult(await response.json());
      return;
    }
    const name = /filename=([^;]+)/.exec(response.headers.get("content-disposition") ?? "")?.[1] ?? "config.xml";
    const url = URL.createObjectURL(await response.blob());
    const link = document.createElement("a");
    link.href = url;
    link.download = name;
    document.body.append(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
    setResult(null);
  }

  async function changeAreas(event) {
    const picked = [...event.target.selectedOptions].map((option) => option.value);
    if (!picked.length) {
      setWarned(false);
      setRestore((now) => ({ ...now, restorearea: [], flush_history: true }));
      return;
    }
    setRestore((now) => ({ ...now, restorearea: picked, flush_history: false }));
    if (warned) return;
    setWarned(true);
    const keep = await ask(
      "Selecting specific restore areas during a configuration import may cause loss of configuration integrity due to external references not being restored. It is recommended to keep this set to the default unless you know what you are doing.",
      { title: "Warning!", yes: "I know what I am doing", no: "Use the default" },
    );
    if (!keep) {
      setWarned(false);
      setRestore((now) => ({ ...now, restorearea: [] }));
    }
  }

  async function startRestore() {
    const what = restore.restorearea.length
      ? `the selected areas (${restore.restorearea.length}) from ${file?.name ?? "the file"}`
      : `the entire configuration from ${file?.name ?? "the file"}`;
    if (!(await ask(`Restore ${what}?${restore.rebootafterrestore ? " The firewall reboots after a successful restore." : ""}`, { title: "Restore configuration", yes: "Restore" }))) return;
    setBusy("restore");
    const body = { ...restore };
    if (file) {
      body.conffile = await file.text();
      body.conffile_name = file.name;
    }
    setResult(await postJson("/api/core/backup/legacy_restore", body));
    setBusy("");
    state.reload();
  }

  const areas = data?.areas ?? [];
  const providers = Object.entries(data?.providers ?? {});
  return (
    <>
      <Messages result={result} />
      <section className="panel">
        <header className="panel-head"><h2>Backup Count</h2></header>
        <div className="system-row">
          <label htmlFor="backup-count">Backup Count</label>
          <div>
            <input id="backup-count" type="text" size={5} style={{ maxWidth: 120 }} value={count} onChange={(event) => setCount(event.target.value)} />
            <div className="help">Enter the number of older configurations to keep in the local backup cache.</div>
          </div>
        </div>
        <div className="system-actions">
          <button type="button" className="btn primary" disabled={busy === "save"} onClick={saveCount}><Save size={15} /> Save</button>
          <span className="faint small" style={{ alignSelf: "center" }}>
            Be aware of how much space is consumed by backups before adjusting this value.
            {data?.space_used ? ` Current space used: ${data.space_used}` : ""}
          </span>
        </div>
      </section>
      <section className="panel">
        <header className="panel-head"><h2>Download</h2></header>
        <div className="system-formbody">
          <Check id="dotnotbackuprrd" checked={download.donotbackuprrd} onChange={(value) => setDownload((now) => ({ ...now, donotbackuprrd: value }))}>Do not backup RRD data.</Check>
          <Check id="encryptconf" checked={download.encrypt} onChange={(value) => setDownload((now) => ({ ...now, encrypt: value }))}>Encrypt this configuration file.</Check>
          {download.encrypt ? (
            <div id="encrypt_opts">
              <div className="system-row">
                <label htmlFor="encrypt_password">Password</label>
                <input id="encrypt_password" type="password" autoComplete="new-password" value={download.encrypt_password} onChange={(event) => setDownload((now) => ({ ...now, encrypt_password: event.target.value }))} />
              </div>
              <div className="system-row">
                <label htmlFor="encrypt_passconf">Confirmation</label>
                <input id="encrypt_passconf" type="password" autoComplete="new-password" value={download.encrypt_passconf} onChange={(event) => setDownload((now) => ({ ...now, encrypt_passconf: event.target.value }))} />
              </div>
            </div>
          ) : null}
        </div>
        <div className="system-actions">
          <button type="button" className="btn primary" disabled={busy === "download"} onClick={startDownload}>
            {busy === "download" ? <LoaderCircle size={15} className="spin" /> : <CloudDownload size={15} />} Download configuration
          </button>
          <span className="faint small" style={{ alignSelf: "center" }}>Click this button to download the system configuration in XML format.</span>
        </div>
      </section>
      <section className="panel">
        <header className="panel-head"><h2>Restore</h2></header>
        <div className="system-row">
          <label htmlFor="restorearea">Restore areas</label>
          <div>
            <select id="restorearea" multiple size={10} value={restore.restorearea} onChange={changeAreas} style={{ width: "100%", maxWidth: 520 }}>
              {areas.map((area) => <option key={area.id} value={area.id}>{area.description}</option>)}
            </select>
            <div className="help">{restore.restorearea.length ? `${restore.restorearea.length} selected` : "All (recommended)"}</div>
          </div>
        </div>
        <div className="system-row">
          <label htmlFor="conffile">Configuration file</label>
          <input id="conffile" type="file" onChange={(event) => setFile(event.target.files?.[0] ?? null)} />
        </div>
        <div className="system-formbody">
          <Check id="rebootafterrestore" checked={restore.rebootafterrestore} onChange={(value) => setRestore((now) => ({ ...now, rebootafterrestore: value }))}>Reboot after a successful restore.</Check>
          <Check id="keepconsole" checked={restore.keepconsole} onChange={(value) => setRestore((now) => ({ ...now, keepconsole: value }))}>Exclude console settings from import.</Check>
          <Check id="flush_history" checked={restore.flush_history} onChange={(value) => setRestore((now) => ({ ...now, flush_history: value }))}>Flush (full) local configuration history.</Check>
          <Check id="decryptconf" checked={restore.decrypt} onChange={(value) => setRestore((now) => ({ ...now, decrypt: value }))}>Configuration file is encrypted.</Check>
          {restore.decrypt ? (
            <div className="system-row" id="decrypt_opts">
              <label htmlFor="decrypt_password">Password</label>
              <input id="decrypt_password" type="password" autoComplete="new-password" value={restore.decrypt_password} onChange={(event) => setRestore((now) => ({ ...now, decrypt_password: event.target.value }))} />
            </div>
          ) : null}
        </div>
        <div className="system-actions">
          <button type="button" className="btn primary" id="restore" disabled={busy === "restore"} onClick={startRestore}>
            {busy === "restore" ? <LoaderCircle size={15} className="spin" /> : <Upload size={15} />} Restore configuration
          </button>
          <span className="faint small" style={{ alignSelf: "center" }}>Open a configuration XML file and click the button below to restore the configuration.</span>
        </div>
      </section>
      {providers.map(([id, provider]) => <Provider key={id} id={id} provider={provider} onResult={setResult} />)}
      {dialog}
    </>
  );
}
