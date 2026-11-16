// VPN pages ported from the PHP GUI (OpenVPN, IPsec, WireGuard).
//
// pages: OPNsense menu URL -> { feature, parts }. Entries here override
//   ui/src/pages.js. A part may be a string (see pages.js) or an object
//   { type, ... }: "form" with { form }, "grid" with { spec }, "read" with
//   { read }, or the name of a component in `parts` below.
// parts: component name -> React component, rendered as <Component {...part} feature={feature} />.
//
// Every page follows its 26.7 volt: the same grids (columns from the form
// XML grid_view), dialogs, tabs, buttons and API calls.

import { urlHash } from "../lib/router.js";
import { useEffect, useState } from "react";
import QRCode from "qrcode";
import { Ban, Link2, Link2Off, Play, RotateCw, Square } from "lucide-react";
import { Switch, useToast } from "../components/ui.jsx";
import { failure, getJson, postJson } from "../lib/api.js";
import { useView } from "../lib/view.js";
import {
  ApplyButton, FieldList, GenerateButton, LogView, MvcForm, MvcGrid, RecordGrid, ServiceControl, formFields, gridColumns, mapForm,
} from "./vpn/mvc.jsx";
import { IpsecTunnels, LegacyEditorGone } from "./vpn/tunnels.jsx";

function InnerTabs({ tabs, active, onChange }) {
  return (
    <nav className="tabs vpn-subtabs" aria-label="Page sections">
      {tabs.map(([id, label]) => (
        <a key={id} href="#" aria-current={id === active ? "page" : undefined} onClick={(event) => { event.preventDefault(); onChange(id); }}>
          {label}
        </a>
      ))}
    </nav>
  );
}

/** A tab pane that stays mounted while hidden, like bootstrap tab panes (their grids load with the page). */
const Pane = ({ show, children }) => <div className="vpn-pane" hidden={!show}>{children}</div>;

const hasClass = (field, name) => String(field.style ?? "").split(/\s+/).includes(name);

// ---------------- OpenVPN ----------------

/** instances.volt: rows with class "role" show for role_<role> or role_<role>_<dev_type>. */
const instanceVisible = (field, values) => {
  if (!hasClass(field, "role")) return true;
  const role = values["instance.role"];
  const dev = values["instance.dev_type"];
  return hasClass(field, `role_${role}`) || hasClass(field, `role_${role}_${dev}`);
};

const genKey = (type, target) => (values, setValue) => (
  <GenerateButton
    title={type === "auth-token" ? "Generate new auth-token." : "Generate new."}
    onClick={async () => {
      const kind = type ?? { auth: "tls-auth", crypt: "tls-crypt", "crypt-v2": "tls-crypt-v2-server" }[values["statickey.mode"]];
      const data = await getJson(`/api/openvpn/instances/gen_key/${kind}`);
      if (data?.result === "ok") setValue(target, data.key);
    }}
  />
);

function OpenVpnInstances() {
  const [tab, setTab] = useState("instances");
  const tunnel = (row) => [row.server, row.server_ipv6].filter(Boolean).join(", ");
  const columns = gridColumns("OpenVPN/dialogInstance").map((column) => (column.formatter === "tunnel" ? { ...column, render: tunnel } : column));
  return (
    <>
      <InnerTabs tabs={[["instances", "Instances"], ["statickeys", "Static Keys"]]} active={tab} onChange={setTab} />
      <Pane show={tab === "instances"}>
        <MvcGrid
          search="/api/openvpn/instances/search"
          get="/api/openvpn/instances/get"
          set="/api/openvpn/instances/set"
          add="/api/openvpn/instances/add"
          del="/api/openvpn/instances/del"
          toggle="/api/openvpn/instances/toggle"
          recordKey="instance"
          form="OpenVPN/dialogInstance"
          columns={columns}
          noun="instance"
          selection={false}
          visible={instanceVisible}
          extras={{ "instance.auth-gen-token-secret": genKey("auth-token", "instance.auth-gen-token-secret") }}
        />
      </Pane>
      <Pane show={tab === "statickeys"}>
        <MvcGrid
          search="/api/openvpn/instances/search_static_key"
          get="/api/openvpn/instances/get_static_key"
          set="/api/openvpn/instances/set_static_key"
          add="/api/openvpn/instances/add_static_key"
          del="/api/openvpn/instances/del_static_key"
          recordKey="statickey"
          form="OpenVPN/dialogStaticKey"
          noun="static key"
          extras={{ "statickey.mode": genKey(null, "statickey.key") }}
        />
      </Pane>
      <ApplyButton url="/api/openvpn/service/reconfigure" />
    </>
  );
}

function OpenVpnOverrides() {
  const tunnel = (row) => [row.tunnel_network, row.tunnel_networkv6].filter(Boolean).join(", ");
  const columns = gridColumns("OpenVPN/dialogCSO").map((column) => (column.formatter === "tunnel" ? { ...column, render: tunnel } : column));
  return (
    <>
      <InnerTabs tabs={[["cso", "Overwrites"]]} active="cso" onChange={() => {}} />
      <MvcGrid
        search="/api/openvpn/client_overwrites/search"
        get="/api/openvpn/client_overwrites/get"
        set="/api/openvpn/client_overwrites/set"
        add="/api/openvpn/client_overwrites/add"
        del="/api/openvpn/client_overwrites/del"
        toggle="/api/openvpn/client_overwrites/toggle"
        recordKey="cso"
        form="OpenVPN/dialogCSO"
        columns={columns}
        noun="override"
        selection={false}
      />
    </>
  );
}

function saveBase64(name, type, content) {
  const bytes = Uint8Array.from(atob(content), (ch) => ch.charCodeAt(0));
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([bytes], { type: type || "application/octet-stream" }));
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

