// Services: Captive Portal (views/OPNsense/CaptivePortal/index.volt, clients.volt, vouchers.volt).
import { urlHash } from "../../lib/router.js";
import { useCallback, useEffect, useState, useTransition } from "react";
import { ChevronLeft, ChevronRight, Download, Plus, Search, Trash2, Unplug } from "lucide-react";
import { getJson, postJson, session } from "../../lib/api.js";
import { Modal, useToast } from "../../components/ui.jsx";
import { ApplyButton, MultiSelect, MvcGrid, RecordGrid, ServiceBar, Tabs, col, message, useConfirm } from "./kit.jsx";
import { LogView } from "./logs.jsx";

const S = "/api/captiveportal";
const APPLY = `${S}/service/reconfigure`;

async function download(url, name) {
  const response = await fetch(url, { headers: { authorization: `Bearer ${session.token()}` } });
  const blob = await response.blob();
  const link = document.createElement("a");
  link.href = URL.createObjectURL(blob);
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

function TemplateUpload({ edit, onClose, onDone }) {
  const toast = useToast();
  const [name, setName] = useState(edit?.name ?? "");
  const [content, setContent] = useState("");
  const [busy, start] = useTransition();
  return (
    <Modal
      title="Upload file"
      onClose={onClose}
      footer={
        <>
          <div className="grow" />
          <button
            type="button"
            className="btn primary"
            disabled={busy}
            onClick={() =>
              start(async () => {
                const body = { name, content };
                if (edit?.uuid) body.uuid = edit.uuid;
                const data = await postJson(`${S}/template/save_template`, body);
                if (data?.error) {
                  toast(`Error uploading template: ${data.error}`, "bad");
                  return;
                }
                onDone();
              })
            }
          >
            Upload
          </button>
        </>
      }
    >
      <div className="dialog-form">
        <label className="field">
          <span className="field-label">Template name</span>
          <input value={name} onChange={(event) => setName(event.target.value)} />
        </label>
        <label className="field">
          <span className="field-label">File input</span>
          <input
            type="file"
            accept=".zip"
            onChange={async (event) => {
              const file = event.target.files?.[0];
              if (!file) return;
              const bytes = new Uint8Array(await file.arrayBuffer());
              let binary = "";
              for (const byte of bytes) binary += String.fromCharCode(byte);
              setContent(btoa(binary));
            }}
          />
        </label>
      </div>
    </Modal>
  );
}

function Templates() {
  const [ask, confirmNode] = useConfirm();
  const [tick, setTick] = useState(0);
  const [upload, setUpload] = useState(null);
  return (
    <>
      <RecordGrid
        url={`${S}/template/search_templates`}
        reloadKey={tick}
        columns={[col("fileid", "Fileid", { visible: false }), col("name", "Name")]}
        toolbar={
          <>
            <button type="button" className="icon" title="Add template" aria-label="Add template" onClick={() => setUpload({})}>
              <Plus size={15} />
            </button>
            <button type="button" className="icon" title="Download default template" aria-label="Download default template" onClick={() => download(`${S}/template/get_template`, "template_default.zip")}>
              <Download size={15} />
            </button>
          </>
        }
        rowActions={(row) => (
          <>
            <button type="button" className="icon" title="Download" aria-label="Download" onClick={() => download(`${S}/template/get_template/${row.fileid}`, `template_${row.fileid}.zip`)}>
              <Download size={15} />
            </button>
            <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => setUpload({ uuid: row.uuid, name: row.name })}>
              <Plus size={15} />
            </button>
            <button
              type="button"
              className="icon danger"
              title="Delete"
              aria-label="Delete"
              onClick={() =>
                ask({
                  title: "Confirm removal",
                  text: "Do you want to remove the selected item?",
                  yes: "Yes",
                  onYes: async () => {
                    await postJson(`${S}/template/del_template/${row.uuid}`);
                    setTick((v) => v + 1);
                  },
                })
              }
            >
              <Trash2 size={15} />
            </button>
          </>
        )}
      />
      {upload ? <TemplateUpload edit={upload} onClose={() => setUpload(null)} onDone={() => { setUpload(null); setTick((v) => v + 1); }} /> : null}
      {confirmNode}
    </>
  );
}

