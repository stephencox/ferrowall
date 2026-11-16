// The legacy System settings pages (system_general.php, system_advanced_admin.php,
// system_advanced_misc.php): one form per page, sections of rows as PHP renders
// them, "full help" and per-row help toggles, PHP's input error list and save
// message. Values load from <endpoint>/get ({ pconfig, options }) and post to
// <endpoint>/set with PHP's field names (checkboxes "yes", multi-selects as arrays).
import { useEffect, useMemo, useState } from "react";
import { Info, LoaderCircle, Save, Trash2, X } from "lucide-react";
import { Modal } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";
import { useRouteParts } from "../../lib/router.js";

const asList = (value) => (Array.isArray(value) ? value : value ? String(value).split(",").filter(Boolean) : []);
const truthy = (value) => value === true || (value !== false && value !== null && value !== undefined && value !== "" && value !== "0");

function MultiSelect({ value, options, onChange, placeholder, label }) {
  const items = asList(value);
  const labelOf = (key) => options.find(([k]) => k === key)?.[1] ?? key;
  return (
    <div className="chips system-legacy-multi">
      {items.map((item) => (
        <span key={item} className="chip">
          {labelOf(item)}
          <button type="button" aria-label={`Remove ${labelOf(item)}`} onClick={() => onChange(items.filter((x) => x !== item))}><X size={12} /></button>
        </span>
      ))}
      <select aria-label={label} value="" onChange={(event) => event.target.value && onChange([...items, event.target.value])}>
        <option value="">{items.length ? "Add…" : placeholder || "Nothing selected"}</option>
        {options.filter(([key]) => !items.includes(key)).map(([key, text]) => <option key={key} value={key}>{text}</option>)}
      </select>
    </div>
  );
}

function Tokens({ value, onChange, label }) {
  const [draft, setDraft] = useState("");
  const items = asList(value);
  const add = () => {
    const clean = draft.trim();
    if (clean && !items.includes(clean)) onChange([...items, clean]);
    setDraft("");
  };
  return (
    <div className="chips system-legacy-multi">
      {items.map((item) => (
        <span key={item} className="chip">
          {item}
          <button type="button" aria-label={`Remove ${item}`} onClick={() => onChange(items.filter((x) => x !== item))}><X size={12} /></button>
        </span>
      ))}
      <input aria-label={label} value={draft} placeholder={items.length ? "" : "Type and press Enter"} onChange={(event) => setDraft(event.target.value)} onBlur={add}
        onKeyDown={(event) => {
          if (event.key === "Enter" || event.key === ",") {
            event.preventDefault();
            add();
          }
        }} />
    </div>
  );
}

function Control({ row, values, set, options, save }) {
  const value = values[row.name];
  const opts = typeof row.options === "function" ? row.options(options, values) : row.options ?? [];
  switch (row.type) {
    case "checkbox":
      return (
        <label className="system-check">
          <input type="checkbox" name={row.name} checked={truthy(value)} onChange={(event) => set(row.name, event.target.checked)} /> {row.text ?? ""}
        </label>
      );
    case "radio":
      return (
        <div className="system-inline">
          {opts.map(([key, text, disabled]) => (
            <label key={key} className="system-check">
              <input type="radio" name={row.name} value={key} checked={value === key} disabled={disabled} onChange={() => set(row.name, key)} /> {text}
            </label>
          ))}
        </div>
      );
    case "select":
      return (
        <select name={row.name} aria-label={row.label || row.name} value={value ?? ""} onChange={(event) => set(row.name, event.target.value)}>
          {opts.map(([key, text]) => <option key={key} value={key}>{text}</option>)}
          {value && !opts.some(([key]) => key === value) ? <option value={value}>{value}</option> : null}
        </select>
      );
    case "multi":
      return <MultiSelect label={row.label || row.name} value={value} options={opts} placeholder={row.placeholder} onChange={(next) => set(row.name, next)} />;
    case "tokens":
      return <Tokens label={row.label || row.name} value={value} onChange={(next) => set(row.name, next)} />;
    case "textarea":
      return <textarea name={row.name} rows={5} value={value ?? ""} onChange={(event) => set(row.name, event.target.value)} />;
    case "custom":
      return row.render({ values, set, options, save });
    default:
      return (
        <span className="system-inline">
          <input type="text" name={row.name} aria-label={row.label || row.name} value={value ?? ""} placeholder={typeof row.placeholder === "function" ? row.placeholder(values) : row.placeholder ?? ""} onChange={(event) => set(row.name, event.target.value)} />
          {row.suffix ? <small>{row.suffix}</small> : null}
        </span>
      );
  }
}