/** export.volt: provider (server) + template + options form, then an accounts table to download from. */
function OpenVpnExport() {
  const toast = useToast();
  const view = useView();
  const fields = formFields("OpenVPN/export_options");
  const [providers, setProviders] = useState(null);
  const [templates, setTemplates] = useState({});
  const [server, setServer] = useState("");
  const [values, setValues] = useState({});
  const [accounts, setAccounts] = useState({});
  const [errors, setErrors] = useState({});
  const [phrase, setPhrase] = useState("");
  useEffect(() => {
    getJson("/api/openvpn/export/providers").then((data) => {
      const list = data && !Array.isArray(data) ? data : {};
      setProviders(list);
      setServer(Object.keys(list)[0] ?? "");
    });
    getJson("/api/openvpn/export/templates").then((data) => setTemplates(data ?? {}));
  }, []);
  useEffect(() => {
    const provider = providers?.[server];
    if (!provider) return;
    const next = {};
    for (const field of fields) {
      if (!field.id) continue;
      const key = field.id.split(".")[1];
      next[field.id] = provider[key] == null ? "" : String(provider[key]);
    }
    next["openvpn_export.servers"] = server;
    if (!next["openvpn_export.template"]) next["openvpn_export.template"] = Object.keys(templates)[0] ?? "";
    setValues(next);
    getJson(`/api/openvpn/export/accounts/${server}`).then((data) => setAccounts(data ?? {}));
  }, [server, providers, templates]);
  // export.volt fills the template list on load, so its first entry is selected even
  // when there is no server to export (the effect above then never runs).
  const firstTemplate = Object.keys(templates)[0] ?? "";
  const pickedTemplate = values["openvpn_export.template"];
  useEffect(() => {
    if (!pickedTemplate && firstTemplate) setValues((current) => ({ ...current, "openvpn_export.template": firstTemplate }));
  }, [pickedTemplate, firstTemplate]);
  const template = templates[values["openvpn_export.template"]];
  const options = {
    "openvpn_export.servers": Object.entries(providers ?? {}).map(([key, item]) => ({ key, label: item.name, selected: key === server })),
    "openvpn_export.template": Object.entries(templates).map(([key, item]) => ({ key, label: item.name, selected: key === values["openvpn_export.template"] })),
  };
  const visible = (field) => !hasClass(field, "export_option") || !template || template.supportedOptions?.includes(field.id.split(".")[1]);
  async function download(certref) {
    const body = { openvpn_export: {} };
    for (const [id, value] of Object.entries(values)) if (id !== "openvpn_export.servers") body.openvpn_export[id.split(".")[1]] = value;
    const response = await postJson(`/api/openvpn/export/download/${server}${certref ? `/${certref}` : ""}`, body);
    setErrors(response?.validations ?? {});
    if (response?.content) saveBase64(response.filename, response.filetype, response.content);
    else toast(failure(response, "Export failed."), "bad");
  }
  if (providers === null) return <section className="panel"><p className="faint pad">Loading…</p></section>;
  const rows = Object.entries(accounts).filter(([, item]) => !phrase || `${item.description} ${item.users.join(" ")}`.toLowerCase().includes(phrase.toLowerCase()));
  return (
    <>
      <section className="panel settings vpn-form">
        <div className="vpn-form-body">
          <FieldList
            fields={fields}
            values={values}
            options={options}
            setValue={(id, value) => (id === "openvpn_export.servers" ? setServer(value) : setValues((current) => ({ ...current, [id]: value })))}
            errors={errors}
            advanced={view.advanced}
            fullHelp={view.fullHelp}
            visible={visible}
          />
        </div>
      </section>
      <section className="panel grid">
        <header className="panel-head">
          <h2>Accounts / certificates</h2>
          <div className="grow" />
          <label className="search-box"><input value={phrase} placeholder="Search" onChange={(event) => setPhrase(event.target.value)} /></label>
        </header>
        <div className="table-wrap">
          <table>
            <thead>
              <tr><th>Certificate</th><th>Linked user</th><th className="actions" /></tr>
            </thead>
            <tbody>
              {rows.map(([certref, item]) => (
                <tr key={certref || "none"}>
                  <td>{item.description}</td>
                  <td>{item.users.join(", ")}</td>
                  <td className="actions"><button type="button" className="btn" disabled={!server} onClick={() => download(certref)}>Download</button></td>
                </tr>
              ))}
              {!rows.length ? <tr><td colSpan={3} className="empty">No results found!</td></tr> : null}
            </tbody>
          </table>
        </div>
      </section>
    </>
  );
}

function OpenVpnStatus() {
  // status.volt: initialSearchPhrase: getUrlHash('search').
  const [initialSearch] = useState(() => urlHash("search") || "");
  const toast = useToast();
  const [tab, setTab] = useState("sessions");
  const [types, setTypes] = useState([]);
  const [refresh, setRefresh] = useState(0);
  const request = types.length ? { type: types } : {};
  const typeFilter = (
    <label className="inline-field">
      Filter type
      <select multiple value={types} onChange={(event) => setTypes([...event.target.selectedOptions].map((option) => option.value))} size={2}>
        <option value="server">Server</option>
        <option value="client">Client</option>
      </select>
    </label>
  );
  const sessions = [
    { id: "id", label: "ID", visible: false },
    { id: "type", label: "Type" },
    { id: "description", label: "Description" },
    { id: "common_name", label: "Common Name" },
    { id: "username", label: "Username" },
    { id: "real_address", label: "Real Address" },
    { id: "virtual_address", label: "Virtual IPv4 Address" },
    { id: "virtual_ipv6_address", label: "Virtual IPv6 Address" },
    { id: "connected_since", label: "Connected Since" },
    { id: "bytes_sent", label: "Bytes Sent", formatter: "bytes" },
    { id: "bytes_received", label: "Bytes Received", formatter: "bytes" },
    { id: "status", label: "Status" },
  ];
  const routes = [
    { id: "id", label: "ID", visible: false },
    { id: "type", label: "Type" },
    { id: "description", label: "Description" },
    { id: "common_name", label: "Common Name" },
    { id: "real_address", label: "Real Address" },
    { id: "virtual_address", label: "Target Network" },
    { id: "last_ref", label: "Last referenced" },
  ];
  const call = async (url, body) => {
    const response = await postJson(url, body ?? {});
    if (response?.result === "failed" || response?.status === "invalid") toast(failure(response, "Action failed."), "bad");
    setRefresh((value) => value + 1);
  };
  const actions = (row) => {
    if (row.is_client) {
      return (
        <button type="button" className="icon danger" title="Kill" aria-label="Kill" onClick={() => window.confirm("Kill this session?") && call("/api/openvpn/service/kill_session", { server_id: row.id.split("_")[0], session_id: row.real_address })}>
          <Ban size={15} />
        </button>
      );
    }
    const id = row.id;
    return (
      <>
        {row.status === "ok" || row.status === "connected" ? null : <button type="button" className="icon" title="Start" aria-label="Start" onClick={() => call(`/api/openvpn/service/start_service/${id}`)}><Play size={15} /></button>}
        <button type="button" className="icon" title="Restart" aria-label="Restart" onClick={() => call(`/api/openvpn/service/restart_service/${id}`)}><RotateCw size={15} /></button>
        <button type="button" className="icon" title="Stop" aria-label="Stop" onClick={() => call(`/api/openvpn/service/stop_service/${id}`)}><Square size={15} /></button>
      </>
    );
  };
  return (
    <>
      <InnerTabs tabs={[["sessions", "Sessions"], ["routes", "Routes"]]} active={tab} onChange={setTab} />
      <Pane show={tab === "sessions"}>
        <RecordGrid search="/api/openvpn/service/search_sessions" initialSearch={initialSearch} columns={sessions} request={request} refresh={refresh} header={typeFilter} rowActions={actions} noun="session" rowCount={50} />
      </Pane>
      <Pane show={tab === "routes"}>
        <RecordGrid search="/api/openvpn/service/search_routes" columns={routes} request={request} refresh={refresh} header={typeFilter} noun="route" rowCount={50} />
      </Pane>
    </>
  );
}

