// Services: OpenDNS (services_opendns.php). API: the page's $pconfig / form post (areas/services/legacy.rs).
import { useEffect, useState, useTransition } from "react";
import { LoaderCircle } from "lucide-react";
import { getJson, postJson } from "../../lib/api.js";
import { Skeleton, useToast } from "../../components/ui.jsx";

function Row({ label, help, children }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="field">
      <div className="field-label">
        <label>{label}</label>
        {help ? (
          <button type="button" className={open ? "icon help on" : "icon help"} aria-label={`Help for ${label}`} onClick={() => setOpen(!open)}>
            i
          </button>
        ) : null}
      </div>
      <div className="field-control">
        {children}
        {open && help ? <p className="field-help">{help}</p> : null}
      </div>
    </div>
  );
}

export function OpenDns() {
  const toast = useToast();
  const [form, setForm] = useState(null);
  const [errors, setErrors] = useState([]);
  const [results, setResults] = useState(null);
  const [busy, start] = useTransition();
  useEffect(() => {
    getJson("/api/opendns/settings/general").then((data) => {
      const p = data?.opendns ?? {};
      setForm({ enable: Boolean(p.enable), standalone: Boolean(p.standalone), username: p.username ?? "", password: p.password ?? "", host: p.host ?? "" });
    });
  }, []);
  if (!form) return <section className="panel"><Skeleton rows={5} /></section>;
  const set = (key, value) => setForm((current) => ({ ...current, [key]: value }));
  const submit = (test) =>
    start(async () => {
      const post = { enable: form.enable ? "yes" : "", standalone: form.standalone ? "yes" : "", username: form.username, password: form.password, host: form.host };
      if (test) post.test = "Test/Update";
      const data = await postJson("/api/opendns/settings/general", { opendns: post });
      setErrors(data?.input_errors ?? []);
      if (test) setResults(data?.test_results ?? []);
      else if (data?.result === "saved") toast("The changes have been applied successfully.");
    });
  return (
    <>
      {errors.length ? <div className="notice bad">{errors.map((text) => <div key={text}>{text}</div>)}</div> : null}
      <form className="panel settings" onSubmit={(event) => { event.preventDefault(); submit(false); }}>
        <header className="panel-head">
          <h2>OpenDNS Setup</h2>
        </header>
        <fieldset>
          <Row label="Enable" help="Enable or disable the OpenDNS service. This will override the DNS servers configured in System: Settings: General unless Standalone is selected.">
            <label className="inline-switch" style={{ display: "flex", gap: 6 }}>
              <input type="checkbox" checked={form.enable} onChange={(event) => set("enable", event.target.checked)} /> Filter DNS requests using OpenDNS
            </label>
          </Row>
          <Row label="Standalone" help="Standalone mode leaves the system DNS servers in place so that a resolver or forwarder can use OpenDNS via its own settings.">
            <label className="inline-switch" style={{ display: "flex", gap: 6 }}>
              <input type="checkbox" checked={form.standalone} onChange={(event) => set("standalone", event.target.checked)} /> Do not alter system DNS server settings
            </label>
          </Row>
          <Row label="Username" help="Signon Username to log into your OpenDNS dashboard. It is used to automatically update the IP address of the registered network.">
            <input aria-label="Username" value={form.username} onChange={(event) => set("username", event.target.value)} />
          </Row>
          <Row label="Password">
            <input aria-label="Password" type="password" autoComplete="new-password" value={form.password} onChange={(event) => set("password", event.target.value)} />
          </Row>
          <Row label="Network" help="Enter the network name configured on the Networks Dashboard of OpenDNS under 'Manage your networks'. Used to update the node's IP address whenever the WAN interface changes its IP address.">
            <input aria-label="Network" value={form.host} onChange={(event) => set("host", event.target.value)} />
          </Row>
          {results ? (
            <Row label="Test result">
              <div>{results.map((line, index) => <div key={index}>{line}</div>)}</div>
            </Row>
          ) : null}
        </fieldset>
        <div className="savebar">
          <span />
          <button type="submit" className="btn primary" disabled={busy}>{busy ? <LoaderCircle size={15} className="spin" /> : null} Save</button>
          <button type="button" className="btn" disabled={busy} onClick={() => submit(true)}>Test/Update</button>
        </div>
      </form>
    </>
  );
}
