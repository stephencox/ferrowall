// Services: Unbound DNS (views/OPNsense/Unbound/*.volt).
import { useEffect, useState, useTransition } from "react";
import { LoaderCircle } from "lucide-react";
import { getJson, postJson } from "../../lib/api.js";
import { MvcForm, MvcGrid, ServiceBar, Tabs, ApplyButton, gridColumns } from "./kit.jsx";
import { LogView } from "./logs.jsx";

const S = "/api/unbound/settings";
const APPLY = "/api/unbound/service/reconfigure";

function crud(noun) {
  return {
    search: `${S}/search_${noun}`,
    get: `${S}/get_${noun}`,
    set: `${S}/set_${noun}`,
    add: `${S}/add_${noun}`,
    del: `${S}/del_${noun}`,
    toggle: `${S}/toggle_${noun}`,
  };
}

function ApplyBar({ url = APPLY, note, onDone }) {
  return (
    <div className="panel services-applybar savebar">
      <span>{note ?? "Apply the saved changes to the running service."}</span>
      <div className="grow" />
      <ApplyButton url={url} onDone={onDone} />
    </div>
  );
}

export function UnboundGeneral() {
  const [tick, setTick] = useState(0);
  return (
    <>
      <ServiceBar module="unbound" refreshKey={tick} />
      <MvcForm
        title="General"
        get={`${S}/get`}
        set={`${S}/set`}
        root="unbound"
        form="Unbound/general"
        apply="/api/unbound/service/reconfigure_general"
        mode="apply"
        onSaved={(_, applied) => applied && setTick((value) => value + 1)}
      />
    </>
  );
}

export function UnboundAdvanced() {
  const [tick, setTick] = useState(0);
  return (
    <>
      <ServiceBar module="unbound" refreshKey={tick} />
      <MvcForm
        title="Advanced"
        get={`${S}/get`}
        set={`${S}/set`}
        root="unbound"
        form="Unbound/advanced"
        apply={APPLY}
        mode="apply"
        hide={(values) =>
          values["advanced.serveexpired"] === "1"
            ? []
            : ["advanced.serveexpiredreplyttl", "advanced.serveexpiredttl", "advanced.serveexpiredttlreset", "advanced.serveexpiredclienttimeout"]
        }
        onSaved={(_, applied) => applied && setTick((value) => value + 1)}
      />
    </>
  );
}

export function UnboundAcl() {
  const [tick, setTick] = useState(0);
  return (
    <>
      <ServiceBar module="unbound" refreshKey={tick} />
      <MvcForm get={`${S}/get`} set={`${S}/set`} root="unbound" form="Unbound/acl" autosave={["acls.default_action"]} footer={false} />
      <MvcGrid title="Access Control Lists" api={crud("acl")} record="acl" form="Unbound/dialogAcl" noun="ACL" dialogTitle="Edit ACL" apply={APPLY} />
      <ApplyBar onDone={() => setTick((value) => value + 1)} />
    </>
  );
}

const RR_HIDE = {
  A: ["txtdata", "mx", "mxprio"],
  AAAA: ["txtdata", "mx", "mxprio"],
  MX: ["txtdata", "server", "addptr"],
  TXT: ["server", "mx", "mxprio", "addptr"],
};

export function UnboundOverrides() {
  const [tick, setTick] = useState(0);
  const alias = {
    api: crud("host_alias"),
    record: "alias",
    form: "Unbound/dialogHostAlias",
    noun: "host override alias",
    title: "Edit Host Override Alias",
  };
  // getFormGrid('dialogHostOverride'), with the volt's mxformatter on the value column.
  const columns = gridColumns("Unbound/dialogHostOverride").map((column) =>
    column.id === "server" ? { ...column, render: (row) => (row.mx ? `${row.mx} (prio ${row.mxprio})` : row["%server"] ?? row.server ?? "") } : column,
  );

  return (
    <>
      <ServiceBar module="unbound" refreshKey={tick} />
      <MvcGrid
        title="Host Overrides"
        api={crud("host_override")}
        record="host"
        form="Unbound/dialogHostOverride"
        columns={columns}
        noun="host override"
        dialogTitle="Edit Host Override"
        apply={APPLY}
        selectable={false}
        pageSizes={[7, 20, 50, 100, 200, 500]}
        hide={(values) => (RR_HIDE[values.rr] ?? []).filter(Boolean)}
        rowApi={(row) => (row.isAlias ? alias : null)}
        rowActions={(row, { edit }) =>
          row.isAlias ? null : (
            <button type="button" className="icon" title="Add Alias" aria-label="Add Alias" onClick={() => edit({ uuid: null, spec: alias, query: `host=${row.uuid}` })}>
              +
            </button>
          )
        }
        footerNote="Entries in this section override individual results from the forwarders. Use these for changing DNS results or for adding custom DNS records. Keep in mind that all resource record types (i.e. A, AAAA, MX, etc. records) of a specified host below are being overwritten."
      />
      <ApplyBar onDone={() => setTick((value) => value + 1)} />
    </>
  );
}