// ---------------- IPsec ----------------

function IpsecBar({ refresh }) {
  return (
    <div className="vpn-toolbar">
      <div className="grow" />
      <ServiceControl service="ipsec" refresh={refresh} />
    </div>
  );
}

function IpsecApply({ onDone }) {
  return <ApplyButton url="/api/ipsec/service/reconfigure" onDone={onDone} />;
}

function authVisible(prefix) {
  return (field, values) => !hasClass(field, `${prefix}_auth`) || hasClass(field, `${prefix}_auth_${values[`${prefix}.auth`]}`);
}

const LOCALS = [
  { id: "enabled", label: "Enabled", formatter: "rowtoggle", width: "6em" },
  { id: "id", label: "ID" },
  { id: "round", label: "Round" },
  { id: "auth", label: "Authentication" },
  { id: "description", label: "Description" },
];

/** The connection "tab" of connections.volt: the connection form and, once stored, its locals/remotes/children. */
function ConnectionEditor({ target, onClose }) {
  const toast = useToast();
  const view = useView();
  const fields = formFields("IPsec/dialogConnection");
  const [state, setState] = useState(null);
  const [exists, setExists] = useState(false);
  const [errors, setErrors] = useState({});
  const [advanced, setAdvanced] = useState(view.advanced);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    const url = target.uuid ? `/api/ipsec/connections/get_connection/${target.uuid}${target.copy ? "?fetchmode=copy" : ""}` : "/api/ipsec/connections/get_connection";
    getJson(url).then((data) => setState(mapForm(fields, data)));
  }, [target]);
  const uuid = state?.values["connection.uuid"];
  useEffect(() => {
    if (uuid) getJson(`/api/ipsec/connections/connection_exists/${uuid}`).then((data) => setExists(Boolean(data?.exists)));
  }, [uuid]);
  if (!state) return <section className="panel"><p className="faint pad">Loading…</p></section>;
  const setValue = (id, value) => setState((current) => ({ ...current, values: { ...current.values, [id]: value } }));
  async function save() {
    setBusy(true);
    const record = {};
    for (const [id, value] of Object.entries(state.values)) record[id.split(".").slice(1).join(".")] = value;
    const response = await postJson("/api/ipsec/connections/set_connection", { connection: record });
    setBusy(false);
    if (response?.result !== "saved") {
      setErrors(response?.validations ?? {});
      toast(failure(response, "Save failed."), "bad");
      return;
    }
    setErrors({});
    toast("Connection saved.");
    setExists(true);
  }
  const sub = (kind, title, extra) => (
    <MvcGrid
      title={title}
      search={`/api/ipsec/connections/search_${kind}`}
      get={`/api/ipsec/connections/get_${kind}`}
      set={`/api/ipsec/connections/set_${kind}`}
      add={`/api/ipsec/connections/add_${kind}`}
      del={`/api/ipsec/connections/del_${kind}`}
      toggle={`/api/ipsec/connections/toggle_${kind}`}
      recordKey={kind}
      form={`IPsec/dialog${kind[0].toUpperCase()}${kind.slice(1)}`}
      request={{ connection: uuid }}
      noun={kind}
      searchable={false}
      selection={kind === "child"}
      copy={false}
      {...extra}
    />
  );
  const getWith = (kind) => `/api/ipsec/connections/get_${kind}`;
  return (
    <>
      <section className="panel settings vpn-form">
        <header className="panel-head">
          <h2>Connections: {state.values["connection.description"] || "[new]"}</h2>
          <div className="grow" />
          <label className="inline-switch"><Switch checked={advanced} label="Advanced mode" onChange={setAdvanced} /> Advanced mode</label>
        </header>
        <div className="vpn-form-body">
          <FieldList fields={fields} values={state.values} options={state.options} setValue={setValue} errors={errors} advanced={advanced} fullHelp={view.fullHelp} />
        </div>
        <div className="savebar">
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="button" className="btn primary" disabled={busy} onClick={save}>Save</button>
        </div>
      </section>
      {exists ? (
        <>
          <div className="vpn-split">
            {sub("local", "Local Authentication", { columns: LOCALS, visible: authVisible("local"), get: getWith("local") })}
            {sub("remote", "Remote Authentication", { columns: LOCALS, visible: authVisible("remote") })}
          </div>
          {sub("child", "Children", {
            columns: [
              { id: "enabled", label: "Enabled", formatter: "rowtoggle", width: "6em" },
              { id: "description", label: "Description" },
              { id: "local_ts", label: "Local Nets" },
              { id: "remote_ts", label: "Remote Nets" },
            ],
          })}
        </>
      ) : null}
    </>
  );
}

