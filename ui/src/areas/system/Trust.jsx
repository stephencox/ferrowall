// System: Trust: Authorities (ca.volt), Certificates (cert.volt), Revocation
// (crl.volt) and Settings (settings.volt).
import { useEffect, useMemo, useRef, useState } from "react";
import { Check, ChevronDown, ChevronRight, CloudDownload, CopyPlus, FileCode, Info, LoaderCircle, LogOut, Pencil, Plus, Trash2, User, X } from "lucide-react";
import { Field } from "../../components/Field.jsx";
import { Modal, useToast } from "../../components/ui.jsx";
import { forms } from "../../lib/meta.js";
import { getJson, postJson } from "../../lib/api.js";
import { ServerGrid, useApi, useConfirm } from "./common.jsx";
import { gridColumns } from "./grids.js";
import { flattenNodes, ModelForm } from "./ModelUI.jsx";
import { routeParts, urlHash } from "../../lib/router.js";

const date = (value) => (value ? new Date(Number(value) * 1000).toLocaleString() : "");

/** download_content(): text, or base64 bytes when `base64` is set. */
function saveAs(content, filename, base64 = false) {
  let data = content;
  if (base64) {
    const raw = atob(content);
    data = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i += 1) data[i] = raw.charCodeAt(i);
  }
  const url = URL.createObjectURL(new Blob([data], { type: "application/octet-stream" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** The "show certificate info" dialog: `raw_dump` stdout in monospace. */
function useRawDump(title) {
  const [dump, setDump] = useState(null);
  const show = async (url) => {
    const data = await getJson(url);
    if (data?.stdout) setDump(data.stdout);
  };
  const modal = dump ? <Modal title={title} onClose={() => setDump(null)} wide><pre className="system-pre">{dump}</pre></Modal> : null;
  return [show, modal];
}

/** "Certificate download": file type (and a PKCS #12 password) then generate_file. */
function DownloadDialog({ controller, row, onClose }) {
  const toast = useToast();
  const types = controller === "cert"
    ? [["csr", "Certificate Signing Request"], ["crt", "Certificate"], ["prv", "Private key"], ["pkcs12", "PKCS #12"]]
    : [["crt", "Certificate"], ["prv", "Private key"]];
  const [type, setType] = useState(controller === "cert" ? "pkcs12" : "crt");
  const [password, setPassword] = useState("");
  async function download() {
    const params = password && type === "pkcs12" ? { password } : {};
    const data = await postJson(`/api/trust/${controller}/generate_file/${row.uuid}/${type}`, params);
    onClose();
    if (data?.payload_b64) saveAs(data.payload_b64, `${data.descr}_cert.p12`, true);
    else if (data?.payload) saveAs(data.payload, `${data.descr}_${type}.pem`);
    else toast(data?.error?.trim() || "Nothing to download.", "bad");
  }
  return (
    <Modal
      title="Certificate download"
      onClose={onClose}
      footer={<><div className="grow" /><button type="button" className="btn primary" onClick={download}><CloudDownload size={15} /> Download</button></>}
    >
      <div className="dialog-form">
        <div className="field">
          <div className="field-label"><label htmlFor="download_type">File type</label></div>
          <div className="field-control">
            <select id="download_type" value={type} onChange={(event) => setType(event.target.value)}>
              {types.map(([key, label]) => <option key={key} value={key}>{label}</option>)}
            </select>
          </div>
        </div>
        {type === "pkcs12" ? (
          <div className="field">
            <div className="field-label"><label htmlFor="download_password">Password</label></div>
            <div className="field-control"><input id="download_password" type="password" value={password} onChange={(event) => setPassword(event.target.value)} /></div>
          </div>
        ) : null}
      </div>
    </Modal>
  );
}

// Dialog layout of dialogCa.xml / dialogCert.xml: sections (a header with
// its `action_*` style hides the whole section) and per-field action styles.
const ALL = null;
const LAYOUT = {
  cert: [
    { fields: [["action", ALL], ["descr", ALL]] },
    { header: "Key", actions: ["internal", "reissue", "external", "sign_csr"], fields: [["cert_type", ["internal", "reissue", "sign_csr"]], ["private_key_location", ["internal"]], ["key_type", ALL], ["digest", ALL], ["caref", ["internal", "reissue", "sign_csr"]], ["lifetime", ALL]] },
    { header: "General", actions: ["internal", "reissue", "external"], fields: [["country", ALL], ["state", ALL], ["city", ALL], ["organization", ALL], ["organizationalunit", ALL], ["email", ALL], ["commonname", ALL], ["ocsp_uri", ["internal", "reissue"]]] },
    { header: "Alternative Names", actions: ["internal", "reissue", "external", "sign_csr"], collapse: true, fields: [["altnames_dns", ALL], ["altnames_ip", ALL], ["altnames_uri", ALL], ["altnames_email", ALL]] },
    { header: "Output (PEM format)", collapse: true, pem: true, fields: [["crt_payload", ALL], ["prv_payload", ["internal", "external", "import", "import_csr", "reissue", "manual"]], ["csr_payload", ["import_csr", "sign_csr"]]] },
  ],
  ca: [
    { fields: [["action", ALL], ["descr", ALL]] },
    { header: "Key", actions: ["internal", "ocsp"], fields: [["key_type", ALL], ["digest", ALL], ["caref", ["internal", "ocsp"]], ["lifetime", ALL]] },
    { header: "General", actions: ["internal", "ocsp"], fields: [["country", ALL], ["state", ALL], ["city", ALL], ["organization", ALL], ["organizationalunit", ALL], ["email", ALL], ["commonname", ALL], ["ocsp_uri", ["internal"]]] },
    { header: "Output (PEM format)", collapse: true, pem: true, fields: [["crt_payload", ALL], ["prv_payload", ALL], ["serial", ALL]] },
  ],
};
// The methods a stored item may switch to (`$("#cert\\.action").change`).
const LOCKS = {
  cert: { internal: ["internal", "external", "import", "sign_csr"], reissue: ["reissue", "external"], sign_csr: ["sign_csr", "manual"] },
  ca: { internal: ["internal", "existing", "ocsp"] },
};
const PEM_OPEN = { cert: ["import", "import_csr", "sign_csr"], ca: ["existing"] };
// <Required>Y</Required> in Ca.xml / Cert.xml.
const REQUIRED = {
  cert: ["descr", "action", "key_type", "digest", "cert_type", "lifetime", "private_key_location", "country"],
  ca: ["descr", "action", "key_type", "digest", "lifetime", "country"],
};

/** The CA / certificate edit dialog (base_dialog with the volt behaviour). */
function TrustDialog({ controller, editing, userFilter, onClose, onSaved }) {
  const toast = useToast();
  const formName = controller === "ca" ? "Trust/dialogCa" : "Trust/dialogCert";
  const meta = useMemo(() => Object.fromEntries((forms[formName] ?? []).filter((field) => field.id).map((field) => [field.id.split(".").slice(1).join("."), field])), [formName]);
  const [data, setData] = useState(null);
  const [values, setValues] = useState({});
  const [validations, setValidations] = useState({});
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState({});
  const lockFrom = useRef("internal");
  useEffect(() => {
    let live = true;
    getJson(editing.uuid ? `/api/trust/${controller}/get/${editing.uuid}` : `/api/trust/${controller}/get`).then((reply) => {
      if (!live) return;
      const flat = flattenNodes(reply?.[controller] ?? {});
      lockFrom.current = flat.values.action || "internal";
      setData(flat);
      setValues(flat.values);
      setOpen({ "Output (PEM format)": PEM_OPEN[controller].includes(flat.values.action) });
    });
    return () => {
      live = false;
    };
  }, [controller, editing]);
  const action = values.action || "internal";
  const set = (path, value) => {
    setValues((now) => ({ ...now, [path]: value }));
    if (path === "action") setOpen((now) => ({ ...now, "Output (PEM format)": PEM_OPEN[controller].includes(value) }));
    if (path === "caref") autofill(value);
    if (path === "commonname" && value === "" && userFilter) setValues((now) => ({ ...now, commonname: userFilter }));
  };
  async function autofill(caref) {
    const info = await getJson(`/api/trust/${controller}/ca_info/${caref}`);
    const fields = ["city", "state", "country", "name", "email", "organization", "ocsp_uri"];
    setValues((now) => {
      const next = { ...now };
      if (info?.name !== undefined) fields.forEach((field) => { if (info[field]) next[field] = String(info[field]); });
      else if (controller === "cert") fields.forEach((field) => { next[field] = ""; });
      return next;
    });
  }
  const title = `${editing.uuid && !editing.clone ? "Edit" : "Add"} ${controller === "ca" ? "Authority" : "Certificate"}`;
  if (!data) return <Modal title={title} onClose={onClose}><p className="faint">Loading…</p></Modal>;
  const allowed = LOCKS[controller][lockFrom.current] ?? [lockFrom.current];
  const errorFor = (path) => {
    const hit = Object.entries(validations).find(([key]) => key === `${controller}.${path}`);
    return hit ? (Array.isArray(hit[1]) ? hit[1].join(" ") : String(hit[1])) : "";
  };
  async function save() {
    setBusy(true);
    const payload = {};
    for (const section of LAYOUT[controller]) for (const [path] of section.fields) payload[path] = values[path] ?? "";
    const url = editing.uuid && !editing.clone ? `/api/trust/${controller}/set/${editing.uuid}` : `/api/trust/${controller}/add`;
    const response = await postJson(url, { [controller]: payload });
    setBusy(false);
    if (response?.result !== "saved") {
      setValidations(response?.validations ?? {});
      toast(response?.errorMessage ? `${response.errorTitle || "Error"}: ${response.errorMessage}` : "Please correct the marked fields.", "bad");
      return;
    }
    if (response.private_key) saveAs(response.private_key, "key.pem");
    onSaved();
  }
  const control = (path) => {
    const field = { ...(meta[path] ?? { id: `${controller}.${path}`, label: path, type: "text" }), options: data.options[path], required: REQUIRED[controller].includes(path) };
    // caref: BlankDesc "self-signed".
    if (path === "caref") field.hint = "self-signed";
    if (path === "action") {
      return (
        <div className="field" key={path}>
          <div className="field-label"><label htmlFor="trust-action">{field.label}</label></div>
          <div className="field-control">
            <select id="trust-action" value={action} onChange={(event) => set("action", event.target.value)}>
              {(data.options.action ?? []).map(([key, label]) => <option key={key} value={key} disabled={!allowed.includes(key)}>{label}</option>)}
            </select>
            {errorFor(path) ? <p className="field-error">{errorFor(path)}</p> : null}
          </div>
        </div>
      );
    }
    return <Field key={path} field={{ ...field, multiple: false }} value={values[path] ?? ""} onChange={(value) => set(path, value)} error={errorFor(path)} />;
  };
  return (
    <Modal
      title={title}
      onClose={onClose}
      wide
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="button" className="btn primary" disabled={busy} onClick={save}>{busy ? <LoaderCircle size={15} className="spin" /> : null} Save</button>
        </>
      }
    >
      <div className="dialog-form">
        {LAYOUT[controller].map((section, index) => {
          if (section.actions && !section.actions.includes(action)) return null;
          const fields = section.fields.filter(([, actions]) => !actions || actions.includes(action));
          const expanded = !section.collapse || (open[section.header] ?? false);
          return (
            <div key={section.header ?? index} className="system-section">
              {section.header ? (
                section.collapse ? (
                  <h3 className="dialog-header">
                    <button type="button" className="system-tree-toggle" aria-expanded={expanded} onClick={() => setOpen((now) => ({ ...now, [section.header]: !expanded }))}>
                      {expanded ? <ChevronDown size={14} /> : <ChevronRight size={14} />} {section.header}
                    </button>
                  </h3>
                ) : <h3 className="dialog-header">{section.header}</h3>
              ) : null}
              {expanded ? fields.map(([path]) => control(path)) : null}
            </div>
          );
        })}
      </div>
    </Modal>
  );
}

/** Columns of the dialog form's grid_view, with the page's own formatters. */
function columnsOf(form, formatters) {
  return (gridColumns[form] ?? []).map((column) => ({
    id: column.id,
    label: column.label,
    hidden: !column.visible,
    sortable: column.sortable !== false,
    render: formatters[column.formatter] ?? formatters[column.id] ?? ((row) => row[`%${column.id}`] ?? row[column.id] ?? ""),
  }));
}

/** The bootgrid of ca.volt / cert.volt: info, download, edit, clone, delete. */
function TrustGrid({ controller, extra, toolbar, formatters, userFilter, editable = () => true, hashEdit }) {
  const toast = useToast();
  const [ask, confirm] = useConfirm();
  const [version, setVersion] = useState(0);
  // cert.volt: triggerEditFor: getUrlHash('edit'); ca.volt and cert.volt: initialSearchPhrase: getUrlHash('search').
  const [editing, setEditing] = useState(() => (hashEdit && urlHash("edit") ? { uuid: urlHash("edit") } : null));
  const [initialSearch] = useState(() => urlHash("search") || "");
  const [download, setDownload] = useState(null);
  const [showDump, dumpModal] = useRawDump("Certificate info");
  const reload = () => setVersion((value) => value + 1);
  const [selected, setSelected] = useState([]);
  // command_delete_selected: one del call per 40 uuids, comma separated.
  async function deleteSelected() {
    if (!selected.length || !(await ask("Remove selected item(s)?", { title: "Remove" }))) return;
    const batches = Array.from({ length: Math.ceil(selected.length / 40) }, (_, index) => selected.slice(index * 40, index * 40 + 40).join(","));
    const replies = await Promise.all(batches.map((ids) => postJson(`/api/trust/${controller}/del/${ids}`, {})));
    const failed = replies.find((response) => response?.errorMessage);
    if (failed) toast(`${failed.errorTitle}: ${failed.errorMessage}`, "bad");
    setSelected([]);
    reload();
  }
  const form = controller === "ca" ? "Trust/dialogCa" : "Trust/dialogCert";
  const columns = [
    ...columnsOf(form, formatters),
    {
      id: "commands",
      label: "Commands",
      sortable: false,
      className: "system-nowrap",
      render: (row) => (
        <span className="system-inline system-nowrap">
          <button type="button" className="icon" title="show certificate info" aria-label="show certificate info" onClick={() => showDump(`/api/trust/${controller}/raw_dump/${row.uuid}`)}><Info size={14} /></button>
          <button type="button" className="icon" title="Download" aria-label="Download" onClick={() => setDownload(row)}><CloudDownload size={14} /></button>
          {editable(row) ? (
            <>
              <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => setEditing({ uuid: row.uuid })}><Pencil size={14} /></button>
              <button type="button" className="icon" title="Clone" aria-label="Clone" onClick={() => setEditing({ uuid: row.uuid, clone: true })}><CopyPlus size={14} /></button>
              <button
                type="button"
                className="icon danger"
                title="Delete"
                aria-label="Delete"
                onClick={async () => {
                  if (!(await ask("Remove selected item?", { title: "Remove" }))) return;
                  const response = await postJson(`/api/trust/${controller}/del/${row.uuid}`, {});
                  if (response?.result !== "deleted") toast(response?.errorMessage ? `${response.errorTitle}: ${response.errorMessage}` : "This item was not deleted.", "bad");
                  reload();
                }}
              >
                <Trash2 size={14} />
              </button>
            </>
          ) : null}
        </span>
      ),
    },
  ];
  return (
    <>
      <ServerGrid
        search={`/api/trust/${controller}/search`}
        initialSearch={initialSearch}
        columns={columns}
        extra={extra}
        toolbar={toolbar}
        version={version}
        selection={{ selected, setSelected }}
        footer={
          <>
            <button type="button" className="btn primary" onClick={() => setEditing({ uuid: null })}><Plus size={15} /> Add</button>
            <button type="button" className="btn" title="Delete selected" disabled={!selected.length} onClick={deleteSelected}><Trash2 size={15} /> Delete selected</button>
          </>
        }
      />
      {editing ? <TrustDialog controller={controller} editing={editing} userFilter={userFilter} onClose={() => setEditing(null)} onSaved={() => { setEditing(null); reload(); }} /> : null}
      {download ? <DownloadDialog controller={controller} row={download} onClose={() => setDownload(null)} /> : null}
      {dumpModal}
      {confirm}
    </>
  );
}

export function Authorities() {
  return <TrustGrid controller="ca" formatters={{ valid_from: (row) => date(row.valid_from), valid_to: (row) => date(row.valid_to) }} />;
}

function MultiFilter({ label, options, value, onChange }) {
  return (
    <details className="system-multi">
      <summary>{value.length ? options.filter(([key]) => value.includes(key)).map(([, text]) => text).join(", ") : label}</summary>
      <div className="system-picker-menu">
        {options.map(([key, text]) => (
          <label key={key}>
            <input type="checkbox" checked={value.includes(key)} onChange={() => onChange(value.includes(key) ? value.filter((item) => item !== key) : [...value, key])} />
            {text}
          </label>
        ))}
        {!options.length ? <span className="faint small">Nothing selected</span> : null}
      </div>
    </details>
  );
}

export function Certificates() {
  const cas = useApi("/api/trust/cert/ca_list");
  const users = useApi("/api/trust/cert/user_list");
  const [carefs, setCarefs] = useState([]);
  // `#user=<name>` (from the user manager) preselects the user filter.
  const [user, setUser] = useState(() => {
    // cert.volt: hash.split('=') gives ['#user', name]; the hash is then cleared.
    const parts = routeParts().fragment.split("=");
    const match = parts.length === 2 && parts[0] === "user" ? [null, parts[1]] : null;
    if (match) window.history.replaceState(null, "", `#${routeParts().route.split("!")[0]}`);
    try {
      const stored = sessionStorage.getItem("system-cert-search");
      sessionStorage.removeItem("system-cert-search");
      if (stored) return [stored];
    } catch {
      /* storage unavailable */
    }
    return match ? [decodeURIComponent(match[1])] : [];
  });
  const extra = {};
  if (carefs.length) extra.carefs = carefs;
  if (user.length) extra.user = user;
  const inUse = (row) => {
    if (!String(row.uuid).includes("-")) return <LogOut size={14} aria-label="Externally managed" />;
    if (row.in_use === "1") return <Check size={14} className="yes" aria-label="In use" />;
    if (row.is_user === "1") return <User size={14} aria-label="User certificate" />;
    return <X size={14} className="faint" aria-label="Not in use" />;
  };
  return (
    <TrustGrid
      controller="cert"
      hashEdit
      extra={extra}
      userFilter={user[0] ?? ""}
      editable={(row) => String(row.uuid).includes("-")}
      toolbar={
        <div className="system-filters">
          <MultiFilter label="Authority" options={(cas.data?.rows ?? []).map((row) => [row.caref, row.descr])} value={carefs} onChange={setCarefs} />
          <MultiFilter label="User client certificate" options={(users.data?.rows ?? []).map((row) => [row.name, row.name])} value={user} onChange={setUser} />
        </div>
      }
      formatters={{ in_use: inUse, valid_from: (row) => date(row.valid_from), valid_to: (row) => date(row.valid_to) }}
    />
  );
}

// ---- Revocation (crl.volt) ----

const REASONS = [
  ["revoked_reason_0", "Unspecified"],
  ["revoked_reason_1", "Key Compromise"],
  ["revoked_reason_2", "CA Compromise"],
  ["revoked_reason_3", "Affiliation Changed"],
  ["revoked_reason_4", "Superseded"],
  ["revoked_reason_5", "Cessation of Operation"],
  ["revoked_reason_6", "Certificate Hold"],
];

/** The edit tab: crlmethod-dependent rows, one certificate per reason group. */
function CrlEditor({ caref, onDone }) {
  const toast = useToast();
  const [data, setData] = useState(null);
  const [values, setValues] = useState({});
  const [validations, setValidations] = useState({});
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    getJson(`/api/trust/crl/get/${caref}`).then((reply) => {
      if (!live) return;
      const flat = flattenNodes(reply?.crl ?? {});
      // Every revoked_reason_* map lists the same certificates.
      const certs = Object.entries(reply?.crl?.revoked_reason_0 ?? {}).map(([refid, item]) => [refid, String(item.value)]);
      setData({ ...flat, certs });
      setValues(flat.values);
    });
    return () => {
      live = false;
    };
  }, [caref]);
  if (!data) return <section className="panel"><p className="faint" style={{ padding: 16 }}>Loading…</p></section>;
  const method = values.crlmethod || "internal";
  const errorFor = (path) => validations[`crl.${path}`] ?? "";
  const field = (path, label, type = "text") => (
    <Field key={path} field={{ id: `crl.${path}`, label, type }} value={values[path] ?? ""} onChange={(value) => setValues((now) => ({ ...now, [path]: value }))} error={errorFor(path)} />
  );
  // A certificate sits in at most one reason group.
  const setReason = (path, value) => setValues((now) => {
    const picked = value ? value.split(",").filter(Boolean) : [];
    const next = { ...now, [path]: picked.join(",") };
    for (const [other] of REASONS) {
      if (other !== path) next[other] = (next[other] ?? "").split(",").filter((refid) => refid && !picked.includes(refid)).join(",");
    }
    return next;
  });
  async function apply() {
    setBusy(true);
    const payload = { crlmethod: method, descr: values.descr ?? "", text: values.text ?? "", serial: values.serial ?? "", lifetime: values.lifetime ?? "" };
    for (const [path] of REASONS) payload[path] = values[path] ?? "";
    const response = await postJson(`/api/trust/crl/set/${caref}`, { crl: payload });
    setBusy(false);
    if (response?.status !== "saved") {
      setValidations(response?.validations ?? {});
      toast(response?.validations ? "Please correct the marked fields." : "Save failed.", "bad");
      return;
    }
    toast("Revocation list saved.");
    onDone();
  }
  return (
    <section className="panel settings">
      <div className="dialog-form system-formbody">
        <Field field={{ id: "crl.crlmethod", label: "Method", type: "dropdown", required: true, options: data.options.crlmethod ?? [["internal", "Internal"], ["existing", "Import existing"]] }} value={method} onChange={(value) => setValues((now) => ({ ...now, crlmethod: value }))} error={errorFor("crlmethod")} />
        <Field field={{ id: "crl.caref", label: "CA reference", type: "info" }} value={values.caref ?? caref} onChange={() => {}} error={errorFor("caref")} />
        {field("descr", "Description")}
        {method === "existing" ? field("text", "CRL data", "textbox") : null}
        {method === "internal" ? (
          <>
            {field("serial", "Serial")}
            {field("lifetime", "Lifetime (days)")}
            <h3 className="dialog-header">Revocations per type</h3>
          </>
        ) : null}
        {method === "internal" ? REASONS.map(([path, label]) => (
          <Field key={path} field={{ id: `crl.${path}`, label, type: "select_multiple", multiple: true, options: data.certs }} value={values[path] ?? ""} onChange={(value) => setReason(path, value)} error={errorFor(path)} />
        )) : null}
      </div>
      <div className="savebar">
        <span />
        <button type="button" className="btn primary" disabled={busy} onClick={apply}>{busy ? <LoaderCircle size={15} className="spin" /> : <Check size={15} />} Apply</button>
      </div>
    </section>
  );
}