function Nameservers() {
  const [servers, setServers] = useState(null);
  useEffect(() => {
    getJson(`${S}/get_nameservers`).then(setServers).catch(() => setServers([]));
  }, []);
  if (servers === null) return null;
  const list = Array.isArray(servers) ? servers : [];
  return (
    <div className="field">
      <div className="field-label" />
      <div className="field-control">
        {list.length && !list.includes("") ? (
          <p>
            The following nameservers are used: <b>{list.join(", ")}</b>
          </p>
        ) : (
          <p>
            There are no system nameservers configured. Please do so in <a href="#/system_general.php">System: Settings: General</a>
          </p>
        )}
      </div>
    </div>
  );
}

function Forwarding({ kind }) {
  const [tick, setTick] = useState(0);
  const [enabled, setEnabled] = useState(false);
  const noun = kind === "forward" ? "forward" : "dot";
  return (
    <>
      <ServiceBar module="unbound" refreshKey={tick} />
      <MvcForm
        get={`${S}/get`}
        set={`${S}/set`}
        root="unbound"
        form="Unbound/forwarding"
        autosave={["forwarding.enabled"]}
        footer={false}
        hide={() => ["forwarding.info"]}
        onLoaded={(values) => setEnabled(values["forwarding.enabled"] === "1")}
        onSaved={(values) => setEnabled(values["forwarding.enabled"] === "1")}
        extra={enabled ? <Nameservers /> : null}
      />
      <MvcGrid
        title="Custom forwarding"
        api={crud(noun)}
        record="dot"
        form="Unbound/dialogDot"
        noun="server"
        dialogTitle="Edit server"
        apply={APPLY}
        hide={() => (kind === "forward" ? ["verify"] : ["forward_tcp_upstream"])}
        footerNote={'Please note that entries without a specific domain (and thus all domains) specified in both Query Forwarding and DNS over TLS are considered duplicates, DNS over TLS will be preferred. If "Use System Nameservers" is checked, Unbound will use the DNS servers entered in System->Settings->General or those obtained via DHCP or PPP on WAN if the "Allow DNS server list to be overridden by DHCP/PPP on WAN" is checked.'}
      />
      <ApplyBar onDone={() => setTick((value) => value + 1)} />
    </>
  );
}

export const UnboundForward = () => <Forwarding kind="forward" />;
export const UnboundDot = () => <Forwarding kind="dot" />;

function Tester() {
  const [domain, setDomain] = useState("");
  const [src, setSrc] = useState("");
  const [result, setResult] = useState(undefined);
  const [busy, start] = useTransition();
  return (
    <section className="panel">
      <table className="services-kv">
        <thead>
          <tr>
            <th>Property</th>
            <th>Value</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <td>Domain</td>
            <td>
              <input aria-label="Domain" value={domain} onChange={(event) => setDomain(event.target.value)} />
            </td>
          </tr>
          <tr>
            <td>Source</td>
            <td>
              <input aria-label="Source" value={src} onChange={(event) => setSrc(event.target.value)} />
            </td>
          </tr>
          <tr>
            <td />
            <td>
              <button
                type="button"
                className="btn primary"
                disabled={busy}
                onClick={() =>
                  start(async () => {
                    setResult(await postJson("/api/unbound/diagnostics/test_blocklist", { domain, src }).catch(() => null));
                  })
                }
              >
                Test {busy ? <LoaderCircle size={14} className="spin" /> : null}
              </button>
            </td>
          </tr>
        </tbody>
      </table>
      {result !== undefined ? (
        <div className="services-body">
          <span>Result</span>
          {result && (result.status !== undefined || result.action !== undefined) ? <pre className="services-pre">{JSON.stringify(result, null, 2)}</pre> : <span> -</span>}
        </div>
      ) : null}
    </section>
  );
}