function IpsecConnections() {
  const [tab, setTab] = useState("connections");
  const [editing, setEditing] = useState(null);
  const [enabled, setEnabled] = useState(null);
  const [refresh, setRefresh] = useState(0);
  useEffect(() => {
    getJson("/api/ipsec/connections/is_enabled").then((data) => setEnabled(data?.enabled === true));
    // connections.volt binds the locals/remotes/children grids on page load, before any
    // connection is open, so they first search with an empty connection.
    for (const kind of ["local", "remote", "child"]) {
      postJson(`/api/ipsec/connections/search_${kind}`, { current: 1, sort: {}, rowCount: kind === "child" ? 50 : null, connection: "" }).catch(() => null);
    }
  }, []);
  const flip = async (next) => {
    setEnabled(next);
    await postJson(`/api/ipsec/connections/toggle/${next ? "1" : "0"}`, {});
  };
  const tabs = [["connections", "Connections"], ...(editing ? [["edit", "Connections: edit"]] : []), ["pools", "Pools"]];
  return (
    <>
      <IpsecBar refresh={refresh} />
      <InnerTabs tabs={tabs} active={editing ? "edit" : tab} onChange={(next) => { if (next !== "edit") setEditing(null); setTab(next); }} />
      {editing ? (
        <ConnectionEditor target={editing} onClose={() => setEditing(null)} />
      ) : null}
      <Pane show={!editing && tab === "connections"}>
          <MvcGrid
            search="/api/ipsec/connections/search_connection"
            get="/api/ipsec/connections/get_connection"
            set="/api/ipsec/connections/set_connection"
            add="/api/ipsec/connections/set_connection"
            del="/api/ipsec/connections/del_connection"
            toggle="/api/ipsec/connections/toggle_connection"
            recordKey="connection"
            noun="connection"
            columns={[
              { id: "enabled", label: "Enabled", formatter: "rowtoggle", width: "6em" },
              { id: "description", label: "Description" },
              { id: "local_addrs", label: "Local" },
              { id: "remote_addrs", label: "Remote" },
              { id: "local_ts", label: "Local Nets" },
              { id: "remote_ts", label: "Remote Nets" },
            ]}
            onEdit={(target) => setEditing(target)}
          />
          <section className="panel pad">
            <label className="inline-switch">
              <Switch checked={Boolean(enabled)} label="Enable IPsec" disabled={enabled === null} onChange={flip} /> <strong>Enable IPsec</strong>
            </label>
          </section>
      </Pane>
      <Pane show={!editing && tab === "pools"}>
        <MvcGrid
          search="/api/ipsec/pools/search"
          get="/api/ipsec/pools/get"
          set="/api/ipsec/pools/set"
          add="/api/ipsec/pools/add"
          del="/api/ipsec/pools/del"
          toggle="/api/ipsec/pools/toggle"
          recordKey="pool"
          form="IPsec/dialogPool"
          noun="pool"
          columns={[{ id: "enabled", label: "Enabled", formatter: "rowtoggle", width: "6em" }, { id: "name", label: "Name" }]}
        />
      </Pane>
      <IpsecApply onDone={() => { setEditing(null); setRefresh((value) => value + 1); }} />
    </>
  );
}

function IpsecSimpleGrid({ spec }) {
  const [refresh, setRefresh] = useState(0);
  return (
    <>
      <IpsecBar refresh={refresh} />
      <MvcGrid {...spec} />
      <IpsecApply onDone={() => setRefresh((value) => value + 1)} />
    </>
  );
}

function IpsecPsk() {
  return (
    <IpsecSimpleGrid
      spec={{
        search: "/api/ipsec/pre_shared_keys/search_item",
        get: "/api/ipsec/pre_shared_keys/get_item",
        set: "/api/ipsec/pre_shared_keys/set_item",
        add: "/api/ipsec/pre_shared_keys/add_item",
        del: "/api/ipsec/pre_shared_keys/del_item",
        recordKey: "preSharedKey",
        form: "IPsec/dialogPSK",
        noun: "pre-shared key",
      }}
    />
  );
}

function KeySize({ values, onGenerate }) {
  const type = values["keyPair.keyType"];
  const sizes = type === "rsa" ? ["1024", "2048", "3072", "4096", "8192"] : ["256", "384", "521"];
  const [size, setSize] = useState(type === "rsa" ? "2048" : "384");
  useEffect(() => setSize(type === "rsa" ? "2048" : "384"), [type]);
  return (
    <>
      <select aria-label="Key size" value={size} onChange={(event) => setSize(event.target.value)} style={{ width: "100px" }}>
        {sizes.map((value) => <option key={value} value={value}>{value}</option>)}
      </select>
      <GenerateButton title="Generate new." onClick={() => onGenerate(type, size)} />
    </>
  );
}

function IpsecKeyPairs() {
  const toast = useToast();
  return (
    <IpsecSimpleGrid
      spec={{
        search: "/api/ipsec/key_pairs/search_item",
        get: "/api/ipsec/key_pairs/get_item",
        set: "/api/ipsec/key_pairs/set_item",
        add: "/api/ipsec/key_pairs/add_item",
        del: "/api/ipsec/key_pairs/del_item",
        recordKey: "keyPair",
        form: "IPsec/dialogKeyPair",
        noun: "key pair",
        extras: {
          "keyPair.keyType": (values, setValue) => (
            <KeySize
              values={values}
              onGenerate={async (type, size) => {
                const data = await getJson(`/api/ipsec/key_pairs/gen_key_pair/${type}/${size}`);
                if (data?.status === "ok") {
                  setValue("keyPair.publicKey", data.pubkey);
                  setValue("keyPair.privateKey", data.privkey);
                } else toast(failure(data, "Key generation failed."), "bad");
              }}
            />
          ),
        },
      }}
    />
  );
}

