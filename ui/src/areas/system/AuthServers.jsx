// System: Access: Servers (system_authservers.php, with the LDAP container
// picker) and System: Access: Tester (diag_authentication.php). Both are
// legacy PHP pages; the API is /api/auth/server/* (areas/system/authservers.rs).
import { useEffect, useMemo, useState } from "react";
import { Info, LoaderCircle, Pencil, Plus, Save, Trash2, X } from "lucide-react";
import { Modal, useToast } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";
import { useApi, useConfirm } from "./common.jsx";
import { go, useRouteParts } from "../../lib/router.js";
import "./access.css";

const URLTYPES = [
  ["TCP - Standard", "TCP - Standard", "389"],
  ["StartTLS", "StartTLS", "389"],
  ["SSL - Encrypted", "SSL - Encrypted", "636"],
];
const TEMPLATES = [["open", "OpenLDAP"], ["msad", "Microsoft AD"], ["edir", "Novell eDirectory"]];
const DURATIONS = [["0", "Disable"], ["30", "30 days"], ["90", "90 days"], ["180", "180 days"], ["360", "360 days"]];
const LENGTHS = ["4", "6", "8", "10", "12", "14", "16"].map((n) => [n, n]);

/** PHP's empty(): null, "", "0", false and [] are empty. */
const empty = (value) => value == null || value === "" || value === "0" || value === false || (Array.isArray(value) && value.length === 0);
const on = (value) => !empty(value);

function Row({ label, help, children, hidden, showHelp }) {
  const [open, setOpen] = useState(false);
  if (hidden) return null;
  return (
    <div className="system-row">
      <label>
        {help ? (
          <button type="button" className={open || showHelp ? "icon help on" : "icon help"} aria-label={`Help for ${label}`} onClick={() => setOpen(!open)}>
            <Info size={14} />
          </button>
        ) : null}{" "}
        {label}
      </label>
      <div>
        {children}
        {help && (open || showHelp) ? <div className="help">{help}</div> : null}
      </div>
    </div>
  );
}

function Check({ checked, onChange, label, disabled }) {
  return (
    <label className="system-check">
      <input type="checkbox" checked={!!checked} disabled={disabled} onChange={(event) => onChange(event.target.checked ? "on" : "")} /> {label}
    </label>
  );
}

function Select({ value, onChange, options, disabled }) {
  return (
    <select value={value ?? ""} disabled={disabled} onChange={(event) => onChange(event.target.value)}>
      {options.map(([key, label]) => <option key={key} value={key}>{label}</option>)}
    </select>
  );
}

// The stock multiple selectpicker: picked groups as chips, "Nothing selected" when empty.
function MultiSelect({ value, onChange, options, disabled }) {
  const selected = Array.isArray(value) ? value : value ? String(value).split(",").filter(Boolean) : [];
  return (
    <div className="chips">
      {selected.map((name) => (
        <span key={name} className="chip">
          {name}
          <button type="button" disabled={disabled} aria-label={`Remove ${name}`} onClick={() => onChange(selected.filter((item) => item !== name))}>
            <X size={12} />
          </button>
        </span>
      ))}
      <select value="" disabled={disabled} aria-label="Add" onChange={(event) => event.target.value && onChange([...selected, event.target.value])}>
        <option value="">{selected.length ? "Add…" : "Nothing selected"}</option>
        {options.filter((name) => !selected.includes(name)).map((name) => <option key={name} value={name}>{name}</option>)}
      </select>
    </div>
  );
}