export function CaptiveAdmin() {
  // index.volt: the zones grid has triggerEditFor: getUrlHash('edit') (read once, at page load).
  const [linkedEdit] = useState(() => urlHash("edit") || "");
  const [tick, setTick] = useState(0);
  return (
    <>
      <ServiceBar module="captiveportal" refreshKey={tick} />
      <Tabs
        tabs={[
          {
            id: "zones",
            label: "Zones",
            render: () => (
              <MvcGrid
                api={{ search: `${S}/settings/search_zones`, get: `${S}/settings/get_zone`, set: `${S}/settings/set_zone`, add: `${S}/settings/add_zone`, del: `${S}/settings/del_zone`, toggle: `${S}/settings/toggle_zone` }}
                record="zone"
                form="CaptivePortal/dialogZone"
                noun="zone"
                dialogTitle="Edit zone"
                apply={APPLY}
                openOnMount={linkedEdit ? { uuid: linkedEdit } : undefined}
              />
            ),
          },
          { id: "template", label: "Templates", render: () => <Templates /> },
        ]}
      />
      <div className="panel savebar">
        <span>Apply the saved zones to the captive portal.</span>
        <div className="grow" />
        <ApplyButton url={APPLY} onDone={() => setTick((v) => v + 1)} />
      </div>
    </>
  );
}

const bytes = (value) => {
  const n = Number(value);
  if (!Number.isFinite(n)) return value ?? "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let index = 0;
  let size = n;
  while (size >= 1024 && index < units.length - 1) {
    size /= 1024;
    index += 1;
  }
  return `${index ? size.toFixed(2) : size} ${units[index]}`;
};
const datetime = (value) => (value ? new Date(Number(value) * 1000).toLocaleString() : "");

export function CaptiveSessions() {
  const toast = useToast();
  const [ask, confirmNode] = useConfirm();
  const [zones, setZones] = useState({});
  const [selected, setSelected] = useState([]);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    getJson(`${S}/session/zones`).then((data) => setZones(data && !Array.isArray(data) ? data : {})).catch(() => {});
  }, []);
  return (
    <>
      <RecordGrid
        url={`${S}/session/search`}
        params={{ selected_zones: selected }}
        reloadKey={tick}
        initialSort={{ id: "userName", dir: "asc" }}
        columns={[
          col("sessionId", "Session", { visible: false }),
          col("zoneid", "Zoneid", { visible: false }),
          col("userName", "Username", { render: (row) => (row.userName?.includes("@") ? row.userName.split("@")[0] || row.userName : row.userName ?? "") }),
          col("macAddress", "MAC address"),
          col("ipAddress", "IP Address", { render: (row) => (row.ipAddresses?.length ? row.ipAddresses.join(", ") : row.ipAddress ?? "") }),
          col("bytes_in", "Bytes (in)", { render: (row) => bytes(row.bytes_in) }),
          col("bytes_out", "Bytes (out)", { render: (row) => bytes(row.bytes_out) }),
          col("startTime", "Connected since", { render: (row) => datetime(row.startTime) }),
          col("last_accessed", "Last accessed", { render: (row) => datetime(row.last_accessed) }),
        ]}
        toolbar={<MultiSelect label="All Zones" options={Object.entries(zones)} value={selected} onChange={setSelected} />}
        rowActions={(row) => (
          <button
            type="button"
            className="icon danger"
            title="Disconnect"
            aria-label="Disconnect"
            onClick={() =>
              ask({
                title: "Confirm disconnect",
                text: "Do you want to disconnect the selected client?",
                yes: "Yes",
                onYes: async () => {
                  const data = await postJson(`${S}/session/disconnect`, { sessionId: row.sessionId });
                  if (data?.status && data.status !== "ok" && data.terminateCause === undefined) toast(message(data, "Disconnect failed."), "bad");
                  setTick((v) => v + 1);
                },
              })
            }
          >
            <Unplug size={15} />
          </button>
        )}
      />
      {confirmNode}
    </>
  );
}