function Swanctl() {
  const [data, setData] = useState(null);
  useEffect(() => {
    getJson("/api/ipsec/connections/swanctl").then(setData);
  }, []);
  const download = () => {
    if (!window.confirm("The file you are about to download may contain sensitive data. Please handle it with care.")) return;
    const link = document.createElement("a");
    link.href = URL.createObjectURL(new Blob([data?.content ?? ""], { type: "text/plain" }));
    link.download = "swanctl.conf";
    link.click();
  };
  return (
    <>
      <pre className="vpn-pre">{data ? (data.status === "success" ? data.content : data.message) : "Loading…"}</pre>
      <div className="savebar"><button type="button" className="btn" disabled={data?.status !== "success"} onClick={download}>Download</button></div>
    </>
  );
}

function IpsecSettings() {
  const [refresh, setRefresh] = useState(0);
  return (
    <>
      <IpsecBar refresh={refresh} />
      <MvcForm
        form="IPsec/settings"
        get="/api/ipsec/settings/get"
        set="/api/ipsec/settings/set"
        root="ipsec"
        apply="/api/ipsec/service/reconfigure"
        hideSave
        tabs={[{ id: "config_tab", label: "swanctl.conf", render: () => <Swanctl /> }]}
        onSaved={() => setRefresh((value) => value + 1)}
      />
    </>
  );
}

function IpsecSessions() {
  // sessions.volt: initialSearchPhrase: getUrlHash('search') (phase 1 grid).
  const [initialSearch] = useState(() => urlHash("search") || "");
  const toast = useToast();
  const [selected, setSelected] = useState(null);
  const [refresh, setRefresh] = useState(0);
  const phase1 = [
    { id: "name", label: "ID", visible: false },
    { id: "connected", label: "Status", render: (row) => (row.connected ? <span className="vpn-online">Connected</span> : <span className="vpn-offline">Disconnected</span>) },
    { id: "phase1desc", label: "Connection", render: (row) => <a href="#" onClick={(event) => { event.preventDefault(); setSelected(row.name); }}>{row.phase1desc ?? row.name}</a> },
    { id: "version", label: "Version" },
    { id: "local-id", label: "Local ID" },
    { id: "local-addrs", label: "Local IP" },
    { id: "remote-id", label: "Remote ID" },
    { id: "remote-addrs", label: "Remote IP" },
    { id: "install-time", label: "Time" },
    { id: "bytes-in", label: "Bytes in", formatter: "bytes" },
    { id: "bytes-out", label: "Bytes out", formatter: "bytes" },
    { id: "local-class", label: "Local Auth", visible: false },
    { id: "remote-class", label: "Remote Auth", visible: false },
  ];
  const phase2 = [
    { id: "name", label: "ID", visible: false },
    { id: "local-ts", label: "Local subnets" },
    { id: "spi-in", label: "spi-in" },
    { id: "spi-out", label: "spi-out" },
    { id: "remote-ts", label: "Remote subnets" },
    { id: "state", label: "State" },
    { id: "install-time", label: "Time" },
    { id: "bytes-in", label: "Bytes in", formatter: "bytes" },
    { id: "bytes-out", label: "Bytes out", formatter: "bytes" },
  ];
  const act = async (verb, row) => {
    const response = await postJson(`/api/ipsec/sessions/${verb}/${row.name}`, {});
    if (response?.result !== "ok") toast(failure(response, `${verb} failed.`), "bad");
    setRefresh((value) => value + 1);
  };
  return (
    <>
      <IpsecBar refresh={refresh} />
      <RecordGrid
        title="Phase 1"
        search="/api/ipsec/sessions/search_phase1"
        initialSearch={initialSearch}
        columns={phase1}
        refresh={refresh}
        noun="session"
        rowActions={(row) => (
          <>
            {row.connected ? (
              <button type="button" className="icon" title="Disconnect" aria-label="Disconnect" onClick={() => act("disconnect", row)}><Link2Off size={15} /></button>
            ) : (
              <button type="button" className="icon" title="Connect" aria-label="Connect" onClick={() => act("connect", row)}><Link2 size={15} /></button>
            )}
            <a className="icon" title="Search Logs" aria-label="Search Logs" href={`#/ui/diagnostics/log/core/ipsec`}>⌕</a>
          </>
        )}
      />
      <Pane show={Boolean(selected)}>
        <RecordGrid title={`Phase 2: ${selected ?? ""}`} search="/api/ipsec/sessions/search_phase2" columns={phase2} request={{ id: selected ?? "" }} refresh={refresh} noun="child SA" />
      </Pane>
    </>
  );
}

function IpsecLeases() {
  const [pools, setPools] = useState([]);
  const [chosen, setChosen] = useState([]);
  useEffect(() => {
    getJson("/api/ipsec/leases/pools").then((data) => setPools(Array.isArray(data?.pools) ? data.pools : Object.keys(data?.pools ?? {})));
  }, []);
  return (
    <RecordGrid
      search="/api/ipsec/leases/search"
      request={chosen.length ? { pool: chosen } : {}}
      noun="lease"
      columns={[
        { id: "online", label: "Online", render: (row) => (row.online ? <span className="vpn-online">●</span> : <span className="vpn-offline">●</span>) },
        { id: "address", label: "Address" },
        { id: "pool", label: "Pool" },
        { id: "user", label: "User" },
      ]}
      header={
        <label className="inline-field">
          Pool
          <select multiple size={Math.min(4, Math.max(2, pools.length))} value={chosen} onChange={(event) => setChosen([...event.target.selectedOptions].map((option) => option.value))}>
            {pools.map((pool) => <option key={pool} value={pool}>{pool}</option>)}
          </select>
        </label>
      }
    />
  );
}

const tunnelInfo = (key, title) => (row) => (row[key] ? <span title={`${title}: ${row[key === "ikeid" ? "phase1desc" : "phase2desc"] ?? ""}`}>{row[key]}</span> : "");

function dropAction(url, toast, reload) {
  return (row) => (
    <button
      type="button"
      className="icon danger"
      title="Drop"
      aria-label="Drop"
      onClick={async () => {
        if (!window.confirm("Drop this entry?")) return;
        const response = await postJson(`${url}/${row.id}`, {});
        if (response?.result !== "ok") toast(failure(response, "Drop failed."), "bad");
        reload();
      }}
    >
      <Ban size={15} />
    </button>
  );
}