export function AuthServers() {
  const [editing, setEditing] = useState(null);
  const [version, setVersion] = useState(0);
  // system_authservers.php?act=new | act=edit&id=N: the form (an unknown id is a blank form, as PHP).
  const linked = useRouteParts();
  useEffect(() => {
    if (linked.path !== "/system_authservers.php") return;
    const act = linked.query.get("act");
    if (act === "new") setEditing({ id: null });
    // act=edit names a server; without a valid id PHP shows a blank form ("-" never resolves).
    else if (act === "edit") setEditing({ id: linked.query.get("id") || "-" });
  }, [linked]);
  if (editing) {
    return (
      <ServerForm
        key={String(editing.id)}
        id={editing.id}
        onDone={() => {
          setEditing(null);
          setVersion((v) => v + 1);
          if (linked.query.get("act")) go("/system_authservers.php");
        }}
      />
    );
  }
  return <ServerList version={version} onEdit={(id) => setEditing({ id })} onReload={() => setVersion((v) => v + 1)} />;
}

function ServerList({ version, onEdit, onReload }) {
  const { data, loading, reload } = useApi("/api/auth/server/search", { deps: [version] });
  const [ask, dialog] = useConfirm();
  const toast = useToast();
  const rows = data?.rows ?? [];
  async function remove(row) {
    if (!(await ask("Do you really want to delete this Server?", { title: "Server" }))) return;
    const result = await postJson(`/api/auth/server/del/${row.id}`, {});
    if (result?.result !== "deleted") toast("The server was not deleted.", "bad");
    reload();
    onReload();
  }
  return (
    <section className="panel grid">
      <div className="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Server Name</th>
              <th style={{ width: "25%" }}>Type</th>
              <th style={{ width: "35%" }}>Host Name</th>
              <th style={{ width: "10%" }} className="system-nowrap">
                <button type="button" className="btn primary small" title="Add" onClick={() => onEdit(null)}><Plus size={14} /></button>
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.id}>
                <td>{row.name}</td>
                <td>{row.type_description}</td>
                <td>{row.host}</td>
                <td className="system-nowrap">
                  <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => onEdit(row.id)}><Pencil size={14} /></button>
                  {row.deletable === "1" ? (
                    <button type="button" className="icon danger" title="Delete" aria-label="Delete" onClick={() => remove(row)}><Trash2 size={14} /></button>
                  ) : null}
                </td>
              </tr>
            ))}
            {!rows.length && !loading ? <tr><td colSpan={4} className="empty">No servers.</td></tr> : null}
          </tbody>
        </table>
      </div>
      {dialog}
    </section>
  );
}