/** One PHP content box: a bold title row, then label/control rows. */
function Section({ section, values, set, options, allHelp, save }) {
  const [open, setOpen] = useState({});
  const rows = section.rows.filter((row) => !row.show || row.show(values, options));
  return (
    <section className="panel system-legacy-section">
      <h3 className="system-legacy-title">{section.title}</h3>
      {section.note ? <p className="system-legacy-note">{section.note}</p> : null}
      {rows.map((row, index) => {
        const helpOpen = allHelp || open[index];
        const help = typeof row.help === "function" ? row.help(values) : row.help;
        return (
          <div key={`${row.name ?? "row"}-${index}`} className="system-row">
            <label>
              {help ? (
                <button type="button" className={helpOpen ? "icon help on" : "icon help"} aria-label={`Help for ${row.label || row.name}`} onClick={() => setOpen((current) => ({ ...current, [index]: !current[index] }))}>
                  <Info size={13} />
                </button>
              ) : null}{" "}
              {row.label}
            </label>
            <div>
              <Control row={row} values={values} set={set} options={options} save={save} />
              {row.after ? row.after({ values, options }) : null}
              {helpOpen && help ? <div className="help">{help}</div> : null}
            </div>
          </div>
        );
      })}
    </section>
  );
}

/** PHP's form post: checkboxes as "yes" or "", lists as arrays, the rest as text. */
function toPost(sections, values, extra) {
  const body = { ...extra };
  for (const section of sections) {
    for (const row of section.rows) {
      if (!row.name || row.type === "custom") continue;
      const value = values[row.name];
      if (row.type === "checkbox") body[row.name] = truthy(value) ? "yes" : "";
      else if (row.type === "multi" || row.type === "tokens") body[row.name] = asList(value);
      else body[row.name] = value == null ? "" : String(value);
    }
  }
  return body;
}