function IpsecSad() {
  const toast = useToast();
  const [refresh, setRefresh] = useState(0);
  return (
    <RecordGrid
      search="/api/ipsec/sad/search"
      refresh={refresh}
      noun="security association"
      rowActions={dropAction("/api/ipsec/sad/delete", toast, () => setRefresh((value) => value + 1))}
      columns={[
        { id: "id", label: "ID", visible: false },
        { id: "src", label: "Source" },
        { id: "dst", label: "Destination" },
        { id: "satype", label: "Protocol" },
        { id: "state", label: "State", visible: false },
        { id: "replay", label: "Replay", visible: false },
        { id: "spi", label: "SPI" },
        { id: "alg_enc", label: "Enc. alg." },
        { id: "alg_auth", label: "Auth. alg." },
        { id: "addtime_created", label: "Created" },
        { id: "bytes_current", label: "Bytes" },
        { id: "ikeid", label: "Ikeid", render: tunnelInfo("ikeid", "Tunnel phase 1 definition") },
        { id: "reqid", label: "Reqid", render: tunnelInfo("reqid", "Tunnel phase 2 definition") },
      ]}
    />
  );
}

function IpsecSpd() {
  const toast = useToast();
  const [tab, setTab] = useState("installed");
  const [refresh, setRefresh] = useState(0);
  return (
    <>
      <IpsecBar refresh={refresh} />
      <InnerTabs tabs={[["installed", "Installed"], ["manual", "Manual"]]} active={tab} onChange={setTab} />
      <Pane show={tab === "installed"}>
        <RecordGrid
          search="/api/ipsec/spd/search"
          refresh={refresh}
          noun="policy"
          rowActions={dropAction("/api/ipsec/spd/delete", toast, () => setRefresh((value) => value + 1))}
          columns={[
            { id: "id", label: "ID", visible: false },
            { id: "dir", label: "Dir", render: (row) => (row.dir === "out" ? "out" : row.dir === "in" ? "in" : row.dir ?? "") },
            { id: "src", label: "Source" },
            { id: "dst", label: "Destination" },
            { id: "upperspec", label: "Upperspec", visible: false },
            { id: "type", label: "Type", visible: false },
            { id: "src-dst", label: "Tunnel endpoints", render: (row) => (row["src-dst"] ? String(row["src-dst"]).replace("-", " → ") : "") },
            { id: "level", label: "Level", visible: false },
            { id: "ikeid", label: "Ikeid", render: tunnelInfo("ikeid", "Tunnel phase 1 definition") },
            { id: "reqid", label: "Reqid", render: tunnelInfo("reqid", "Tunnel phase 2 definition") },
            { id: "proto", label: "Protocol" },
            { id: "mode", label: "Mode", visible: false },
          ]}
        />
      </Pane>
      <Pane show={tab === "manual"}>
          <MvcGrid
            search="/api/ipsec/manual_spd/search"
            get="/api/ipsec/manual_spd/get"
            set="/api/ipsec/manual_spd/set"
            add="/api/ipsec/manual_spd/add"
            del="/api/ipsec/manual_spd/del"
            toggle="/api/ipsec/manual_spd/toggle"
            recordKey="spd"
            form="IPsec/dialogSPD"
            noun="manual SPD"
          />
          <IpsecApply onDone={() => setRefresh((value) => value + 1)} />
      </Pane>
    </>
  );
}

function IpsecVti() {
  return (
    <IpsecSimpleGrid
      spec={{
        search: "/api/ipsec/vti/search",
        get: "/api/ipsec/vti/get",
        set: "/api/ipsec/vti/set",
        add: "/api/ipsec/vti/add",
        del: "/api/ipsec/vti/del",
        toggle: "/api/ipsec/vti/toggle",
        recordKey: "vti",
        form: "IPsec/dialogVTI",
        noun: "virtual tunnel interface",
      }}
    />
  );
}

// ---------------- WireGuard ----------------

function WireguardGeneral({ children }) {
  const [saver, setSaver] = useState(0);
  return (
    <>
      {children}
      <MvcForm form="Wireguard/general" get="/api/wireguard/general/get" set="/api/wireguard/general/set" root="general" apply="/api/wireguard/service/reconfigure" hideSave refresh={saver} onSaved={() => setSaver((value) => value + 1)} />
    </>
  );
}

const keypair = (values, setValue) => (
  <GenerateButton
    title="Generate new keypair."
    onClick={async () => {
      const data = await getJson("/api/wireguard/server/key_pair");
      if (data?.status === "ok") {
        setValue("server.pubkey", data.pubkey);
        setValue("server.privkey", data.privkey);
      }
    }}
  />
);

const psk = (target) => (values, setValue) => (
  <GenerateButton
    title="Generate new psk."
    onClick={async () => {
      const data = await getJson("/api/wireguard/client/psk");
      if (data?.status === "ok") setValue(target, data.psk);
    }}
  />
);

function WireguardInstances() {
  return (
    <MvcGrid
        search="/api/wireguard/server/search_server"
        get="/api/wireguard/server/get_server"
        set="/api/wireguard/server/set_server"
        add="/api/wireguard/server/add_server"
        del="/api/wireguard/server/del_server"
        toggle="/api/wireguard/server/toggle_server"
        recordKey="server"
        form="Wireguard/dialogEditWireguardServer"
        noun="instance"
        extras={{ "server.pubkey": keypair }}
      />
  );
}

function WireguardPeers() {
  // general.volt: the peers grid has initialSearchPhrase: getUrlHash('search').
  const [initialSearch] = useState(() => urlHash("search") || "");
  const [servers, setServers] = useState([]);
  const [filter, setFilter] = useState([]);
  useEffect(() => {
    getJson("/api/wireguard/client/list_servers").then((data) => setServers(data?.rows ?? []));
  }, []);
  return (
      <MvcGrid
        search="/api/wireguard/client/search_client"
        initialSearch={initialSearch}
        get="/api/wireguard/client/get_client"
        set="/api/wireguard/client/set_client"
        add="/api/wireguard/client/add_client"
        del="/api/wireguard/client/del_client"
        toggle="/api/wireguard/client/toggle_client"
        recordKey="client"
        form="Wireguard/dialogEditWireguardClient"
        noun="peer"
        request={filter.length ? { servers: filter } : {}}
        extras={{ "client.psk": psk("client.psk") }}
        header={
          <label className="inline-field">
            Instances
            <select multiple size={Math.min(4, Math.max(2, servers.length))} value={filter} onChange={(event) => setFilter([...event.target.selectedOptions].map((option) => option.value))}>
              {servers.map((server) => <option key={server.uuid} value={server.uuid}>{server.name}</option>)}
            </select>
          </label>
        }
      />
  );
}