const VALIDITY = [["14400", "4 hours"], ["28800", "8 hours"], ["86400", "1 day"], ["172800", "2 days"], ["259200", "3 days"], ["345600", "4 days"], ["432000", "5 days"], ["518400", "6 days"], ["604800", "1 week"], ["1209600", "2 weeks"]];
const EXPIRY = [["0", "never"], ["21600", "6 hours"], ["43200", "12 hours"], ["86400", "1 day"], ["172800", "2 days"], ["259200", "3 days"], ["345600", "4 days"], ["432000", "5 days"], ["518400", "6 days"], ["604800", "1 week"], ["1209600", "2 weeks"], ["1814400", "3 weeks"], ["2419200", "1 month"], ["4838400", "2 months"], ["7257600", "3 months"]];
const QUANTITY = ["1", "5", "10", "25", "50", "100", "250"];

function stamp() {
  const now = new Date();
  const pad = (n) => String(n).padStart(2, "0");
  return `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`;
}

function Choice({ label, options, value, onChange, custom, customLabel }) {
  const isCustom = !options.some(([key]) => key === value);
  return (
    <tr>
      <td>{label}</td>
      <td>
        <select aria-label={label} value={isCustom ? "" : value} onChange={(event) => onChange(event.target.value)}>
          {options.map(([key, text]) => (
            <option key={key} value={key}>
              {text}
            </option>
          ))}
          <option value="">{customLabel}</option>
        </select>
        {isCustom ? <input aria-label={`${label} (custom)`} value={custom.value} onChange={(event) => custom.set(event.target.value)} /> : null}
      </td>
    </tr>
  );
}

function Generate({ provider, onClose, onDone }) {
  const [validity, setValidity] = useState("14400");
  const [validityCustom, setValidityCustom] = useState("");
  const [expiry, setExpiry] = useState("0");
  const [expiryCustom, setExpiryCustom] = useState("");
  const [quantity, setQuantity] = useState("1");
  const [quantityCustom, setQuantityCustom] = useState("");
  const [group, setGroup] = useState(stamp);
  const [error, setError] = useState("");
  const [busy, start] = useTransition();
  const numeric = (text) => text !== "" && !Number.isNaN(Number(text));
  function generate() {
    const v = validity === "" ? String(Number(validityCustom) * 60) : validity;
    const e = expiry === "" ? String(Number(expiryCustom) * 3600) : expiry;
    const q = quantity === "" ? quantityCustom : quantity;
    if (!numeric(v) || !numeric(q) || !numeric(e)) {
      setError("The validity, expiry time and the quantity of vouchers must be integers.");
      return;
    }
    start(async () => {
      const data = await postJson(`${S}/voucher/generate_vouchers/${encodeURIComponent(provider)}`, { count: q, validity: v, expirytime: e, vouchergroup: group });
      let csv = "username,password,vouchergroup,expirytime,validity\n";
      for (const item of Array.isArray(data) ? data : []) csv += `"${item.username}","${item.password}","${item.vouchergroup}","${item.expirytime}","${item.validity}"\n`;
      const link = document.createElement("a");
      link.href = `data:text/csv;charset=utf8,${encodeURIComponent(csv)}`;
      link.download = `${group.toLowerCase()}.csv`;
      link.click();
      onDone();
    });
  }
  return (
    <Modal
      title="Generate vouchers"
      onClose={onClose}
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>
            Close
          </button>
          <button type="button" className="btn primary" disabled={busy} onClick={generate}>
            Generate
          </button>
        </>
      }
    >
      {error ? <div className="notice bad">{error}</div> : null}
      <table className="services-kv">
        <thead>
          <tr>
            <th>Setting</th>
            <th>Value</th>
          </tr>
        </thead>
        <tbody>
          <Choice label="Validity" options={VALIDITY} value={validity} onChange={setValidity} custom={{ value: validityCustom, set: setValidityCustom }} customLabel="Custom (minutes)" />
          <Choice label="Expires in" options={EXPIRY} value={expiry} onChange={setExpiry} custom={{ value: expiryCustom, set: setExpiryCustom }} customLabel="Custom (hours)" />
          <Choice label="Number of vouchers" options={QUANTITY.map((n) => [n, n])} value={quantity} onChange={setQuantity} custom={{ value: quantityCustom, set: setQuantityCustom }} customLabel="Custom" />
          <tr>
            <td>Groupname</td>
            <td>
              <input aria-label="Groupname" value={group} onChange={(event) => setGroup(event.target.value)} />
            </td>
          </tr>
        </tbody>
      </table>
    </Modal>
  );
}

