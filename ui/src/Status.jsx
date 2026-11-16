import { useEffect, useState } from "react";

async function load(read) {
  const response = await fetch(read.url, {
    method: read.method ?? "GET",
    headers: read.method === "POST" ? { "content-type": "application/json" } : undefined,
    body: read.method === "POST" ? "{}" : undefined,
  });
  return response.json();
}

export function Status({ reads }) {
  const [bodies, setBodies] = useState([]);
  const [error, setError] = useState("");

  useEffect(() => {
    let cancelled = false;
    Promise.all(reads.map((read) => load(read)))
      .then((next) => {
        if (!cancelled) {
          setBodies(next);
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setError(String(err));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [reads]);

  return (
    <div className="stack">
      {error ? <p className="error">{error}</p> : null}
      {reads.map((read, index) => (
        <section key={read.url} className="panel">
          <h2>{read.label}</h2>
          {bodies[index] ? <Present value={bodies[index]} /> : <p className="muted">Loading…</p>}
        </section>
      ))}
    </div>
  );
}

function Present({ value }) {
  if (value == null) {
    return <p className="muted">No data.</p>;
  }
  if (Array.isArray(value)) {
    return <DataTable rows={value} />;
  }
  if (typeof value === "object") {
    if (Array.isArray(value.rows)) {
      return <DataTable rows={value.rows} />;
    }
    const entries = Object.entries(value).filter(([key]) => !key.startsWith("%"));
    return (
      <dl className="sheet">
        {entries.map(([key, item]) => (
          <div key={key}>
            <dt>{labelOf(key)}</dt>
            <dd>{item != null && typeof item === "object" ? <Present value={item} /> : String(item ?? "")}</dd>
          </div>
        ))}
      </dl>
    );
  }
  return <p>{String(value)}</p>;
}

function DataTable({ rows }) {
  const objects = rows.filter((row) => row && typeof row === "object" && !Array.isArray(row));
  if (!objects.length) {
    return (
      <ul className="plain">
        {rows.map((row, index) => (
          <li key={index}>{String(row)}</li>
        ))}
      </ul>
    );
  }
  const columns = [...new Set(objects.flatMap((row) => Object.keys(row).filter((key) => !key.startsWith("%"))))].slice(0, 8);
  return (
    <table>
      <thead>
        <tr>
          {columns.map((column) => (
            <th key={column}>{labelOf(column)}</th>
          ))}
        </tr>
      </thead>
      <tbody>
        {objects.map((row, index) => (
          <tr key={row.uuid || row.id || index}>
            {columns.map((column) => (
              <td key={column}>{cell(row[column])}</td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function cell(value) {
  if (value == null) {
    return "";
  }
  if (typeof value === "object") {
    return Array.isArray(value) ? value.join(", ") : Object.keys(value).length ? "…" : "";
  }
  return String(value);
}

function labelOf(key) {
  return String(key).replaceAll("_", " ");
}

export function Probe({ probes }) {
  return (
    <div>
      {probes.map((probe) => (
        <ProbeForm key={probe.url} probe={probe} />
      ))}
    </div>
  );
}

function ProbeForm({ probe }) {
  const [host, setHost] = useState(probe.sample);
  const [port, setPort] = useState(probe.port ?? "");
  const [result, setResult] = useState(null);
  const [error, setError] = useState("");

  async function run(event) {
    event.preventDefault();
    setError("");
    const settings = { hostname: host, ...(probe.extra ?? {}) };
    if (probe.portField) {
      settings[probe.portField] = port;
    }
    const response = await fetch(probe.url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ [probe.key]: { settings } }),
    });
    const data = await response.json();
    if (data.result === "failed") {
      const messages = data.validations
        ? Object.entries(data.validations)
            .map(([field, message]) => `${field}: ${message}`)
            .join(" ")
        : data.errorMessage || "Refused.";
      setResult(null);
      setError(messages);
      return;
    }
    setResult(data);
  }

  return (
    <form onSubmit={run}>
      <h2>{probe.label}</h2>
      <label>
        hostname
        <input value={host} onChange={(event) => setHost(event.target.value)} />
      </label>
      {probe.portField ? (
        <label>
          port
          <input value={port} onChange={(event) => setPort(event.target.value)} />
        </label>
      ) : null}
      {error ? <p className="error">{error}</p> : null}
      {result ? <pre>{JSON.stringify(result, null, 2)}</pre> : null}
      <button type="submit">Run</button>
    </form>
  );
}

export function ApiKeys({ keys }) {
  const [name, setName] = useState("ada");
  const [rows, setRows] = useState([]);
  const [made, setMade] = useState(null);
  const [error, setError] = useState("");

  async function reload() {
    const response = await fetch(keys.search, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: "{}",
    });
    const data = await response.json();
    setRows(data.rows ?? []);
  }

  useEffect(() => {
    reload().catch((err) => setError(String(err)));
  }, [keys.search]);

  async function generate(event) {
    event.preventDefault();
    setError("");
    const response = await fetch(`${keys.add}/${encodeURIComponent(name)}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: "{}",
    });
    const data = await response.json();
    if (data.result !== "ok") {
      setMade(null);
      setError(data.errorMessage || "No such user.");
      return;
    }
    setMade(data);
    await reload();
  }

  async function remove(key) {
    setError("");
    await fetch(`${keys.del}/${encodeURIComponent(key)}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: "{}",
    });
    await reload();
  }

  return (
    <div>
      <h2>API keys</h2>
      <table>
        <thead>
          <tr>
            <th>user</th>
            <th>key</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row.key}>
              <td>{row.username}</td>
              <td>{row.key}</td>
              <td>
                <button className="quiet" type="button" onClick={() => remove(row.key)}>
                  delete
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <form onSubmit={generate}>
        <label>
          username
          <input value={name} onChange={(event) => setName(event.target.value)} />
        </label>
        {error ? <p className="error">{error}</p> : null}
        {made ? (
          <p>
            secret {made.secret}
          </p>
        ) : null}
        <button type="submit">Generate key</button>
      </form>
    </div>
  );
}

export function CrlForm({ crl }) {
  const [caref, setCaref] = useState("");
  const [descr, setDescr] = useState("lab");
  const [note, setNote] = useState("");
  const [error, setError] = useState("");
  const [rows, setRows] = useState([]);

  async function reload() {
    const response = await fetch(crl.search, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: "{}",
    });
    const data = await response.json();
    setRows(data.rows ?? []);
  }

  useEffect(() => {
    reload().catch((err) => setError(String(err)));
  }, [crl.search]);

  async function save(event) {
    event.preventDefault();
    setError("");
    setNote("");
    const response = await fetch(`${crl.set}/${encodeURIComponent(caref)}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ crl: { descr, crlmethod: "internal" } }),
    });
    const data = await response.json();
    if (data.result !== "saved") {
      const messages = data.validations
        ? Object.entries(data.validations)
            .map(([field, message]) => `${field}: ${message}`)
            .join(" ")
        : data.errorMessage || "Save failed.";
      setError(messages);
      return;
    }
    setNote("Signed.");
    await reload();
  }

  return (
    <div>
      <h2>Revocation list</h2>
      <table>
        <thead>
          <tr>
            <th>authority</th>
            <th>description</th>
            <th>method</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row.uuid || row.caref}>
              <td>{row.caref}</td>
              <td>{row.descr}</td>
              <td>{row.crlmethod}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <form onSubmit={save}>
        <label>
          caref
          <input value={caref} onChange={(event) => setCaref(event.target.value)} />
        </label>
        <label>
          descr
          <input value={descr} onChange={(event) => setDescr(event.target.value)} />
        </label>
        {error ? <p className="error">{error}</p> : null}
        {note ? <p className="ok">{note}</p> : null}
        <button type="submit">Sign CRL</button>
      </form>
    </div>
  );
}

export function ApplyButton({ url }) {
  const [error, setError] = useState("");
  const [note, setNote] = useState("");

  async function run() {
    setError("");
    setNote("");
    const response = await fetch(url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: "{}",
    });
    const data = await response.json();
    if (data.result !== "ok" && data.status !== "ok") {
      setError(data.status_msg || "Apply failed.");
      return;
    }
    setNote(data.event ? `Applied ${data.event}` : "Applied.");
  }

  return (
    <div className="row">
      <button type="button" onClick={run}>
        Flush states
      </button>
      {error ? <p className="error">{error}</p> : null}
      {note ? <p className="ok">{note}</p> : null}
    </div>
  );
}

export function DhcpForm({ dhcp }) {
  const [identifier, setIdentifier] = useState(dhcp.identifier);
  const [hostname, setHostname] = useState("");
  const [options, setOptions] = useState("host-name");
  const [error, setError] = useState("");
  const [note, setNote] = useState("");

  async function save(event) {
    event.preventDefault();
    setError("");
    setNote("");
    const response = await fetch(`${dhcp.set}/${encodeURIComponent(identifier)}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        interface: { dhcphostname: hostname, dhcp_request_options: options, type4: "dhcp" },
      }),
    });
    const data = await response.json();
    if (data.result !== "saved") {
      const messages = data.validations
        ? Object.entries(data.validations)
            .map(([field, message]) => `${field}: ${message}`)
            .join(" ")
        : data.errorMessage || "Save failed.";
      setError(messages);
      return;
    }
    setNote("Saved.");
  }

  return (
    <form onSubmit={save}>
      <h2>DHCP client</h2>
      <label>
        interface
        <input value={identifier} onChange={(event) => setIdentifier(event.target.value)} />
      </label>
      <label>
        hostname
        <input value={hostname} onChange={(event) => setHostname(event.target.value)} />
      </label>
      <label>
        request options
        <input value={options} onChange={(event) => setOptions(event.target.value)} />
      </label>
      {error ? <p className="error">{error}</p> : null}
      {note ? <p className="ok">{note}</p> : null}
      <button type="submit">Save DHCP</button>
    </form>
  );
}

export function SettingsForm({ form }) {
  const [fields, setFields] = useState([]);
  const [error, setError] = useState("");
  const [note, setNote] = useState("");

  useEffect(() => {
    let cancelled = false;
    fetch(form.get)
      .then((response) => response.json())
      .then((body) => {
        if (cancelled) {
          return;
        }
        const next = [];
        flattenSettings(body[form.root] ?? {}, "", next);
        const section = form.section ? `${form.section}.` : "";
        setFields(section ? next.filter((field) => field.path.startsWith(section)) : next);
      })
      .catch((err) => {
        if (!cancelled) {
          setError(String(err));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [form]);

  function setField(path, value) {
    setFields((current) => current.map((field) => (field.path === path ? { ...field, value } : field)));
  }

  async function save(event) {
    event.preventDefault();
    setError("");
    setNote("");
    const response = await fetch(form.set, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ [form.root]: nestSettings(fields) }),
    });
    const data = await response.json();
    if (data.result !== "saved") {
      const messages = data.validations
        ? Object.entries(data.validations)
            .map(([field, message]) => `${field}: ${Array.isArray(message) ? message.join(" ") : message}`)
            .join(" ")
        : data.errorMessage || "Save failed.";
      setError(messages);
      return;
    }
    setNote("Saved.");
  }

  async function reconfigure() {
    setError("");
    setNote("");
    const response = await fetch(form.apply, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: "{}",
    });
    const data = await response.json();
    if (data.status !== "ok") {
      setError(data.status_msg || "Apply failed.");
      return;
    }
    setNote(data.event ? `Applied ${data.event}` : "Applied.");
  }

  return (
    <form onSubmit={save}>
      <h2>{form.title}</h2>
      {fields.map((field) => (
        <label key={field.path}>
          {field.path.replaceAll("_", " ")}
          <input value={field.value} onChange={(event) => setField(field.path, event.target.value)} />
        </label>
      ))}
      {error ? <p className="error">{error}</p> : null}
      {note ? <p className="ok">{note}</p> : null}
      <div className="row">
        <button type="submit">Save</button>
        {form.apply ? (
          <button className="quiet" type="button" onClick={reconfigure}>
            Apply
          </button>
        ) : null}
      </div>
    </form>
  );
}

function flattenSettings(value, prefix, out) {
  if (value && typeof value === "object" && !Array.isArray(value)) {
    const keys = Object.keys(value).filter((key) => !key.startsWith("%"));
    if (keys.length > 0 && keys.every((key) => /^[0-9a-f-]{36}$/i.test(key))) {
      return;
    }
    for (const key of keys) {
      flattenSettings(value[key], prefix ? `${prefix}.${key}` : key, out);
    }
    return;
  }
  if (prefix) {
    out.push({ path: prefix, value: value == null ? "" : String(value) });
  }
}

function nestSettings(fields) {
  const root = {};
  for (const field of fields) {
    const parts = field.path.split(".");
    let cursor = root;
    for (let index = 0; index < parts.length - 1; index += 1) {
      cursor[parts[index]] = cursor[parts[index]] ?? {};
      cursor = cursor[parts[index]];
    }
    cursor[parts[parts.length - 1]] = field.value;
  }
  return root;
}

export function PeerBuilder({ builder }) {
  const [pubkey, setPubkey] = useState(builder.pubkey);
  const [tunnel, setTunnel] = useState(builder.tunneladdress);
  const [conf, setConf] = useState("");
  const [error, setError] = useState("");

  async function build(event) {
    event.preventDefault();
    setError("");
    const response = await fetch(builder.url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ client: { pubkey, tunneladdress: tunnel } }),
    });
    const data = await response.json();
    if (!data.conf) {
      setError("Builder failed.");
      return;
    }
    setConf(data.conf);
  }

  return (
    <form onSubmit={build}>
      <h2>Peer builder</h2>
      <label>
        public key
        <input value={pubkey} onChange={(event) => setPubkey(event.target.value)} />
      </label>
      <label>
        allowed IPs
        <input value={tunnel} onChange={(event) => setTunnel(event.target.value)} />
      </label>
      {error ? <p className="error">{error}</p> : null}
      {conf ? <pre>{conf}</pre> : null}
      <button type="submit">Build peer</button>
    </form>
  );
}