function builderConfig(values, info) {
  const rows = ["[Interface]", `PrivateKey = ${values["configbuilder.privkey"] ?? ""}`];
  if (values["configbuilder.address"]) rows.push(`Address = ${values["configbuilder.address"]}`);
  if (values["configbuilder.peer_dns"]) rows.push(`DNS = ${values["configbuilder.peer_dns"]}`);
  if (info?.mtu) rows.push(`MTU = ${info.mtu}`);
  // general.volt: 'PublicKey = ' + $(...).data('pubkey'), which reads "undefined" until a
  // server's details have loaded.
  rows.push("", "[Peer]", `PublicKey = ${info?.pubkey}`);
  if (values["configbuilder.psk"]) rows.push(`PresharedKey = ${values["configbuilder.psk"]}`);
  rows.push(`Endpoint = ${values["configbuilder.endpoint"] ?? ""}`, `AllowedIPs = ${values["configbuilder.tunneladdress"] ?? ""}`);
  if (values["configbuilder.keepalive"]) rows.push(`PersistentKeepalive = ${values["configbuilder.keepalive"]}`);
  return rows.join("\n");
}

/** The "Peer generator" tab: builder defaults, a fresh key pair, server info, then add_client_builder. */
function PeerGenerator() {
  const toast = useToast();
  const view = useView();
  const fields = formFields("Wireguard/dialogConfigBuilder");
  const [state, setState] = useState(null);
  const [info, setInfo] = useState(null);
  const [errors, setErrors] = useState({});
  const [round, setRound] = useState(0);
  useEffect(() => {
    (async () => {
      const data = await getJson("/api/wireguard/client/get_client_builder");
      const mapped = mapForm(fields, data);
      const keys = await getJson("/api/wireguard/server/key_pair");
      if (keys?.status === "ok") {
        mapped.values["configbuilder.pubkey"] = keys.pubkey;
        mapped.values["configbuilder.privkey"] = keys.privkey;
      }
      mapped.values["configbuilder.tunneladdress"] = "0.0.0.0/0,::/0";
      // The select shows its first instance, and PHP's change handler asks for that instance's info.
      const first = mapped.options["configbuilder.servers"]?.find((option) => option.key);
      if (!mapped.values["configbuilder.servers"] && first) mapped.values["configbuilder.servers"] = first.key;
      let serverInfo = null;
      {
        // The change handler asks with the select's value, which jQuery reports as null without instances.
        const data = await getJson(`/api/wireguard/client/get_server_info/${mapped.values["configbuilder.servers"] || "null"}`);
        if (data?.status === "ok") {
          serverInfo = data;
          Object.assign(mapped.values, { "configbuilder.address": data.address, "configbuilder.peer_dns": data.peer_dns, "configbuilder.endpoint": data.endpoint });
        }
      }
      setInfo(serverInfo);
      setErrors({});
      setState(mapped);
    })();
  }, [round]);
  if (!state) return <section className="panel"><p className="faint pad">Loading…</p></section>;
  const setValue = async (id, value) => {
    setState((current) => ({ ...current, values: { ...current.values, [id]: value } }));
    if (id === "configbuilder.servers" && value) {
      const data = await getJson(`/api/wireguard/client/get_server_info/${value}`);
      if (data?.status === "ok") {
        setInfo(data);
        setState((current) => ({
          ...current,
          values: { ...current.values, "configbuilder.address": data.address, "configbuilder.peer_dns": data.peer_dns, "configbuilder.endpoint": data.endpoint },
        }));
      }
    }
  };
  const values = { ...state.values, "configbuilder.output": builderConfig(state.values, info) };
  async function store() {
    const server = values["configbuilder.servers"];
    const peer = {
      configbuilder: {
        enabled: "1",
        name: values["configbuilder.name"],
        pubkey: values["configbuilder.pubkey"],
        psk: values["configbuilder.psk"],
        tunneladdress: values["configbuilder.address"],
        keepalive: values["configbuilder.keepalive"],
        server,
        endpoint: values["configbuilder.endpoint"],
      },
    };
    const response = await postJson("/api/wireguard/client/add_client_builder", peer);
    if (response?.validations) {
      const mapped = { ...response.validations };
      if (mapped["configbuilder.tunneladdress"]) {
        mapped["configbuilder.address"] = mapped["configbuilder.tunneladdress"];
        delete mapped["configbuilder.tunneladdress"];
      }
      setErrors(mapped);
      return;
    }
    if (response?.result !== "saved") {
      toast(failure(response, "Save failed."), "bad");
      return;
    }
    if (info && (values["configbuilder.endpoint"] !== info.endpoint || values["configbuilder.peer_dns"] !== info.peer_dns)) {
      await postJson(`/api/wireguard/server/set_server/${server}`, { server: { endpoint: values["configbuilder.endpoint"], peer_dns: values["configbuilder.peer_dns"] } });
    }
    toast("Peer stored.");
    setRound((value) => value + 1);
  }
  const extras = {
    "configbuilder.psk": psk("configbuilder.psk"),
    "configbuilder.output": (current) => <ConfigQr text={current["configbuilder.output"] ?? ""} />,
    "configbuilder.store_btn": () => <button type="button" className="btn primary" onClick={store}>Store and generate next</button>,
  };
  return (
      <section className="panel settings vpn-form">
        <div className="vpn-form-body">
          <FieldList
            fields={fields.map((field) => (field.id === "configbuilder.output" ? { ...field, type: "textbox" } : field))}
            values={values}
            options={state.options}
            setValue={setValue}
            errors={errors}
            advanced={view.advanced}
            fullHelp={view.fullHelp}
            extras={extras}
          />
        </div>
      </section>
  );
}