export function CaptiveVouchers() {
  const toast = useToast();
  const [ask, confirmNode] = useConfirm();
  const [providers, setProviders] = useState(null);
  const [provider, setProvider] = useState("");
  const [groups, setGroups] = useState([]);
  const [group, setGroup] = useState("");
  const [vouchers, setVouchers] = useState([]);
  const [picked, setPicked] = useState([]);
  const [generating, setGenerating] = useState(false);
  // #grid-vouchers is a client-side bootgrid: search over every column, 50 rows a page.
  const [query, setQuery] = useState("");
  const [size, setSize] = useState(50);
  const [page, setPage] = useState(1);
  useEffect(() => {
    getJson(`${S}/voucher/list_providers`).then((data) => {
      const list = Array.isArray(data) ? data : [];
      setProviders(list);
      setProvider(list[0] ?? "");
    });
  }, []);
  const loadGroups = useCallback(() => {
    if (!provider) return;
    getJson(`${S}/voucher/list_voucher_groups/${encodeURIComponent(provider)}`).then((data) => {
      const list = Array.isArray(data) ? data : [];
      setGroups(list);
      setGroup((current) => (list.includes(current) ? current : list[0] ?? ""));
    });
  }, [provider]);
  useEffect(loadGroups, [loadGroups]);
  const loadVouchers = useCallback(() => {
    if (!provider || !group) return setVouchers([]);
    getJson(`${S}/voucher/list_vouchers/${encodeURIComponent(provider)}/${encodeURIComponent(group)}`).then((data) => setVouchers(Array.isArray(data) ? data : []));
  }, [provider, group]);
  useEffect(loadVouchers, [loadVouchers]);
  const date = (value) => (Number(value) ? new Date(Number(value) * 1000).toLocaleString() : "");
  const phrase = query.trim().toLowerCase();
  const found = phrase ? vouchers.filter((voucher) => [voucher.username, date(voucher.starttime), date(voucher.endtime), date(voucher.expirytime), voucher.state].some((cell) => String(cell ?? "").toLowerCase().includes(phrase))) : vouchers;
  const pages = size > 0 ? Math.max(1, Math.ceil(found.length / size)) : 1;
  const current = Math.min(page, pages);
  const shown = size > 0 ? found.slice((current - 1) * size, current * size) : found;
  // vouchers.volt alerts over the (empty) page when there is no voucher server.
  return (
    <>
    {providers && !providers.length ? (
      <div className="notice">
        Please setup a voucher server first (<a href="#/system_authservers.php">goto auth servers</a>)
      </div>
    ) : null}
    <section className="panel grid services-grid">
      <header className="panel-head">
        <div className="services-toolbar">
          <select aria-label="Voucher server" value={provider} onChange={(event) => setProvider(event.target.value)}>
            {!providers?.length ? <option value="">Nothing selected</option> : null}
            {(providers ?? []).map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
          <select aria-label="Voucher group" value={group} onChange={(event) => setGroup(event.target.value)}>
            {!groups.length ? <option value="">Nothing selected</option> : null}
            {groups.map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
          <button
            type="button"
            className="icon danger"
            title="Remove voucher group"
            aria-label="Remove voucher group"
            disabled={!group}
            onClick={() =>
              ask({
                title: `Remove voucher group "${group}" @ ${provider}`,
                text: "All vouchers within this group will be deleted",
                yes: "Yes",
                onYes: async () => {
                  await postJson(`${S}/voucher/drop_voucher_group/${encodeURIComponent(provider)}/${encodeURIComponent(group)}`);
                  loadGroups();
                },
              })
            }
          >
            <Trash2 size={15} />
          </button>
        </div>
        <div className="grow" />
        <label className="search-box">
          <Search size={15} />
          <input value={query} placeholder="Search" aria-label="Search vouchers" onChange={(event) => { setQuery(event.target.value); setPage(1); }} />
        </label>
      </header>
      <div className="table-wrap">
        <table>
          <thead>
            <tr>
              <th className="pick" />
              <th>Voucher</th>
              <th>Valid from</th>
              <th>Valid to</th>
              <th>Expires at</th>
              <th>State</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((voucher) => (
              <tr key={voucher.username}>
                <td className="pick">
                  <input type="checkbox" aria-label="Select voucher" checked={picked.includes(voucher.username)} onChange={() => setPicked((current) => (current.includes(voucher.username) ? current.filter((name) => name !== voucher.username) : [...current, voucher.username]))} />
                </td>
                <td className="mono">{voucher.username}</td>
                <td>{date(voucher.starttime)}</td>
                <td>{date(voucher.endtime)}</td>
                <td>{date(voucher.expirytime)}</td>
                <td>{voucher.state}</td>
              </tr>
            ))}
            {!shown.length ? (
              <tr>
                <td colSpan={6} className="empty">
                  No results found!
                </td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <footer className="grid-foot">
        <button
          type="button"
          className="btn"
          disabled={!picked.length}
          onClick={() =>
            ask({
              title: "Expire vouchers",
              text: "Expire all selected vouchers?",
              yes: "Yes",
              onYes: async () => {
                for (const username of picked) await postJson(`${S}/voucher/expire_voucher/${encodeURIComponent(provider)}`, { username });
                setPicked([]);
                loadVouchers();
              },
            })
          }
        >
          Expire selected vouchers
        </button>
        <button
          type="button"
          className="btn"
          disabled={!group}
          onClick={() =>
            ask({
              title: `Remove expired vouchers "${group}" @ ${provider}`,
              text: "All expired vouchers within this group will be deleted",
              yes: "Yes",
              onYes: async () => {
                const data = await postJson(`${S}/voucher/drop_expired_vouchers/${encodeURIComponent(provider)}/${encodeURIComponent(group)}`);
                toast(`${data?.count ?? 0} vouchers removed.`);
                loadGroups();
                loadVouchers();
              },
            })
          }
        >
          Drop expired vouchers
        </button>
        <button type="button" className="btn primary" disabled={!provider} onClick={() => setGenerating(true)}>
          Create vouchers
        </button>
        <div className="grow" />
        <span className="faint small">
          {found.length ? `Showing ${(current - 1) * Math.max(size, 0) + 1} to ${size > 0 ? Math.min(found.length, current * size) : found.length} of ${found.length} entries` : "0 entries"}
        </span>
        <select aria-label="Rows per page" value={size} onChange={(event) => { setSize(Number(event.target.value)); setPage(1); }}>
          {[50, 100, 200, 500, 1000, -1].map((n) => (
            <option key={n} value={n}>{n > 0 ? n : "All"}</option>
          ))}
        </select>
        <button type="button" className="icon" aria-label="Previous page" disabled={current <= 1} onClick={() => setPage(current - 1)}>
          <ChevronLeft size={16} />
        </button>
        <span className="small">{current} / {pages}</span>
        <button type="button" className="icon" aria-label="Next page" disabled={current >= pages} onClick={() => setPage(current + 1)}>
          <ChevronRight size={16} />
        </button>
      </footer>
      {generating ? <Generate provider={provider} onClose={() => setGenerating(false)} onDone={() => { setGenerating(false); loadGroups(); }} /> : null}
      {confirmNode}
    </section>
    </>
  );
}

export const PortalLog = () => <LogView scope="portalauth" />;