export function Revocation() {
  const toast = useToast();
  const [ask, confirm] = useConfirm();
  const [tab, setTab] = useState("index");
  const [editing, setEditing] = useState(null);
  const [version, setVersion] = useState(0);
  const [showDump, dumpModal] = useRawDump("CRL info");
  const open = (row) => {
    setEditing(row);
    setTab("edit");
  };
  const columns = [
    { id: "refid", label: "ID", hidden: true },
    { id: "descr", label: "CA Name" },
    { id: "crl_descr", label: "CRL Name" },
    {
      id: "commands",
      label: "Commands",
      sortable: false,
      className: "system-nowrap",
      render: (row) => (
        <span className="system-inline system-nowrap">
          <button type="button" className="icon" title="show certificate info" aria-label="show certificate info" onClick={() => showDump(`/api/trust/crl/raw_dump/${row.refid}`)}><Info size={14} /></button>
          <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => open(row)}><Pencil size={14} /></button>
          <button
            type="button"
            className="icon"
            title="Download CRL when available"
            aria-label="Download CRL when available"
            onClick={async () => {
              const data = await getJson(`/api/trust/crl/get/${row.refid}`);
              if (data?.crl?.text) saveAs(data.crl.text, `${data.crl.descr}.crl`);
              else toast("No revocation list for this authority yet.", "bad");
            }}
          >
            <CloudDownload size={14} />
          </button>
          <button
            type="button"
            className="icon"
            title="Download OCSP demo index"
            aria-label="Download OCSP demo index"
            onClick={async () => {
              const data = await getJson(`/api/trust/crl/get_ocsp_info_data/${row.refid}`);
              if (data?.payload) saveAs(data.payload, "index.txt");
              else toast("No certificates for this authority.", "bad");
            }}
          >
            <FileCode size={14} />
          </button>
          <button
            type="button"
            className="icon danger"
            title="Delete"
            aria-label="Delete"
            onClick={async () => {
              if (!(await ask("Remove selected item?", { title: "Remove" }))) return;
              const response = await postJson(`/api/trust/crl/del/${row.refid}`, {});
              if (response?.status !== "deleted") toast(`The revocation list was not deleted (${response?.status ?? "failed"}).`, "bad");
              setVersion((value) => value + 1);
            }}
          >
            <Trash2 size={14} />
          </button>
        </span>
      ),
    },
  ];
  return (
    <>
      <div className="system-tabs" role="tablist">
        <button type="button" role="tab" aria-selected={tab === "index"} onClick={() => setTab("index")}>Index</button>
        {editing ? <button type="button" role="tab" aria-selected={tab === "edit"} onClick={() => setTab("edit")}>{editing.crl_descr || editing.descr || "-"}</button> : null}
      </div>
      {tab === "index" ? <ServerGrid search="/api/trust/crl/search" columns={columns} rowKey="refid" version={version} /> : null}
      {tab === "edit" && editing ? (
        <CrlEditor
          key={editing.refid}
          caref={editing.refid}
          onDone={() => {
            setVersion((value) => value + 1);
            setEditing(null);
            setTab("index");
          }}
        />
      ) : null}
      {dumpModal}
      {confirm}
    </>
  );
}

// settings.volt: rows styled "config_constraints" show only while
// trust.enable_config_constraints is checked.
const constraintFields = ["CipherString", "Ciphersuites", "SignatureAlgorithms", "groups", "MinProtocol", "MinProtocol_DTLS"];
const constraintHidden = (path, values) => constraintFields.includes(path) && values.enable_config_constraints !== "1";

export function TrustSettings() {
  return <ModelForm get="/api/trust/settings/get" set="/api/trust/settings/set" root="trust" form="Trust/settings" apply="/api/trust/settings/reconfigure" hidden={constraintHidden} />;
}