/** The configbuilder output's QR code, as general.volt draws it next to the config. */
function ConfigQr({ text }) {
  const [image, setImage] = useState("");
  useEffect(() => {
    let live = true;
    QRCode.toDataURL(text, { margin: 1, width: 232 }).then((url) => live && setImage(url)).catch(() => live && setImage(""));
    return () => {
      live = false;
    };
  }, [text]);
  return image ? <img className="vpn-qr" src={image} alt="Config QR code" /> : null;
}

/**
 * general.volt is one page with three tabs: both grids, the general form and the
 * peer list filter load with the page; the peer generator loads when its tab shows.
 */
function WireguardPage({ tab }) {
  return (
    <WireguardGeneral>
      <Pane show={tab === "instances"}><WireguardInstances /></Pane>
      <Pane show={tab === "peers"}><WireguardPeers /></Pane>
      {tab === "configbuilder" ? <PeerGenerator /> : null}
    </WireguardGeneral>
  );
}

function WireguardStatus() {
  const [types, setTypes] = useState([]);
  const status = (row) => {
    if (row.type !== "peer") return "";
    const label = { online: "Online", stale: "Stale", offline: "Offline" }[row["peer-status"]] ?? row["peer-status"];
    return <span className={`vpn-${row["peer-status"]}`}>{label}</span>;
  };
  const seconds = (value) => (value == null ? "" : `${value}s`);
  return (
    <RecordGrid
      search="/api/wireguard/service/show"
      request={types.length ? { type: types } : {}}
      noun="entry"
      header={
        <label className="inline-field">
          Type
          <select multiple size={2} value={types} onChange={(event) => setTypes([...event.target.selectedOptions].map((option) => option.value))}>
            <option value="interface">Instance</option>
            <option value="peer">Peer</option>
          </select>
        </label>
      }
      columns={[
        { id: "status", label: "Status", render: status },
        { id: "if", label: "Device" },
        { id: "type", label: "Type" },
        { id: "public-key", label: "Public key", visible: false },
        { id: "name", label: "Name" },
        { id: "endpoint", label: "Port / Endpoint", render: (row) => row.endpoint ?? row["listen-port"] ?? "" },
        { id: "latest-handshake-epoch", label: "Handshake", visible: false },
        { id: "latest-handshake-age", label: "Handshake Age", render: (row) => seconds(row["latest-handshake-age"]) },
        { id: "transfer-tx", label: "Sent", formatter: "bytes" },
        { id: "transfer-rx", label: "Received", formatter: "bytes" },
      ]}
    />
  );
}

// ---------------- registry ----------------

const page = (type) => ({ feature: null, parts: [{ type }] });

export const pages = {
  "/ui/openvpn/instances": page("vpnOpenVpnInstances"),
  "/ui/openvpn/client_overwrites": page("vpnOpenVpnOverrides"),
  "/ui/openvpn/export": page("vpnOpenVpnExport"),
  "/ui/openvpn/status": page("vpnOpenVpnStatus"),
  "/ui/diagnostics/log/core/openvpn": { feature: null, parts: [{ type: "vpnLog", scope: "openvpn" }] },
  "/ui/ipsec/connections": page("vpnIpsecConnections"),
  "/ui/ipsec/pre_shared_keys": page("vpnIpsecPsk"),
  "/ui/ipsec/key_pairs": page("vpnIpsecKeyPairs"),
  "/ui/ipsec/connections/settings": page("vpnIpsecSettings"),
  "/ui/ipsec/sessions": page("vpnIpsecSessions"),
  "/ui/ipsec/leases": page("vpnIpsecLeases"),
  "/ui/ipsec/sad": page("vpnIpsecSad"),
  "/ui/ipsec/spd": page("vpnIpsecSpd"),
  "/ui/ipsec/vti": page("vpnIpsecVti"),
  // Not in the 26.7 menu: reached from the IPsecOverrideStatus notice and older bookmarks.
  "/ui/ipsec/tunnels": { ...page("vpnIpsecTunnels"), trail: ["VPN", "IPsec", "Tunnel Settings [legacy]"] },
  // Removed before 26.7 (core #8348): the reference GUI answers both with "Page not found".
  "/vpn_ipsec_phase1.php": { ...page("vpnLegacyEditorGone"), trail: ["Page not found"] },
  "/vpn_ipsec_phase2.php": { ...page("vpnLegacyEditorGone"), trail: ["Page not found"] },
  "/ui/diagnostics/log/core/ipsec": { feature: null, parts: [{ type: "vpnLog", scope: "ipsec", service: "ipsec" }] },
  "/ui/wireguard/general#instances": { feature: null, parts: [{ type: "vpnWireguard", tab: "instances" }] },
  "/ui/wireguard/general#peers": { feature: null, parts: [{ type: "vpnWireguard", tab: "peers" }] },
  "/ui/wireguard/general#configbuilder": { feature: null, parts: [{ type: "vpnWireguard", tab: "configbuilder" }] },
  "/ui/wireguard/diagnostics/": page("vpnWireguardStatus"),
  "/ui/diagnostics/log/core/wireguard": { feature: null, parts: [{ type: "vpnLog", scope: "wireguard" }] },
};

export const parts = {
  vpnOpenVpnInstances: OpenVpnInstances,
  vpnOpenVpnOverrides: OpenVpnOverrides,
  vpnOpenVpnExport: OpenVpnExport,
  vpnOpenVpnStatus: OpenVpnStatus,
  vpnIpsecConnections: IpsecConnections,
  vpnIpsecPsk: IpsecPsk,
  vpnIpsecKeyPairs: IpsecKeyPairs,
  vpnIpsecSettings: IpsecSettings,
  vpnIpsecSessions: IpsecSessions,
  vpnIpsecLeases: IpsecLeases,
  vpnIpsecSad: IpsecSad,
  vpnIpsecSpd: IpsecSpd,
  vpnIpsecVti: IpsecVti,
  vpnIpsecTunnels: IpsecTunnels,
  vpnLegacyEditorGone: LegacyEditorGone,
  vpnWireguard: WireguardPage,
  vpnWireguardStatus: WireguardStatus,
  vpnLog: ({ scope, service }) => <LogView scope={scope} service={service} />,
};