function ServerForm({ id, onDone }) {
  const toast = useToast();
  const [meta, setMeta] = useState(null);
  const [form, setForm] = useState({});
  const [template, setTemplate] = useState("open");
  const [errors, setErrors] = useState([]);
  const [busy, setBusy] = useState(false);
  const [picker, setPicker] = useState(null);
  const [fullHelp, setFullHelp] = useState(false);
  useEffect(() => {
    let live = true;
    getJson(id == null ? "/api/auth/server/get" : `/api/auth/server/get/${id}`).then((reply) => {
      if (!live) return;
      const server = { ...(reply?.server ?? {}) };
      // Page init as the PHP script does it: port from the transport, user attribute from the template.
      if (empty(server.ldap_port)) server.ldap_port = (URLTYPES.find(([key]) => key === server.ldap_urltype) ?? URLTYPES[0])[2];
      if (empty(server.ldap_urltype)) server.ldap_urltype = URLTYPES[0][0];
      if (empty(server.ldap_scope)) server.ldap_scope = "one";
      if (empty(server.ldap_attr_user)) server.ldap_attr_user = "cn";
      if (server.ldapauthcontainers == null) server.ldapauthcontainers = server.ldap_authcn ?? "";
      if (empty(server.radius_srvcs)) server.radius_srvcs = "both";
      if (empty(server.password_policy_length)) server.password_policy_length = "8";
      if (empty(server.password_policy_duration)) server.password_policy_duration = "0";
      setForm(server);
      setMeta(reply);
    });
    return () => {
      live = false;
    };
  }, [id]);
  const kinds = meta?.types ?? [];
  const type = form.type || "ldap";
  const isNew = meta?.id == null;
  const set = (key) => (value) => setForm((now) => ({ ...now, [key]: value }));
  const typeLabel = useMemo(() => kinds.find((kind) => kind.type === type)?.description ?? form.name, [kinds, type, form.name]);
  if (!meta) return <section className="panel"><p className="faint" style={{ padding: 16 }}>Loading…</p></section>;
  const ldap = type === "ldap" || type === "ldap-totp";
  const radius = type === "radius";
  const local = type === "local";
  const syncEnabled = on(form.ldap_read_properties) || radius;

  /** The fields PHP would post: enabled inputs of the selected type only. */
  function payload() {
    const out = { type, name: form.name ?? "" };
    const pick = (keys) => keys.forEach((key) => { out[key] = form[key] ?? ""; });
    // The policy rows are only hidden, so PHP posts them either way.
    if (local) pick(["enable_password_policy_constraints", "password_policy_duration", "password_policy_length", "password_policy_complexity", "password_policy_compliance"]);
    if (ldap) pick(["ldap_host", "ldap_port", "ldap_urltype", "ldap_protver", "ldap_binddn", "ldap_bindpw", "ldap_scope", "ldap_basedn", "ldapauthcontainers", "ldap_extended_query", "ldap_attr_user", "ldap_read_properties", "ldap_attr_memberof", "sync_memberof_constraint"]);
    if (radius) pick(["radius_host", "radius_secret", "radius_srvcs", "radius_auth_port", "radius_timeout", "radius_stationid", ...(form.radius_srvcs === "both" ? ["radius_acct_port"] : [])]);
    if (ldap || radius) {
      pick(["sync_default_groups", "sync_create_local_users"]);
      if (syncEnabled) pick(["sync_memberof", "sync_memberof_groups"]);
      if (!syncEnabled) delete out.sync_memberof_constraint;
      if (!syncEnabled) delete out.ldap_attr_memberof;
    }
    for (const field of kinds.find((kind) => kind.type === type)?.fields ?? []) {
      if (field.type === "checkbox") {
        if (on(form[field.name])) out[field.name] = "1";
      } else out[field.name] = form[field.name] ?? "";
    }
    // Unchecked boxes are not posted by a browser form.
    for (const key of Object.keys(out)) if (out[key] === "" && ["enable_password_policy_constraints", "password_policy_complexity", "password_policy_compliance", "ldap_read_properties", "sync_memberof", "sync_memberof_constraint", "sync_create_local_users"].includes(key)) delete out[key];
    return out;
  }

  async function save() {
    setBusy(true);
    const result = await postJson(isNew ? "/api/auth/server/set" : `/api/auth/server/set/${meta.id}`, { server: payload() });
    setBusy(false);
    if (result?.result === "saved") {
      toast("Server saved.");
      onDone();
      return;
    }
    setErrors(result?.input_errors ?? ["Save failed."]);
  }

  async function selectContainers() {
    if (empty(form.ldap_port) || empty(form.ldap_host) || empty(form.ldap_scope) || empty(form.ldap_basedn)) {
      setPicker({ error: "Please fill the required values." });
      return;
    }
    setPicker({ loading: true });
    const data = await postJson("/api/auth/server/containers", {
      port: form.ldap_port, host: form.ldap_host, scope: form.ldap_scope, basedn: form.ldap_basedn, binddn: form.ldap_binddn ?? "",
      bindpw: form.ldap_bindpw ?? "", urltype: form.ldap_urltype, proto: form.ldap_protver, authcn: form.ldapauthcontainers ?? "",
    });
    const items = Array.isArray(data) ? data : [];
    setPicker({ items, chosen: new Set(items.filter((item) => item.selected).map((item) => item.value)) });
  }

  const groups = meta.groups ?? [];
  const plugs = kinds.find((kind) => kind.type === type)?.fields ?? [];
  return (
    <section className="panel settings">
      <header className="panel-head">
        <h2>{isNew ? "New server" : form.name}</h2>
        <div className="grow" />
        <label className="inline-switch"><input type="checkbox" checked={fullHelp} onChange={(event) => setFullHelp(event.target.checked)} /> full help</label>
      </header>
      {errors.length ? (
        <div className="notice bad">
          <p>The following input errors were detected:</p>
          <ul>{errors.map((error, index) => <li key={index}>{error}</li>)}</ul>
        </div>
      ) : null}
      <div className="system-form">
        <Row label="Descriptive name">
          {isNew ? <input type="text" value={form.name ?? ""} onChange={(event) => set("name")(event.target.value)} /> : <strong>{form.name}</strong>}
        </Row>
        <Row label="Type">
          {isNew ? <Select value={type} onChange={set("type")} options={kinds.map((kind) => [kind.type, kind.description])} /> : <strong>{typeLabel}</strong>}
        </Row>

        {local ? (
          <>
            <Row label="Policy" showHelp={fullHelp} help="Use hardened security policies for local accounts. Methods other than local these will usually be configured by the respective provider (e.g. LDAP, RADIUS, ...).">
              <Check checked={on(form.enable_password_policy_constraints)} onChange={set("enable_password_policy_constraints")} label="Enable password policy constraints" />
            </Row>
            {on(form.enable_password_policy_constraints) ? (
              <>
                <Row label="Duration" showHelp={fullHelp} help="Password duration settings, the interval in days in which passwords stay valid. When reached, the user will be forced to change his or her password before continuing.">
                  <Select value={empty(form.password_policy_duration) ? "0" : String(form.password_policy_duration)} onChange={set("password_policy_duration")} options={DURATIONS} />
                </Row>
                <Row label="Length" showHelp={fullHelp} help="Sets the minimum length for a password">
                  <Select value={String(form.password_policy_length)} onChange={set("password_policy_length")} options={LENGTHS} />
                </Row>
                <Row label="Complexity" showHelp={fullHelp} help="Require passwords to meet complexity rules">
                  <Check checked={on(form.password_policy_complexity)} onChange={set("password_policy_complexity")} label="Enable complexity requirements" />
                </Row>
                <Row label="Compliance" showHelp={fullHelp} help="Require passwords to meet compliance by using the hashing algorithm SHA-512. Otherwise, the more secure Bcrypt hash is used.">
                  <Check checked={on(form.password_policy_compliance)} onChange={set("password_policy_compliance")} label="Require SHA-512 password hashing" />
                </Row>
              </>
            ) : null}
          </>
        ) : null}

        {ldap ? (
          <>
            <Row label="Hostname or IP address" showHelp={fullHelp} help="NOTE: When using SSL, this hostname MUST match the Common Name (CN) of the LDAP server's SSL Certificate.">
              <input type="text" value={form.ldap_host ?? ""} onChange={(event) => set("ldap_host")(event.target.value)} />
            </Row>
            <Row label="Port value"><input type="text" className="access-short" value={form.ldap_port ?? ""} onChange={(event) => set("ldap_port")(event.target.value)} /></Row>
            <Row label="Transport" showHelp={fullHelp} help="When choosing StartTLS or SSL, please configure the required private CAs in System -> Trust">
              <Select
                value={form.ldap_urltype}
                onChange={(value) => setForm((now) => ({ ...now, ldap_urltype: value, ldap_port: URLTYPES.find(([key]) => key === value)?.[2] ?? now.ldap_port }))}
                options={URLTYPES.map(([key, label]) => [key, label])}
              />
            </Row>
            <Row label="Protocol version"><Select value={String(form.ldap_protver ?? "2")} onChange={set("ldap_protver")} options={[["2", "2"], ["3", "3"]]} /></Row>
            <Row label="Bind credentials" showHelp={fullHelp} help="Leave empty to use anonymous binds to resolve distinguished names">
              <div className="small">User DN:</div>
              <input type="text" value={form.ldap_binddn ?? ""} onChange={(event) => set("ldap_binddn")(event.target.value)} />
              <div className="small">Password:</div>
              <input type="password" autoComplete="new-password" value={form.ldap_bindpw ?? ""} onChange={(event) => set("ldap_bindpw")(event.target.value)} />
            </Row>
            <Row label="Search scope"><Select value={form.ldap_scope} onChange={set("ldap_scope")} options={[["one", "One Level"], ["subtree", "Entire Subtree"]]} /></Row>
            <Row label="Base DN"><input type="text" value={form.ldap_basedn ?? ""} onChange={(event) => set("ldap_basedn")(event.target.value)} /></Row>
            <Row label="Authentication containers" showHelp={fullHelp} help="Semicolon-separated list of distinguished names containing DC= components. Example: OU=Freelancers,O=Company,DC=example,DC=com;CN=Users,OU=Staff,O=Company,DC=example,DC=com">
              <div className="system-inline">
                <input type="text" value={form.ldapauthcontainers ?? ""} onChange={(event) => set("ldapauthcontainers")(event.target.value)} />
                <button type="button" className="btn" onClick={selectContainers}>Select</button>
              </div>
            </Row>
            <Row label="Extended Query" showHelp={fullHelp} help="Example: &(objectClass=inetOrgPerson)(mail=*@example.com)">
              <input type="text" value={form.ldap_extended_query ?? ""} onChange={(event) => set("ldap_extended_query")(event.target.value)} />
            </Row>
            {isNew ? (
              <Row label="Initial Template">
                <Select value={template} onChange={(value) => { setTemplate(value); set("ldap_attr_user")(value === "msad" ? "sAMAccountName" : "cn"); }} options={TEMPLATES} />
              </Row>
            ) : null}
            <Row label="User naming attribute" showHelp={fullHelp} help='Typically "cn" (OpenLDAP, Novell eDirectory), "sAMAccountName" (Microsoft AD)'>
              <input type="text" value={form.ldap_attr_user ?? ""} onChange={(event) => set("ldap_attr_user")(event.target.value)} />
            </Row>
            <Row label="Read properties" showHelp={fullHelp} help="Normally the authentication only tries to bind to the remote server, when this option is enabled also the objects properties are fetched, can be practical for debugging purposes.">
              <Check checked={on(form.ldap_read_properties)} onChange={set("ldap_read_properties")} />
            </Row>
          </>
        ) : null}

        {radius ? (
          <>
            <Row label="Hostname or IP address"><input type="text" value={form.radius_host ?? ""} onChange={(event) => set("radius_host")(event.target.value)} /></Row>
            <Row label="Shared Secret"><input type="password" autoComplete="new-password" value={form.radius_secret ?? ""} onChange={(event) => set("radius_secret")(event.target.value)} /></Row>
            <Row label="Services offered"><Select value={form.radius_srvcs} onChange={set("radius_srvcs")} options={[["both", "Authentication and Accounting"], ["auth", "Authentication"]]} /></Row>
            <Row label="Authentication port value"><input type="text" className="access-short" value={form.radius_auth_port ?? ""} onChange={(event) => set("radius_auth_port")(event.target.value)} /></Row>
            <Row label="Accounting port value" hidden={form.radius_srvcs !== "both"}><input type="text" className="access-short" value={form.radius_acct_port ?? ""} onChange={(event) => set("radius_acct_port")(event.target.value)} /></Row>
            <Row label="Authentication Timeout" showHelp={fullHelp} help="This value controls how long, in seconds, that the RADIUS server may take to respond to an authentication request. If left blank, the default value is 5 seconds. NOTE: If you are using an interactive two-factor authentication system, increase this timeout to account for how long it will take the user to receive and enter a token.">
              <input type="text" value={form.radius_timeout ?? ""} onChange={(event) => set("radius_timeout")(event.target.value)} />
            </Row>
            <Row label="Called Station ID" showHelp={fullHelp} help={'This value serves as a unique identifier for this NAS. This value typically contains a MAC address, optionally appended with a known SSID or FQDN, separated by a ":". The MAC address can be any uniquely associated with this machine, but typically the MAC address facing the RADIUS server is used. For example: 00:1A:2B:3C:4F:5E:opnsense.localdomain'}>
              <input type="text" value={form.radius_stationid ?? ""} onChange={(event) => set("radius_stationid")(event.target.value)} />
            </Row>
          </>
        ) : null}

        {ldap || radius ? (
          <>
            <Row label="Synchronize groups" showHelp={fullHelp} help="Synchronize groups specified by memberOf or class attribute after login, this option requires to enable read properties. Groups will be extracted from the first CN= section and will only be considered when already existing in OPNsense. Group memberships will be persisted in OPNsense. Use the server test tool to check if memberOf is returned by your LDAP server before enabling.">
              <Check checked={on(form.sync_memberof)} disabled={!syncEnabled} onChange={set("sync_memberof")} />
            </Row>
            {ldap ? (
              <Row label="Group member attribute" showHelp={fullHelp} help="Attribute name to query for group memberhip">
                <input type="text" placeholder="memberOf" disabled={!syncEnabled} value={form.ldap_attr_memberof ?? ""} onChange={(event) => set("ldap_attr_memberof")(event.target.value)} />
              </Row>
            ) : null}
            <Row label="Default groups" showHelp={fullHelp} help="Group(s) to add by default when creating users">
              <MultiSelect value={form.sync_default_groups} onChange={set("sync_default_groups")} options={groups} />
            </Row>
            {ldap ? (
              <Row label="Constraint groups" showHelp={fullHelp} help="Constraint allowed groups to those selected in the container section. This may offer additional security in cases where users are able to inject memberOf attributes in different trees.">
                <Check checked={on(form.sync_memberof_constraint)} disabled={!syncEnabled} onChange={set("sync_memberof_constraint")} />
              </Row>
            ) : null}
            <Row label="Limit groups (Scope)" showHelp={fullHelp} help="Limit the groups which may be used by this authenticator, keep empty to consider all local groups in OPNsense. When groups are selected, you can assign unassigned groups to the user manually ">
              <MultiSelect value={form.sync_memberof_groups} disabled={!syncEnabled} onChange={set("sync_memberof_groups")} options={groups} />
            </Row>
            <Row label="Automatic user creation" showHelp={fullHelp} help="To be used in combination with synchronize or default groups, allow the authenticator to create new local users after successful login with group memberships returned for the user.">
              <Check checked={on(form.sync_create_local_users)} onChange={set("sync_create_local_users")} />
            </Row>
          </>
        ) : null}

        {plugs.map((field) => (
          <Row key={field.name} label={field.label} help={field.help || undefined} showHelp={fullHelp}>
            {field.type === "dropdown" ? (
              <Select value={empty(form[field.name]) ? field.default ?? "" : String(form[field.name])} onChange={set(field.name)} options={field.options} />
            ) : field.type === "checkbox" ? (
              <Check checked={on(form[field.name])} onChange={(value) => set(field.name)(value ? "1" : "")} />
            ) : (
              <input type="text" value={form[field.name] ?? ""} onChange={(event) => set(field.name)(event.target.value)} />
            )}
          </Row>
        ))}
      </div>
      <div className="savebar">
        <div className="grow" />
        <button type="button" className="btn" onClick={onDone}>Cancel</button>
        <button type="button" className="btn primary" disabled={busy} onClick={save}>{busy ? <LoaderCircle size={15} className="spin" /> : <Save size={15} />} Save</button>
      </div>
      {picker ? (
        picker.error ? (
          <Modal title="Server" onClose={() => setPicker(null)} footer={<><div className="grow" /><button type="button" className="btn" onClick={() => setPicker(null)}>Close</button></>}>
            <p>{picker.error}</p>
          </Modal>
        ) : (
          <Modal
            title="Please select which containers to Authenticate against:"
            onClose={() => setPicker(null)}
            footer={
              <>
                <div className="grow" />
                <button type="button" className="btn" onClick={() => setPicker(null)}>Cancel</button>
                <button
                  type="button"
                  className="btn primary"
                  disabled={picker.loading}
                  onClick={() => {
                    set("ldapauthcontainers")([...(picker.chosen ?? [])].join(";"));
                    setPicker(null);
                  }}
                >
                  Save
                </button>
              </>
            }
          >
            {picker.loading ? (
              <p className="faint"><LoaderCircle size={15} className="spin" /> Searching…</p>
            ) : picker.items.length ? (
              <table className="access-picker">
                <tbody>
                  {picker.items.map((item) => (
                    <tr key={item.value}>
                      <td>
                        <input
                          type="checkbox"
                          checked={picker.chosen.has(item.value)}
                          onChange={(event) => {
                            const chosen = new Set(picker.chosen);
                            event.target.checked ? chosen.add(item.value) : chosen.delete(item.value);
                            setPicker({ ...picker, chosen });
                          }}
                        />
                      </td>
                      <td className="mono">{item.value}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : (
              <p>No results. Check General log for details</p>
            )}
          </Modal>
        )
      ) : null}
    </section>
  );
}

export function AuthTester() {
  const { data } = useApi("/api/auth/server/list");
  const servers = Array.isArray(data) ? data : [];
  const [form, setForm] = useState({ authmode: "", username: "", password: "" });
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState(null);
  const authmode = form.authmode || servers[0]?.id || "";
  async function test(event) {
    event.preventDefault();
    setBusy(true);
    setResult(await postJson("/api/auth/server/test", { ...form, authmode }));
    setBusy(false);
  }
  return (
    <>
      {result?.result === "ok" ? (
        <div className="notice ok access-result">
          <p>{result.message}</p>
          <p><strong>This user is a member of these groups: </strong><br />{(result.groups ?? []).join(" ")}</p>
          <p><strong>May access the following locations, depending on source address:</strong></p>
          <table className="access-locations">
            <thead><tr><th>Uri</th><th>Networks</th></tr></thead>
            <tbody>{(result.locations ?? []).map(([uri, networks], index) => <tr key={index}><td className="mono">{uri}</td><td>{networks}</td></tr>)}</tbody>
          </table>
          {Object.keys(result.attributes ?? {}).length ? (
            <>
              <p>Attributes received from server:</p>
              <div className="mono small">
                {Object.entries(result.attributes).map(([name, value]) => (
                  <div key={name}>{name} =&gt; {String(value).split("\n").map((line, index) => <span key={index}>{index ? <br /> : null}{line}</span>)}</div>
                ))}
              </div>
            </>
          ) : null}
        </div>
      ) : null}
      {result?.input_errors?.length ? (
        <div className="notice bad">
          <p>The following input errors were detected:</p>
          <ul>{result.input_errors.map((error, index) => <li key={index}>{error}</li>)}</ul>
        </div>
      ) : null}
      <section className="panel settings">
        <form className="system-form" onSubmit={test}>
          <Row label="Authentication Server">
            <Select value={authmode} onChange={(value) => setForm({ ...form, authmode: value })} options={servers.map((server) => [server.id, server.name])} />
          </Row>
          <Row label="Username"><input type="text" value={form.username} onChange={(event) => setForm({ ...form, username: event.target.value })} /></Row>
          <Row label="Password"><input type="password" autoComplete="new-password" value={form.password} onChange={(event) => setForm({ ...form, password: event.target.value })} /></Row>
          <Row label="">
            <button type="submit" className="btn primary" disabled={busy}>{busy ? <LoaderCircle size={15} className="spin" /> : null} Test</button>
          </Row>
        </form>
      </section>
    </>
  );
}