export function Vouchers({ voucher }) {
  const [count, setCount] = useState(String(voucher.count));
  const [validity, setValidity] = useState(String(voucher.validity));
  const [group, setGroup] = useState(voucher.group);
  const [note, setNote] = useState("");
  const [error, setError] = useState("");

  async function generate(event) {
    event.preventDefault();
    setError("");
    setNote("");
    const response = await fetch(`/api/captive_portal/voucher/generate_vouchers/${voucher.provider}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ count: Number(count), validity: Number(validity), vouchergroup: group }),
    });
    const data = await response.json();
    if (data.status !== "ok") {
      setError("Generate failed. The authenticator must be type voucher.");
      return;
    }
    setNote(data.vouchers.map((row) => row.username).join(", "));
  }

  return (
    <form onSubmit={generate}>
      <h2>Vouchers</h2>
      <label>
        provider
        <input value={voucher.provider} readOnly />
      </label>
      <label>
        group
        <input value={group} onChange={(event) => setGroup(event.target.value)} />
      </label>
      <label>
        count
        <input value={count} onChange={(event) => setCount(event.target.value)} />
      </label>
      <label>
        validity
        <input value={validity} onChange={(event) => setValidity(event.target.value)} />
      </label>
      {error ? <p className="error">{error}</p> : null}
      {note ? <p className="ok">{note}</p> : null}
      <button type="submit">Generate</button>
    </form>
  );
}

export function Login({ onUser }) {
  const [username, setUsername] = useState("root");
  const [password, setPassword] = useState("");
  const [note, setNote] = useState("");
  const [error, setError] = useState("");

  async function submit(event) {
    event.preventDefault();
    setError("");
    setNote("");
    const response = await fetch("/api/core/auth/login", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ username, password }),
    });
    const data = await response.json();
    if (data.status !== "ok") {
      setError(data.status_msg || "Login failed.");
      return;
    }
    sessionStorage.setItem("opnsense-token", data.token);
    sessionStorage.setItem("opnsense-user", data.username);
    if (onUser) {
      onUser(data.username);
    }
    setNote(`Signed in as ${data.username}.`);
  }

  async function logout() {
    setError("");
    const token = sessionStorage.getItem("opnsense-token") ?? "";
    const response = await fetch("/api/core/auth/logout", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ token }),
    });
    const data = await response.json();
    sessionStorage.removeItem("opnsense-token");
    sessionStorage.removeItem("opnsense-user");
    if (onUser) {
      onUser("");
    }
    if (data.status !== "ok") {
      setError(data.status_msg || "Logout failed.");
      return;
    }
    setNote("Signed out.");
  }

  return (
    <form onSubmit={submit}>
      <label>
        username
        <input value={username} onChange={(event) => setUsername(event.target.value)} />
      </label>
      <label>
        password
        <input type="password" value={password} onChange={(event) => setPassword(event.target.value)} />
      </label>
      {error ? <p className="error">{error}</p> : null}
      {note ? <p>{note}</p> : null}
      <div className="row">
        <button type="submit">Sign in</button>
        <button className="quiet" type="button" onClick={logout}>
          Sign out
        </button>
      </div>
    </form>
  );
}

export function Password() {
  const [username, setUsername] = useState("root");
  const [current, setCurrent] = useState("");
  const [password, setPassword] = useState("");
  const [note, setNote] = useState("");
  const [error, setError] = useState("");

  async function submit(event) {
    event.preventDefault();
    setError("");
    setNote("");
    const response = await fetch("/api/core/auth/password", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ username, current, password }),
    });
    const data = await response.json();
    if (data.result !== "saved") {
      const messages = data.validations
        ? Object.entries(data.validations)
            .map(([field, message]) => `${field}: ${message}`)
            .join(" ")
        : data.status_msg || data.errorMessage || "Password was not changed.";
      setError(messages);
      return;
    }
    setNote("Password saved.");
    setCurrent("");
    setPassword("");
  }

  return (
    <form onSubmit={submit}>
      <label>
        username
        <input value={username} onChange={(event) => setUsername(event.target.value)} />
      </label>
      <label>
        current
        <input type="password" value={current} onChange={(event) => setCurrent(event.target.value)} />
      </label>
      <label>
        new password
        <input type="password" value={password} onChange={(event) => setPassword(event.target.value)} />
      </label>
      {error ? <p className="error">{error}</p> : null}
      {note ? <p>{note}</p> : null}
      <button type="submit">Change password</button>
    </form>
  );
}

export function Power() {
  const [note, setNote] = useState("");
  const [error, setError] = useState("");

  async function run(url) {
    setError("");
    setNote("");
    const response = await fetch(url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: "{}",
    });
    const data = await response.json();
    if (data.status !== "ok") {
      setError(data.status_msg || "The power event was not sent.");
      return;
    }
    setNote(`Sent ${url.split("/").pop()}. This host was not powered off.`);
  }

  return (
    <div className="row">
      <button type="button" onClick={() => run("/api/core/system/reboot")}>
        Reboot
      </button>
      <button type="button" onClick={() => run("/api/core/system/halt")}>
        Halt
      </button>
      <button type="button" onClick={() => run("/api/core/firmware/poweroff")}>
        Power off
      </button>
      {note ? <p>{note}</p> : null}
      {error ? <p className="error">{error}</p> : null}
    </div>
  );
}
