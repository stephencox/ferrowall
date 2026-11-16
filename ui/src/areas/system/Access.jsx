// System: Access: Users (user.volt, with the ApiKeys tab), Groups (group.volt)
// and Privileges (priv.volt).
import { useEffect, useState } from "react";
import QRCode from "qrcode";
import { Check, CloudDownload, KeyRound, Menu, Settings, ShieldCheck, Trash2, TriangleAlert, Upload, User, X } from "lucide-react";
import { Modal, useToast } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";
import { ServerGrid, useConfirm } from "./common.jsx";
import { ModelGrid } from "./ModelUI.jsx";
import "./access.css";

function download(content, filename, type) {
  const url = URL.createObjectURL(new Blob([content], { type }));
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function Users() {
  const [tab, setTab] = useState("user");
  const [keysVersion, setKeysVersion] = useState(0);
  const [usersVersion, setUsersVersion] = useState(0);
  const [importing, setImporting] = useState(false);
  const [ask, dialog] = useConfirm();
  const toast = useToast();
  async function apiKey(row) {
    if (!(await ask("Generate and download API key?", { title: "API key", yes: "Yes", no: "Cancel", danger: false }))) return;
    const data = await getJson(`/api/auth/user/get/${row.uuid}`);
    const username = data?.user?.name;
    if (!username) return;
    const created = await postJson(`/api/auth/user/add_api_key/${encodeURIComponent(username)}`, {});
    if (created?.result !== "ok") {
      toast("The API key was not created.", "bad");
      return;
    }
    download(`key=${created.key}\nsecret=${created.secret}\n`, `${created.hostname}_${username}_apikey.txt`, "text/plain;charset=utf8");
    setKeysVersion((value) => value + 1);
  }
  return (
    <>
      <div className="system-tabs" role="tablist">
        <button type="button" role="tab" aria-selected={tab === "user"} onClick={() => setTab("user")}>Users</button>
        <button type="button" role="tab" aria-selected={tab === "apikeys"} onClick={() => setTab("apikeys")}>ApiKeys</button>
      </div>
      {/* user.volt builds both grids on load (search and search_api_key). */}
      <div hidden={tab !== "user"}>
        <ModelGrid
          search="/api/auth/user/search"
          get="/api/auth/user/get"
          set="/api/auth/user/set"
          add="/api/auth/user/add"
          del="/api/auth/user/del"
          recordKey="user"
          bulk={{ del: true }}
          form="Auth/dialogUser"
          noun="user"
          copy={false}
          version={usersVersion}
          dialogExtra={(props) => <OtpSeed {...props} />}
          formatters={{
            username: (row) => (
              <span className="system-inline">
                <User size={14} className={row.disabled === "1" ? "faint" : row.is_admin === "1" ? "system-missing" : "system-info"} />
                {row.name}
                {row.shell_warning === "1" ? <TriangleAlert size={14} title="The login shell for this non-admin user is not active for security reasons." /> : null}
              </span>
            ),
          }}
          commands={(row) => (
            <>
              <a className="icon" title="Search certificates by username" href={`#/ui/trust/cert`} onClick={() => sessionStorage.setItem("system-cert-search", row.name)}><ShieldCheck size={14} /></a>
              <button type="button" className="icon" title="Create and download API key for this user" onClick={() => apiKey(row)}><KeyRound size={14} /></button>
            </>
          )}
          footerExtra={
            <>
              <button type="button" className="btn" title="Import csv" onClick={() => setImporting(true)}><Upload size={15} /> Import</button>
              <a className="btn" href="/api/auth/user/download" title="Export as csv"><CloudDownload size={15} /> Export</a>
            </>
          }
        />
      </div>
      <div hidden={tab !== "apikeys"}>
        <ApiKeys version={keysVersion} />
      </div>
      {importing ? <ImportUsers onClose={() => setImporting(false)} onAction={() => setUsersVersion((value) => value + 1)} /> : null}
      {dialog}
    </>
  );
}

/** The OTP seed row of the user dialog (user.volt): hidden behind "show",
 * then the QR code of the otpauth URI, a "new" seed button and the seed. */
function OtpSeed({ values, setValues }) {
  const [shown, setShown] = useState(false);
  const [uri, setUri] = useState(values.otp_uri ?? "");
  const [image, setImage] = useState("");
  useEffect(() => {
    let live = true;
    if (!uri) {
      setImage("");
      return undefined;
    }
    QRCode.toDataURL(uri, { margin: 1, width: 256 }).then((url) => live && setImage(url)).catch(() => live && setImage(""));
    return () => {
      live = false;
    };
  }, [uri]);
  async function fresh() {
    const data = await getJson("/api/auth/user/new_otp_seed");
    if (!data?.seed) return;
    setValues((now) => ({ ...now, otp_seed: data.seed }));
    const template = new DOMParser().parseFromString(data.otp_uri_template, "text/html").documentElement.textContent ?? "";
    setUri(template.replace("|USER|", values.name ?? ""));
  }
  return (
    <div className="field access-otp">
      <div className="field-label"><label>OTP seed</label></div>
      <div className="field-control access-otp-body">
        {!shown ? (
          <div><button type="button" className="btn primary" onClick={() => setShown(true)}>show</button></div>
        ) : (
          <>
            {image ? <img src={image} alt="OTP QR code" /> : null}
            <div className="access-otp-row">
              <button type="button" className="btn" title="new" aria-label="new" onClick={fresh}><Settings size={15} /></button>
              <input value={values.otp_seed ?? ""} spellCheck={false} aria-label="OTP seed" onChange={(event) => setValues((now) => ({ ...now, otp_seed: event.target.value }))} />
            </div>
          </>
        )}
      </div>
    </div>
  );
}

/** SimpleFileUploadDlg on /api/auth/user/upload: read a CSV file, post it
 * as `payload`, list validation errors under the offending line. */
function ImportUsers({ onClose, onAction }) {
  const [file, setFile] = useState(null);
  const [result, setResult] = useState(null);
  const [busy, setBusy] = useState(false);
  function pick(event) {
    const chosen = event.target.files?.[0];
    if (!chosen) return;
    const reader = new FileReader();
    reader.onload = () => setFile({ payload: String(reader.result ?? ""), filename: chosen.name });
    reader.readAsText(chosen);
  }
  async function send() {
    setBusy(true);
    const data = await postJson("/api/auth/user/upload", file);
    setBusy(false);
    onAction(data);
    if (data?.validations?.length) setResult(data);
    else onClose();
  }
  const records = file ? file.payload.split("\n").slice(1) : [];
  const groups = [];
  if (result?.validations) {
    records.forEach((line, index) => {
      const hits = result.validations.filter((item) => item.sequence === index);
      if (hits.length) groups.push({ line, hits });
    });
  }
  function exportErrors() {
    let out = "field;message;payload\n";
    for (const item of result.validations) {
      const payload = records[item.sequence] ?? "";
      out += [item.field ?? "", `"${String(item.message).replaceAll('"', '""')}"`, `"${payload.replaceAll('"', '""')}"`].join(";") + "\n";
    }
    download(out, "validation_errrors.csv", "text/csv;charset=utf8");
  }
  return (
    <Modal title="Import Users" onClose={onClose} wide>
      <div className="access-upload">
        <div className="system-inline">
          <input type="file" onChange={pick} />
          {file ? <button type="button" className="btn small" title="Import" disabled={busy} onClick={send}><Check size={14} /></button> : null}
          {result?.validations?.length ? <button type="button" className="btn small" title="Download validation errors" onClick={exportErrors}><CloudDownload size={14} className="system-missing" /></button> : null}
        </div>
        {groups.length ? (
          <table>
            <tbody>
              {groups.map(({ line, hits }, index) => (
                <FragmentRows key={index} line={line} hits={hits} />
              ))}
            </tbody>
          </table>
        ) : null}
      </div>
    </Modal>
  );
}

function FragmentRows({ line, hits }) {
  return (
    <>
      <tr><td><Menu size={13} /></td><td className="mono">{line}</td></tr>
      {hits.map((hit, index) => (
        <tr key={index}><td><X size={13} className="bad" /></td><td>[{hit.field}] {hit.message}</td></tr>
      ))}
    </>
  );
}

function ApiKeys({ version }) {
  const [ask, dialog] = useConfirm();
  const [local, setLocal] = useState(0);
  const columns = [
    { id: "id", label: "ID", hidden: true },
    { id: "username", label: "Username" },
    { id: "key", label: "Api key", className: "mono" },
    {
      id: "commands", label: "Commands", sortable: false,
      render: (row) => (
        <button
          type="button"
          className="icon danger"
          title="Delete"
          onClick={async () => {
            if (!(await ask("Remove selected item?", { title: "Remove" }))) return;
            await postJson(`/api/auth/user/del_api_key/${encodeURIComponent(row.id)}`, {});
            setLocal((value) => value + 1);
          }}
        >
          <Trash2 size={14} />
        </button>
      ),
    },
  ];
  return (
    <>
      <ServerGrid search="/api/auth/user/search_api_key" columns={columns} rowKey="id" version={version + local} />
      {dialog}
    </>
  );
}

export function Groups() {
  return (
    <ModelGrid
      search="/api/auth/group/search"
      get="/api/auth/group/get"
      set="/api/auth/group/set"
      add="/api/auth/group/add"
      del="/api/auth/group/del"
      recordKey="group"
      bulk={{ del: true }}
      form="Auth/dialogGroup"
      noun="group"
      copy={false}
      formatters={{ member_count: (row, column) => (row[column.id] ? String(row[column.id]).split(",").length : 0) }}
    />
  );
}

export function Privileges() {
  return (
    <ModelGrid
      search="/api/auth/priv/search"
      get="/api/auth/priv/get_item"
      set="/api/auth/priv/set_item"
      recordKey="priv"
      form="Auth/dialogPriv"
      noun="privilege"
      rowKey="id"
      copy={false}
      readOnly={["id"]}
      formatters={{
        lines: (row, column) => (row[column.id] ? String(row[column.id]).split("\n").map((line, index) => <div key={index} className="mono small">{line}</div>) : ""),
        count: (row, column) => (Array.isArray(row[column.id]) ? row[column.id].length : row[column.id] ? 1 : ""),
      }}
    />
  );
}