export function UnboundDnsbl() {
  const [tick, setTick] = useState(0);
  return (
    <>
      <ServiceBar module="unbound" refreshKey={tick} />
      <Tabs
        hashTabs
        tabs={[
          {
            id: "blocklists",
            label: "Blocklists",
            render: () => (
              <>
                <MvcGrid title="Blocklists" api={crud("dnsbl")} record="blocklist" form="Unbound/dnsbl" noun="blocklist" dialogTitle="Edit Blocklist" apply="/api/unbound/service/dnsbl" />
                <ApplyBar url="/api/unbound/service/dnsbl" note="After changing settings, please remember to apply in order to update the blocklists." onDone={() => setTick((value) => value + 1)} />
              </>
            ),
          },
          { id: "blocklist_tester", label: "Tester", render: () => <Tester /> },
        ]}
      />
    </>
  );
}

const THREAD = {
  recursion: { time: { avg: "Recursion time (average)", median: "Recursion time (median)" } },
  tcpusage: "TCP usage",
  num: {
    queries_ip_ratelimited: "IP ratelimited queries",
    recursivereplies: "Recursive replies",
    cachemiss: "Cache misses",
    cachehits: "Cache hits",
    expired: "Serve expired",
    prefetch: "Prefetch",
    queries: "Queries",
  },
  requestlist: {
    avg: "Request queue avg",
    max: "Request queue max",
    overwritten: "Request queue overwritten",
    exceeded: "Request queue exceeded",
    current: { all: "Request queue size (all)", user: "Request queue size (client)" },
  },
};
const TIME = { now: "Now", up: "Uptime", elapsed: "Elapsed" };

function descRows(data, map, out = []) {
  for (const [key, label] of Object.entries(map)) {
    if (typeof label === "object") descRows(data?.[key], label, out);
    else out.push([label, data?.[key]]);
  }
  return out;
}

function StatTable({ title, rows }) {
  return (
    <section className="panel">
      <header className="panel-head">
        <h2>{title}</h2>
      </header>
      <div className="services-body">
        <table className="services-kv">
          <tbody>
            {rows.map(([label, value]) => (
              <tr key={label}>
                <th>{label}:</th>
                <td className="mono">{value === undefined ? "undefined" : String(value)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}

export function UnboundStats() {
  const [data, setData] = useState(null);
  const [auto, setAuto] = useState(true);
  useEffect(() => {
    let live = true;
    const load = () => getJson("/api/unbound/diagnostics/stats").then((response) => live && setData(response)).catch(() => {});
    load();
    const timer = setInterval(() => auto && load(), 10000);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [auto]);
  const stats = data?.data ?? {};
  const keys = Object.keys(stats).sort((a, b) => {
    const order = ["total", "time"];
    return (order.includes(a) ? order.indexOf(a) : 999) - (order.includes(b) ? order.indexOf(b) : 999);
  });
  return (
    <>
      <ServiceBar module="unbound" />
      <div className="services-toolbar" style={{ justifyContent: "flex-end", marginBottom: 10 }}>
        <label className="inline-switch">
          <input type="checkbox" checked={auto} onChange={(event) => setAuto(event.target.checked)} /> Auto refresh
        </label>
      </div>
      {data && data.status !== "ok" ? <div className="notice bad">Unbound statistics are not available (status: {data.status}).</div> : null}
      {keys
        .filter((key) => key === "total" || key.startsWith("thread"))
        .map((key) => (
          <StatTable key={key} title={key === "total" ? "Total" : `Thread ${key.slice(6)}`} rows={descRows(stats[key], THREAD)} />
        ))}
      {stats.time ? <StatTable title="Times" rows={descRows(stats.time, TIME)} /> : null}
    </>
  );
}

export const ResolverLog = () => <LogView scope="resolver" />;