export function LegacyPage({ endpoint, sections: makeSections, extraPost, onSaved, beforeSave }) {
  const [state, setState] = useState(null);
  const [values, setValues] = useState({});
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState(null);
  const [allHelp, setAllHelp] = useState(false);
  const [reload, setReload] = useState(0);
  useEffect(() => {
    getJson(`${endpoint}/get`).then((data) => {
      setState(data);
      // A <select> posts what it shows. With nothing stored, the PHP page shows the option
      // it marks selected for that case (`emptyAs`), or else the browser's first option,
      // so that value starts in the form state and a save posts it as PHP's would.
      const loaded = { ...(data?.pconfig ?? {}) };
      const loadedOptions = data?.options ?? {};
      for (const section of makeSections(loadedOptions)) {
        for (const row of section.rows) {
          if (row.type !== "select" || !row.name) continue;
          const current = loaded[row.name];
          if (current !== undefined && current !== null && current !== "") continue;
          const opts = typeof row.options === "function" ? row.options(loadedOptions, loaded) : row.options ?? [];
          if (row.emptyAs !== undefined) loaded[row.name] = row.emptyAs;
          else if (opts.length && !opts.some(([key]) => key === "")) loaded[row.name] = opts[0][0];
        }
      }
      setValues(loaded);
    }).catch((err) => setError(String(err.message || err)));
  }, [endpoint, reload]);
  const options = state?.options ?? {};
  const sections = useMemo(() => makeSections(options), [state]);
  const set = (name, value) => setValues((current) => ({ ...current, [name]: value }));
  async function save(extra = {}) {
    if (beforeSave && !(await beforeSave(values, state?.pconfig ?? {}))) return;
    setBusy(true);
    try {
      const body = toPost(sections, values, { ...(extraPost?.(values) ?? {}), ...extra });
      const response = await postJson(`${endpoint}/set`, body);
      setResult(response);
      if (response?.result === "saved") {
        onSaved?.(response, values);
        setReload((value) => value + 1);
      }
    } catch (err) {
      setResult({ result: "failed", input_errors: [String(err.message || err)] });
    }
    setBusy(false);
    window.scrollTo?.({ top: 0, behavior: "smooth" });
  }
  if (error) return <section className="panel"><p className="system-error" style={{ padding: 16 }}>{error}</p></section>;
  if (!state) return <section className="panel"><p style={{ padding: 16 }}><LoaderCircle size={15} className="spin" /> Loading…</p></section>;
  return (
    <form className="system-legacy" onSubmit={(event) => { event.preventDefault(); save(); }}>
      {result?.result === "failed" && result.input_errors?.length ? (
        <div className="system-legacy-errors" role="alert">
          <p>The following input errors were detected:</p>
          <ul>{result.input_errors.map((message, index) => <li key={index}>{message}</li>)}</ul>
        </div>
      ) : null}
      {result?.result === "saved" && result.savemsg ? <div className="system-legacy-saved" role="status">{result.savemsg}</div> : null}
      <div className="system-legacy-helpall">
        <label className="system-check"><input type="checkbox" checked={allHelp} onChange={(event) => setAllHelp(event.target.checked)} /> full help</label>
      </div>
      {sections.map((section) => (
        <Section key={section.title} section={section} values={values} set={set} options={options} allHelp={allHelp} save={save} />
      ))}
      <section className="panel">
        <div className="system-actions">
          <button type="submit" className="btn primary" disabled={busy}>{busy ? <LoaderCircle size={15} className="spin" /> : <Save size={15} />} Save</button>
        </div>
      </section>
    </form>
  );
}

// ---------------------------------------------------------------- General

function Picture({ values, set, save }) {
  if (values.picture && !values.__new_picture) {
    return (
      <div className="system-legacy-picture">
        <button type="button" className="icon danger" title="Remove picture" aria-label="Remove picture" onClick={() => save({ del_picture: "true", picture: "", picture_filename: "" })}><Trash2 size={14} /></button>
        {/* As the stock page: the stored picture comes from system_general.php?getpic=true. */}
        <a href="/system_general.php?getpic=true" target="_blank" rel="noreferrer">
          <img alt="picture" src="/system_general.php?getpic=true" />
        </a>
      </div>
    );
  }
  return (
    <input type="file" name="pictfile" aria-label="Picture" accept="image/*" onChange={(event) => {
      const file = event.target.files?.[0];
      if (!file) return;
      const reader = new FileReader();
      reader.onload = () => {
        const text = String(reader.result || "");
        set("picture", text.slice(text.indexOf(",") + 1));
        set("picture_filename", file.name);
        set("__new_picture", true);
      };
      reader.readAsDataURL(file);
    }} />
  );
}

function DnsServers({ values, set, options }) {
  const gateways = [["none", "none"], ...(options.gateways ?? [])];
  return (
    <table className="system-legacy-table">
      <thead><tr><th>DNS Server</th><th>Use gateway</th></tr></thead>
      <tbody>
        {[1, 2, 3, 4, 5, 6, 7, 8].map((n) => (
          <tr key={n}>
            <td><input type="text" name={`dns${n}`} aria-label={`DNS server ${n}`} value={values[`dns${n}`] ?? ""} onChange={(event) => set(`dns${n}`, event.target.value)} /></td>
            <td>
              <select name={`dns${n}gw`} aria-label={`Gateway for DNS server ${n}`} value={values[`dns${n}gw`] ?? "none"} onChange={(event) => set(`dns${n}gw`, event.target.value)}>
                {gateways.map(([key, label]) => <option key={key} value={key}>{label}</option>)}
              </select>
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

const generalSections = () => [
    {
      title: "System",
      rows: [
        { name: "hostname", label: "Hostname", help: "Name of the firewall host, without domain part" },
        { name: "domain", label: "Domain", help: "Do not use 'local' as your internal domain name. It is reserved for and will interfere with mDNS (avahi, bonjour, etc.). Instead, use the special-use domain internal or home.arpa, also to avoid DNSSEC validation issues. e.g. internal, name.internal" },
        { name: "timezone", label: "Time zone", type: "select", options: (o) => (o.timezones ?? []).map((zone) => [zone, zone]), help: "Select the location closest to you" },
        { name: "language", label: "Language", type: "select", options: (o) => o.languages ?? [], help: "Choose a language for the web GUI." },
        { name: "theme", label: "Theme", type: "select", options: (o) => (o.themes ?? []).map((theme) => [theme, theme]), help: "This will change the look and feel of the GUI." },
        { name: "picture", label: "Picture", type: "custom", render: (props) => <Picture {...props} />, help: "Upload a picture, to be displayed in the Picture widget on the dashboard." },
      ],
    },
    {
      title: "Networking",
      rows: [
        { name: "prefer_ipv4", label: "Prefer IPv4 over IPv6", type: "checkbox", text: "Prefer to use IPv4 even if IPv6 is available", help: "By default, if a hostname resolves IPv6 and IPv4 addresses IPv6 will be used. If you check this option, IPv4 will be used instead of IPv6." },
        { name: "dns", label: "DNS servers", type: "custom", render: (props) => <DnsServers {...props} />, help: "Enter IP addresses to be used by the system for DNS resolution. These are also used for the DHCP service, DNS services and for PPTP VPN clients. In addition, optionally select the gateway for each DNS server. When using multiple WAN connections there should be at least one unique DNS server per gateway." },
        { name: "dnssearchdomain", label: "DNS search domain", type: "tokens", help: 'Enter additional domains to add to the local list of search domains. Use "." to disable passing any other automatic search domain for resolving.' },
        {
          name: "dnsallowoverride", label: "DNS server options", type: "checkbox", text: "Allow DNS server list to be overridden by DHCP/PPP on WAN",
          help: "If this option is set, DNS servers assigned by a DHCP/PPP server on WAN will be used for their own purposes (including the DNS services). However, they will not be assigned to DHCP clients. Since this option concerns all interfaces retrieving dynamic dns entries, you can exclude items from the list below.",
        },
        { name: "dnsallowoverride_exclude", label: "Exclude interfaces", type: "multi", options: (o) => o.interfaces ?? [], show: (values) => truthy(values.dnsallowoverride) },
        { name: "dnslocalhost", label: "", type: "checkbox", text: "Do not use the local DNS service as a nameserver for this system", help: "By default localhost (127.0.0.1) will be used as the first nameserver when e.g. Dnsmasq or Unbound is enabled, so system can use the local DNS service to perform lookups. Checking this box omits localhost from the list of DNS servers." },
        { name: "gw_switch_default", label: "Gateway switching", type: "checkbox", text: "Allow default gateway switching", help: "If the link where the default gateway resides fails switch the default gateway to another available one." },
      ],
    },
];

const generalPost = (values) => {
  const body = { picture: values.__new_picture ? values.picture : "", picture_filename: values.__new_picture ? values.picture_filename : "", del_picture: "false" };
  for (let n = 1; n <= 8; n += 1) {
    body[`dns${n}`] = values[`dns${n}`] ?? "";
    body[`dns${n}gw`] = values[`dns${n}gw`] ?? "none";
  }
  return body;
};

export function SystemGeneral() {
  // system_general.php?getpic=<non-empty> is the picture itself, not the page.
  const { query } = useRouteParts();
  const getpic = query.get("getpic");
  const picture = Boolean(getpic) && getpic !== "0";
  useEffect(() => {
    if (picture) window.location.replace(`/system_general.php?${query.toString()}`);
  }, [picture, query]);
  if (picture) return null;
  return <LegacyPage endpoint="/api/core/system_general" sections={generalSections} extraPost={generalPost} />;
}

// ---------------------------------------------------------------- Administration

const HTTPS_HELP = "Enter a custom port number for the web GUI above if you want to override the default (80 for HTTP, 443 for HTTPS). Changes will take effect immediately after save.";

const adminSections = (options) => {
  const https = (values) => values.webguiproto === "https";
  const advancedSet = (values) => ["ssh-kex", "ssh-ciphers", "ssh-macs", "ssh-keys", "ssh-keysig", "ssh-rekeylimit"].some((key) => asList(values[key]).length);
  const crypto = (values) => values.__crypto || advancedSet(values);
  return [
    {
      title: "Web GUI",
      rows: [
        {
          name: "webguiproto", label: "Protocol", type: "radio", options: (o) => [["http", "HTTP"], ["https", "HTTPS", !o.certs_available]],
          after: ({ options: o }) => (o.certs_available ? null : <p className="small">No Certificates have been defined. You must <a href="#/ui/trust/cert">Create or Import</a> a Certificate before SSL can be enabled.</p>),
        },
        { name: "ssl-certref", label: "SSL Certificate", type: "select", options: (o) => o.certificates ?? [], show: https, help: "The SSL certificate manager can be used to create or import certificates if required." },
        { name: "ssl-ciphers", label: "SSL Ciphers", type: "multi", placeholder: "System defaults", options: (o) => o.ssl_ciphers ?? [], show: https, help: "Limit SSL cipher selection in case the system defaults are undesired. Note that restrictive use may lead to an inaccessible web GUI." },
        { name: "ssl-hsts", label: "HTTP Strict Transport Security", type: "checkbox", text: "Enable HTTP Strict Transport Security", help: "HTTP Strict Transport Security (HSTS) is a web security policy mechanism that helps to protect websites against protocol downgrade attacks and cookie hijacking." },
        { name: "webguiport", label: "TCP port", placeholder: (values) => (https(values) ? "443" : "80"), help: HTTPS_HELP },
        { name: "disablehttpredirect", label: "HTTP Redirect", type: "checkbox", text: "Disable web GUI redirect rule", show: https, help: "When this is unchecked, access to the web GUI is always permitted even on port 80, regardless of the listening port configured. Check this box to disable this automatically added redirect rule." },
        { name: "quietlogin", label: "Login Messages", type: "checkbox", text: "Disable logging of web GUI successful logins", help: "When this is checked, successful logins to the web GUI will not be logged." },
        { name: "session_timeout", label: "Session Timeout", placeholder: "240", help: "Time in minutes to expire idle management sessions. The default is 4 hours (240 minutes)." },
        { name: "nodnsrebindcheck", label: "DNS Rebind Check", type: "checkbox", text: "Disable DNS Rebinding Checks", help: "When this is unchecked, your system is protected against DNS Rebinding attacks. This blocks private IP responses from your configured DNS servers. Check this box to disable this protection if it interferes with web GUI access or name resolution in your environment." },
        { name: "althostnames", label: "Alternate Hostnames", after: () => <p className="small">Alternate Hostnames for DNS Rebinding and HTTP_REFERER Checks</p>, help: "Here you can specify alternate hostnames by which the router may be queried, to bypass the DNS Rebinding Attack checks. Separate hostnames with spaces." },
        { name: "compression", label: "HTTP Compression", type: "select", options: [["", "Off"], ["1", "Low"], ["5", "Medium"], ["9", "High"]], help: "Enable compression of HTTP pages and dynamic content. Transfer less data to the client for an additional cost in processing power." },
        { name: "httpaccesslog", label: "Access log", type: "checkbox", text: "Enable access log", help: "Enable access logging on the web GUI for debugging and analysis purposes." },
        { name: "loglighttpd", label: "Server Log", type: "checkbox", text: "Log server errors", help: "If this is checked, errors from the web GUI will appear in the main system log." },
        { name: "webguiinterfaces", label: "Listen Interfaces", type: "multi", placeholder: "All (recommended)", options: (o) => o.interfaces ?? [], help: "Only accept connections from the selected interfaces. Leave empty to listen globally. Use with care." },
        { name: "nohttpreferercheck", label: "HTTP_REFERER enforcement", type: "checkbox", text: "Disable HTTP_REFERER enforcement check", help: "When this is unchecked, access to the web GUI is protected against HTTP_REFERER redirection attempts. Check this box to disable this protection if you find that it interferes with web GUI access in certain corner cases such as using external scripts to interact with this system." },
      ],
    },
    {
      title: "Secure Shell",
      rows: [
        { name: "enablesshd", label: "Secure Shell Server", type: "checkbox", text: "Enable Secure Shell" },
        { name: "sshdpermitrootlogin", label: "Root Login", type: "checkbox", text: "Permit root user login", help: "Root login is generally discouraged. It is advised to log in via another user and switch to root afterwards." },
        { name: "sshpasswordauth", label: "Authentication Method", type: "checkbox", text: "Permit password login", help: "When disabled, authorized keys need to be configured for each user that has been granted secure shell access." },
        { name: "sshport", label: "SSH port", placeholder: "22", help: "Leave this blank for the default of 22." },
        { name: "sshinterfaces", label: "Listen Interfaces", type: "multi", placeholder: "All (recommended)", options: (o) => o.interfaces ?? [], help: "Only accept connections from the selected interfaces. Leave empty to listen globally. Use with care." },
        { name: "__crypto_button", label: "Advanced", type: "custom", show: (values) => !crypto(values), render: ({ set }) => <button type="button" className="btn small" onClick={() => set("__crypto", true)}>Show cryptographic overrides</button> },
        { name: "ssh-kex", label: "Key exchange algorithms", type: "multi", placeholder: "System defaults", options: (o) => (o.ssh_kex ?? []).map((item) => [item, item]), show: crypto, help: "The key exchange methods that are used to generate per-connection keys" },
        { name: "ssh-ciphers", label: "Ciphers", type: "multi", placeholder: "System defaults", options: (o) => (o.ssh_ciphers ?? []).map((item) => [item, item]), show: crypto, help: "The ciphers to encrypt the connection" },
        { name: "ssh-macs", label: "MACs", type: "multi", placeholder: "System defaults", options: (o) => (o.ssh_macs ?? []).map((item) => [item, item]), show: crypto, help: "The message authentication codes used to detect traffic modification" },
        { name: "ssh-keys", label: "Host key algorithms", type: "multi", placeholder: "System defaults", options: (o) => (o.ssh_keys ?? []).map((item) => [item, item]), show: crypto, help: "Specifies the host key algorithms that the server offers" },
        { name: "ssh-keysig", label: "Public key signature algorithms", type: "multi", placeholder: "System defaults", options: (o) => (o.ssh_keysig ?? []).map((item) => [item, item]), show: crypto, help: "The signature algorithms that are used for public key authentication" },
        { name: "ssh-rekeylimit", label: "Rekey Limit", type: "select", options: (o) => o.ssh_rekeylimit ?? [], show: crypto, help: "Specifies the maximum amount of data that may be transmitted or received before the session key is renegotiated within a given time. The defaults depend on cipher and are usually the best option." },
      ],
    },
    {
      title: "Console",
      rows: [
        { name: "usevirtualterminal", label: "Console driver", type: "checkbox", text: "Use the virtual terminal driver (vt)" },
        { name: "primaryconsole", label: "Primary Console", type: "select", options: (o) => o.consoles ?? [], help: "Select the primary console. This preferred console will show boot script output. All consoles display OS boot messages, console messages, and the console menu." },
        { name: "secondaryconsole", label: "Secondary Console", type: "select", options: (o) => [["", "None"], ...(o.consoles ?? [])], help: "Select the secondary console if multiple consoles are present. All consoles display OS boot messages, console messages, and the console menu." },
        { name: "serialspeed", label: "Serial Speed", type: "select", emptyAs: "115200", options: (o) => (o.serial_speeds ?? []).map((speed) => [speed, speed]), help: "Allows selection of different speeds for the serial console port." },
        { name: "serialusb", label: "USB-based serial", type: "checkbox", text: "Use USB-based serial ports" },
        { name: "disableconsolemenu", label: "Console menu", type: "checkbox", text: "Password protect the console menu" },
      ],
    },
    {
      title: "Shell",
      rows: [
        { name: "autologout", label: "Inactivity timeout", suffix: "Minutes", help: "When set, defines the number of minutes an ssh or console session might idle before being logged out automatically, only available on [t]csh type shells. Does not affect currently active shells." },
      ],
    },
    {
      title: "Authentication",
      rows: [
        { name: "authmode", label: "Server", type: "multi", options: (o) => o.authmode ?? [], help: 'Select one or more authentication servers to validate user credentials against. Multiple servers can make sense with remote authentication methods to provide a fallback during connectivity issues. When nothing is specified the default of "Local Database" is used.' },
        { name: "sudo_allow_wheel", label: "Sudo", type: "select", options: [["", "Disallow"], ["1", "Ask password"], ["2", "No password"]], help: "Permit sudo usage for administrators with shell access." },
        { name: "sudo_allow_group", label: "", type: "select", options: (o) => [["", "wheel"], ...(o.groups ?? []).map((group) => [group, `wheel, ${group}`])], help: 'Select the allowed groups for sudo usage. The "wheel" group is always set for recovery purposes and an additional local group can be selected at will.' },
        { name: "user_allow_gen_token", label: "User OTP seed", type: "multi", options: (o) => (o.groups ?? []).map((group) => [group, group]), help: "Permit users to generate their own OTP seed in the password page." },
      ],
    },
    {
      title: "Deployment",
      rows: [
        { name: "deployment", label: "Deployment type", type: "select", options: [["", "Production"], ["development", "Development"]], help: "Set the deployment type of this OPNsense instance." },
        { name: "noroot", label: "Strict security", type: "checkbox", text: "(Experimental)", help: "Stricten security by running the webserver as non root user, not all components may be compatible with this feature." },
      ],
    },
  ];
};

function Reloading({ url, onClose }) {
  useEffect(() => {
    const timer = setTimeout(onClose, 20000);
    return () => clearTimeout(timer);
  }, []);
  return (
    <Modal title="The changes have been applied successfully." onClose={onClose}>
      <p>The web GUI is reloading at the moment, please wait... <LoaderCircle size={14} className="spin" /></p>
      <p>If the page does not reload go here: <a href={url} target="_blank" rel="noreferrer">{url}</a></p>
    </Modal>
  );
}

export function SystemAdministration() {
  const [reloading, setReloading] = useState(null);
  const [warn, setWarn] = useState(null);
  const onSaved = (response) => {
    if (!response.restart_webgui) return;
    const host = window.location.hostname.includes(":") ? `[${window.location.hostname}]` : window.location.hostname;
    const url = response.port ? `${response.protocol}://${host}:${response.port}/system_advanced_admin.php` : `${response.protocol}://${host}/system_advanced_admin.php`;
    setReloading(url);
  };
  // PHP warns once when listen interfaces are chosen for the web GUI.
  const beforeSave = (values, stored) => new Promise((resolve) => {
    const chosen = asList(values.webguiinterfaces);
    if (!chosen.length || asList(stored.webguiinterfaces).length) return resolve(true);
    setWarn({ resolve });
  });
  return (
    <>
      <LegacyPage endpoint="/api/core/system_advanced_admin" sections={adminSections} onSaved={onSaved} beforeSave={beforeSave} />
      {warn ? (
        <Modal title="Warning!" onClose={() => { warn.resolve(false); setWarn(null); }}
          footer={<><div className="grow" /><button type="button" className="btn" onClick={() => { warn.resolve(false); setWarn(null); }}>Use the default</button><button type="button" className="btn danger" onClick={() => { warn.resolve(true); setWarn(null); }}>I know what I am doing</button></>}>
          <p>Changing the listen interfaces of the web GUI may prevent you from accessing this page if you continue. It is recommended to keep this set to the default unless you know what you are doing.</p>
        </Modal>
      ) : null}
      {reloading ? <Reloading url={reloading} onClose={() => setReloading(null)} /> : null}
    </>
  );
}

// ---------------------------------------------------------------- Miscellaneous

const MODE_ROWS = [
  ["powerd_ac_mode", "On AC Power Mode"],
  ["powerd_battery_mode", "On Battery Power Mode"],
  ["powerd_normal_mode", "On Normal Power Mode"],
];

const miscSections = () => [
  {
    title: "Cryptography settings",
    rows: [
      { name: "crypto_hardware", label: "Hardware acceleration", type: "multi", placeholder: "None", options: (o) => o.crypto_hardware ?? [], help: "A cryptographic accelerator module will use hardware support to speed up some cryptographic functions on systems which have the chip. Do not enable this option if you have a Hifn cryptographic acceleration card, as this will take precedence and the Hifn card will not be used. Acceleration should be automatic for IPsec when using a cipher supported by your chip, such as AES-128. If you do not have a crypto chip in your system, this option will have no effect. To unload the selected module, set this option to 'none' and then reboot." },
    ],
  },
  {
    title: "Thermal Sensors",
    rows: [
      { name: "thermal_hardware", label: "Hardware", type: "select", options: (o) => [["", "None/ACPI"], ...(o.thermal_hardware ?? [])], help: "If you have a supported CPU, selecting a themal sensor will load the appropriate driver to read its temperature. Setting this to 'None' will attempt to read the temperature from an ACPI-compliant motherboard sensor instead, if one is present. If you do not have a supported thermal sensor chip in your system, this option will have no effect. To unload the selected module, set this option to 'none' and then reboot." },
    ],
  },
  {
    title: "Power Savings",
    rows: [
      { name: "powerd_enable", label: "Use PowerD", type: "checkbox", help: "The powerd utility monitors the system state and sets various power control options accordingly. It offers four modes (maximum, minimum, adaptive and hiadaptive) that can be individually selected while on AC power or batteries. The modes maximum, minimum, adaptive and hiadaptive may be abbreviated max, min, adp, hadp. Maximum mode chooses the highest performance values. Minimum mode selects the lowest performance values to get the most power savings. Adaptive mode attempts to strike a balance by degrading performance when the system appears idle and increasing it when the system is busy. It offers a good balance between a small performance loss for greatly increased power savings. Hiadaptive mode is alike adaptive mode, but tuned for systems where performance and interactivity are more important than power consumption. It raises frequency faster, drops slower and keeps twice lower CPU load." },
      ...MODE_ROWS.map(([name, label]) => ({ name, label, type: "select", options: (o) => o.power_modes ?? [], help: name === "powerd_normal_mode" ? 'If the powerd utility can not determine the power state it uses "normal" for control.' : undefined })),
    ],
  },
  {
    title: "Disk / Memory Settings (reboot to apply changes)",
    rows: [
      { name: "use_swap_file", label: "Swap file", type: "checkbox", text: "Add a 2 GB swap file to the system" },
      { name: "use_mfs_var", label: "/var/log RAM disk", type: "checkbox", text: "Use memory file system for /var/log", help: "Set this if you wish to use /var/log as a RAM disk (memory file system disks) rather than using the hard disk. Setting this will cause the log data to be lost on reboot." },
      { name: "max_mfs_var", label: "/var/log RAM usage", placeholder: "50", help: 'Percentage of RAM used for the respective memory disk. A value of "0" means unlimited, which will additionally include all swap space.' },
      { name: "use_mfs_tmp", label: "/tmp RAM disk", type: "checkbox", text: "Use memory file system for /tmp", help: "Set this if you wish to use /tmp as a RAM disk (memory file system disk) rather than using the hard disk." },
      { name: "max_mfs_tmp", label: "/tmp RAM usage", placeholder: "50", help: 'Percentage of RAM used for the respective memory disk. A value of "0" means unlimited, which will additionally include all swap space.' },
    ],
  },
  {
    title: "System Sounds",
    rows: [
      { name: "disablebeep", label: "Startup/Shutdown Sound", type: "checkbox", text: "Disable the startup/shutdown beep", help: "When this is checked, startup and shutdown sounds will no longer play." },
    ],
  },
];

export function SystemMiscellaneous() {
  return <LegacyPage endpoint="/api/core/system_advanced_misc" sections={miscSections} />;
}
