// Reporting: Unbound DNS (/ui/unbound/overview), following the 26.7
// overview.volt: Overview / Details / Settings tabs, the service control
// buttons, the stats form (forms/dnsreporting.xml) with Apply and Reset DNS
// Data, the query and client charts, the top domain lists and the policy
// quick-action dialog. API calls are the ones the Volt page makes.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, ChevronUp, LoaderCircle, Play, RotateCw, Search, Settings2, Square, X } from "lucide-react";
import { Field } from "../../components/Field.jsx";
import { Modal, useToast } from "../../components/ui.jsx";
import { TimeSeriesChart, fullTime, slotColor, useWidth } from "../../components/charts.jsx";
import { failure, getJson, postJson, saved } from "../../lib/api.js";
import { forms } from "../../lib/meta.js";

const API = "/api/unbound/overview";
const PERIODS = [
  ["24", "24 Hours"],
  ["12", "12 Hours"],
  ["1", "1 Hour"],
];
const DOMAIN_COUNTS = ["10", "25", "50", "75", "100"];
const intervalFor = (period) => (String(period) === "1" ? 60 : 600);

// The Volt page keeps these in localStorage under the same keys.
function remembered(key, fallback) {
  try {
    return localStorage.getItem(`api.unbound.overview.${key}`) ?? fallback;
  } catch {
    return fallback;
  }
}
function remember(key, value) {
  try {
    localStorage.setItem(`api.unbound.overview.${key}`, String(value));
  } catch {
    // Preference only.
  }
}

const count = (value) => (value == null ? "–" : Number(value).toLocaleString());

export function UnboundOverview() {
  const [enabled, setEnabled] = useState(null);
  const [tab, setTab] = useState("overview");
  const [drill, setDrill] = useState(null);
  const [round, setRound] = useState(0);
  const [service, setService] = useState(0);

  // reset() in the Volt page: check is_enabled and show the matching tabs.
  const reset = useCallback(async () => {
    try {
      const data = await getJson(`${API}/is_enabled`);
      const on = data?.enabled != null && String(data.enabled) !== "0";
      setEnabled(on);
      setTab(on ? "overview" : "settings");
    } catch {
      setEnabled(false);
      setTab("settings");
    }
    setDrill(null);
    setRound((value) => value + 1);
  }, []);

  useEffect(() => {
    reset();
  }, [reset]);

  const tabs = [
    ["overview", "Overview", enabled],
    ["details", "Details", enabled],
    ["settings", "Settings", true],
  ].filter(([, , shown]) => shown);

  return (
    <>
      <ServiceControl refresh={service} />
      {enabled === false ? (
        <div className="lobby-unbound-info" role="status">
          Local gathering of statistics is not enabled.
        </div>
      ) : null}
      <section className="panel lobby-unbound">
        <header className="panel-head">
          <div className="segmented-tabs" role="tablist">
            {tabs.map(([id, label]) => (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={tab === id}
                onClick={() => {
                  // Opening the overview drops a client drill-down, as in PHP.
                  if (id === "overview") setDrill(null);
                  setTab(id);
                }}
              >
                {label}
              </button>
            ))}
          </div>
        </header>
        {enabled == null ? <p className="faint pad">Loading…</p> : null}
        {enabled && tab === "overview" ? (
          <OverviewTab
            key={round}
            onDrill={(next) => {
              setDrill(next);
              setTab("details");
            }}
          />
        ) : null}
        {enabled && tab === "details" ? <DetailsTab drill={drill} clearDrill={() => setDrill(null)} /> : null}
        {/* Loaded with the page, as mapDataToFormUI does, and shown on its tab. */}
        <div hidden={tab !== "settings"}>
          <SettingsTab
            onApplied={() => {
              setService((value) => value + 1);
              reset();
            }}
          />
        </div>
      </section>
    </>
  );
}

// ---------- service control (updateServiceControlUI('unbound')) ----------
function ServiceControl({ refresh }) {
  const toast = useToast();
  const [status, setStatus] = useState(null);
  const [busy, setBusy] = useState("");

  const load = useCallback(async () => {
    try {
      setStatus(await postJson("/api/unbound/service/status", {}));
    } catch {
      setStatus(null);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load, refresh]);

  async function run(action) {
    setBusy(action);
    try {
      const data = await postJson(`/api/unbound/service/${action}`, {});
      if (data?.response && data.response !== "OK") toast(String(data.response), "bad");
    } finally {
      setBusy("");
      load();
    }
  }

  const state = status?.status;
  if (!state) return null;
  const captions = status.widget ?? {};
  const button = (action, Icon, label) => (
    <button type="button" className="btn small" disabled={!!busy} onClick={() => run(action)} title={label} aria-label={label}>
      {busy === action ? <LoaderCircle size={14} className="spin" /> : <Icon size={14} />}
      {label}
    </button>
  );
  return (
    <div className="lobby-unbound-service" data-region="service">
      <span className={`lobby-unbound-state ${state}`}>
        {state === "running" ? <Play size={12} /> : <Square size={12} />} Unbound DNS {state}
      </span>
      {state === "running" ? button("restart", RotateCw, captions.caption_restart ?? "Restart") : null}
      {state === "running" ? button("stop", Square, captions.caption_stop ?? "Stop") : null}
      {state === "stopped" ? button("start", Play, captions.caption_start ?? "Start") : null}
    </div>
  );
}

// ---------- Overview ----------
function OverviewTab({ onDrill }) {
  const [maxDomains, setMaxDomains] = useState(() => remembered("extendeddomains", "10"));
  const [totals, setTotals] = useState(null);
  const [policies, setPolicies] = useState(null);
  const [dialog, setDialog] = useState(null);
  const [loading, setLoading] = useState(false);

  const loadTotals = useCallback(async () => {
    setLoading(true);
    try {
      const [data, rules] = await Promise.all([getJson(`${API}/totals/${maxDomains}`), getJson(`${API}/get_policies`)]);
      setTotals(data);
      setPolicies(rules);
    } finally {
      setLoading(false);
    }
  }, [maxDomains]);

  useEffect(() => {
    loadTotals();
  }, [loadTotals]);

  const start = totals?.start_time ? new Date(Number(totals.start_time) * 1000).toLocaleString() : "";
  const policiesOn = Object.values(policies ?? {}).some((policy) => policy?.enabled === "1");

  return (
    <div className="lobby-unbound-overview">
      <h3 className="lobby-unbound-banner">{start ? `Starting from ${start}` : " "}</h3>
      <div className="lobby-unbound-counters">
        <Counter label="Total" value={totals ? count(totals.total) : "–"} tone="ok" />
        <Counter label="Resolved" value={totals?.resolved ? `${count(totals.resolved.total)} (${totals.resolved.pcnt}%)` : "–"} tone="info" />
        <Counter label="Blocked" value={totals?.blocked ? `${count(totals.blocked.total)} (${totals.blocked.pcnt}%)` : "–"} tone="bad" />
        <Counter label="Size of blocklist" value={totals ? count(totals.blocklist_size) : "–"} tone="primary" />
      </div>
      <QueryChart />
      <ClientChart onDrill={onDrill} />
      <div className="lobby-unbound-chart-head">
        <label className="inline-field">
          <b>Number of domains</b>
          <select
            value={maxDomains}
            disabled={loading}
            onChange={(event) => {
              remember("extendeddomains", event.target.value);
              setMaxDomains(event.target.value);
            }}
          >
            {DOMAIN_COUNTS.map((value) => (
              <option key={value} value={value}>
                {value}
              </option>
            ))}
          </select>
        </label>
        {loading ? <LoaderCircle size={15} className="spin" /> : null}
      </div>
      <div className="lobby-unbound-tops">
        <TopList title="Top passed domains" rows={totals?.top} max={Number(maxDomains)} policies={policies} policiesOn={policiesOn} action="Pass" onAction={setDialog} />
        <TopList title="Top blocked domains" rows={totals?.top_blocked} max={Number(maxDomains)} policies={policies} policiesOn={policiesOn} action="Block" onAction={setDialog} />
      </div>
      {dialog ? <PolicyDialog {...dialog} onClose={() => setDialog(null)} /> : null}
    </div>
  );
}

function Counter({ label, value, tone }) {
  return (
    <div className={`lobby-unbound-counter ${tone}`}>
      <strong>{value}</strong>
      <span>{label}</span>
    </div>
  );
}

function TopList({ title, rows, max, policies, policiesOn, action, onAction }) {
  const entries = Object.entries(rows && !Array.isArray(rows) ? rows : {});
  const items = [];
  for (let index = 0; index < max; index += 1) {
    const entry = entries[index];
    if (!entry) {
      items.push(
        <li key={`empty-${index}`} className="lobby-unbound-top-row faint">
          <span>{index + 1}.</span>
          <span className="lobby-unbound-top-count">0 (0.0%)</span>
        </li>,
      );
      continue;
    }
    const [domain, stat] = entry;
    const uuid = action === "Block" ? stat.latest_policy_uuid : "";
    const policy = uuid && policies?.[uuid] ? ` (${policies[uuid].description})` : "";
    items.push(
      <li key={domain} className="lobby-unbound-top-row">
        <span className="lobby-unbound-top-domain">
          {index + 1}. {domain}
          {policy}
        </span>
        <span className="lobby-unbound-top-count">
          {stat.total} ({stat.pcnt}%)
          {policiesOn ? (
            <button type="button" className="icon" title="Quick action" aria-label={`Quick action for ${domain}`} onClick={() => onAction({ domain, uuid, appliedAction: action, blocklist: stat })}>
              <Settings2 size={14} />
            </button>
          ) : null}
        </span>
      </li>,
    );
  }
  return (
    <div className="lobby-unbound-top">
      <h3>{title}</h3>
      <ol>{items}</ol>
    </div>
  );
}

// Logarithmic option: the shared chart is linear, so plot log10(v + 1) and
// label the axis and tooltip with the original counts.
const toLog = (value) => (value == null ? null : Math.log10(Number(value) + 1));
const fromLog = (value) => Math.max(0, Math.round(10 ** value - 1)).toLocaleString();

function PeriodControls({ period, setPeriod, log, setLog, title, periodKey, logKey }) {
  return (
    <div className="lobby-unbound-chart-head">
      <label className="inline-field">
        <b>{title}</b>
        <select
          value={period}
          onChange={(event) => {
            remember(periodKey, event.target.value);
            setPeriod(event.target.value);
          }}
        >
          {PERIODS.map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
      </label>
      <div className="grow" />
      <label className="inline-field">
        <input
          type="checkbox"
          checked={log}
          onChange={(event) => {
            remember(logKey, event.target.checked);
            setLog(event.target.checked);
          }}
        />
        Logarithmic
      </label>
    </div>
  );
}

function QueryChart() {
  const [period, setPeriod] = useState(() => remembered("timeperiod", "24"));
  const [log, setLog] = useState(() => remembered("logqchart", "false") === "true");
  const [data, setData] = useState(null);

  useEffect(() => {
    let alive = true;
    getJson(`${API}/rolling/${period}`).then((body) => alive && setData(body)).catch(() => alive && setData({}));
    return () => {
      alive = false;
    };
  }, [period]);

  const series = useMemo(() => {
    const points = Object.entries(data && !Array.isArray(data) ? data : {}).map(([ts, row]) => [Number(ts) * 1000, row]);
    const pick = (key) => points.map(([t, row]) => [t, log ? toLog(row?.[key]) : Number(row?.[key] ?? 0)]);
    return [
      { key: "total", label: "Total", slot: 0, values: pick("total") },
      { key: "blocked", label: "Blocked", slot: 1, values: pick("blocked") },
    ];
  }, [data, log]);

  return (
    <div className="lobby-unbound-chart">
      <PeriodControls period={period} setPeriod={setPeriod} log={log} setLog={setLog} title="Queries over the last" periodKey="timeperiod" logKey="logqchart" />
      <TimeSeriesChart
        series={series}
        area={false}
        format={log ? fromLog : (value) => Math.round(value).toLocaleString()}
        empty={data ? "No queries in this period." : "Loading…"}
      />
    </div>
  );
}

function ClientChart({ onDrill }) {
  const [period, setPeriod] = useState(() => remembered("timeperiodclients", "24"));
  const [log, setLog] = useState(() => remembered("logcchart", "false") === "true");
  const [data, setData] = useState(null);

  useEffect(() => {
    let alive = true;
    getJson(`${API}/rolling/${period}/1`).then((body) => alive && setData(body)).catch(() => alive && setData({}));
    return () => {
      alive = false;
    };
  }, [period]);

  return (
    <div className="lobby-unbound-chart">
      <PeriodControls period={period} setPeriod={setPeriod} log={log} setLog={setLog} title="Top 10 client activity over the last" periodKey="timeperiodclients" logKey="logcchart" />
      <BubbleChart data={data} log={log} interval={intervalFor(period)} onPick={(pick) => onDrill({ ...pick, interval: intervalFor(period) })} />
    </div>
  );
}

/** formatClientData + the Chart.js bubble chart: one colour per client, click to drill down. */
function BubbleChart({ data, log, interval, onPick }) {
  const box = useRef(null);
  const width = useWidth(box);
  const [hover, setHover] = useState(null);
  const height = 260;
  const margin = { top: 12, right: 16, bottom: 26, left: 52 };

  const { clients, points, times } = useMemo(() => {
    const buckets = Object.entries(data && !Array.isArray(data) ? data : {}).map(([ts, row]) => [Number(ts) * 1000, row && !Array.isArray(row) ? row : {}]);
    const ips = [...new Set(buckets.flatMap(([, row]) => Object.keys(row)))];
    const list = ips.map((ip, slot) => {
      const named = buckets.find(([, row]) => row[ip]?.hostname);
      return { ip, label: named ? named[1][ip].hostname : ip, slot };
    });
    const dots = [];
    for (const [t, row] of buckets) {
      for (const client of list) {
        if (row[client.ip]) dots.push({ t, value: Number(row[client.ip].count), client });
      }
    }
    return { clients: list, points: dots, times: buckets.map(([t]) => t) };
  }, [data]);

  if (!data || !times.length) {
    return (
      <div ref={box} className="lobby-unbound-bubbles">
        <p className="faint pad">{data ? "No client activity in this period." : "Loading…"}</p>
      </div>
    );
  }

  const lo = times[0];
  const hi = times.at(-1) + interval * 1000;
  const plotW = Math.max(10, width - margin.left - margin.right);
  const plotH = height - margin.top - margin.bottom;
  const scale = (value) => (log ? Math.log10(value + 1) : value);
  const max = Math.max(1, ...points.map((point) => scale(point.value)));
  const x = (t) => margin.left + ((t - lo) / Math.max(1, hi - lo)) * plotW;
  const y = (value) => margin.top + plotH - (scale(value) / max) * plotH;
  const yTicks = [0, 0.25, 0.5, 0.75, 1].map((f) => (log ? Math.round(10 ** (f * max) - 1) : Math.round(f * max)));
  const xCount = Math.max(2, Math.floor(plotW / 110));
  const xTicks = Array.from({ length: xCount + 1 }, (_, i) => lo + ((hi - lo) * i) / xCount);
  const pad = (n) => String(n).padStart(2, "0");
  const hm = (t) => `${pad(new Date(t).getHours())}:${pad(new Date(t).getMinutes())}`;

  return (
    <div ref={box} className="lobby-unbound-bubbles">
      <svg width={width} height={height} role="img" aria-label="Top 10 client activity">
        {[...new Set(yTicks)].map((tick) => (
          <g key={`y${tick}`}>
            <line x1={margin.left} x2={margin.left + plotW} y1={y(tick)} y2={y(tick)} className="lobby-unbound-grid" />
            <text x={margin.left - 8} y={y(tick)} dy="0.32em" textAnchor="end" className="lobby-unbound-axis">
              {tick.toLocaleString()}
            </text>
          </g>
        ))}
        {xTicks.map((tick) => (
          <text key={`x${tick}`} x={x(tick)} y={height - 6} textAnchor="middle" className="lobby-unbound-axis">
            {hm(tick)}
          </text>
        ))}
        {points.map((point) => (
          <circle
            key={`${point.client.ip}-${point.t}`}
            cx={x(point.t)}
            cy={y(point.value)}
            r={hover === point ? 8 : 5}
            fill={slotColor(point.client.slot)}
            fillOpacity={0.5}
            stroke={slotColor(point.client.slot)}
            className="lobby-unbound-bubble"
            onPointerEnter={() => setHover(point)}
            onPointerLeave={() => setHover(null)}
            onClick={() => onPick({ client: point.client.ip, time: point.t, label: point.client.label })}
          >
            <title>{`${fullTime(point.t)}\n${point.client.label} (${point.value.toLocaleString()})\nClick to view details`}</title>
          </circle>
        ))}
      </svg>
      {hover ? (
        <div className="lobby-unbound-tip">
          <b>{fullTime(hover.t)}</b> {hover.client.label} ({hover.value.toLocaleString()}) <span className="faint">Click to view details</span>
        </div>
      ) : null}
      <ul className="lobby-unbound-legend">
        {clients.map((client) => (
          <li key={client.ip}>
            <i style={{ background: slotColor(client.slot) }} />
            {client.label}
          </li>
        ))}
      </ul>
    </div>
  );
}

// ---------- policy quick action (openPoliciesDialog) ----------
function PolicyDialog({ domain, uuid, appliedAction, blocklist, onClose }) {
  const toast = useToast();
  const [policies, setPolicies] = useState(null);
  const [busy, setBusy] = useState(false);
  const cleanDomain = domain.replace(/\.$/, "");
  const category = blocklist?.category ?? "";
  const listName = (typeof blocklist === "object" ? blocklist?.blocklist : blocklist) ?? "";

  const load = useCallback(async () => setPolicies(await getJson(`${API}/get_policies`)), []);
  useEffect(() => {
    load();
  }, [load]);

  async function update(policyUuid, type) {
    setBusy(true);
    try {
      const data = await postJson("/api/unbound/settings/update_blocklist", { domain: cleanDomain, uuid: policyUuid, type });
      if (data?.errorMessage) toast(data.errorMessage, "bad");
      else if (data?.status === "failed") toast(failure(data, "The policy was not changed."), "bad");
    } finally {
      setBusy(false);
      load();
    }
  }

  const rows = Object.entries(policies && !Array.isArray(policies) ? policies : {}).filter(([, policy]) => policy.enabled !== "0");
  const enabled = Object.values(policies && !Array.isArray(policies) ? policies : {}).some((policy) => policy.enabled === "1");

  return (
    <Modal title={domain} onClose={onClose} footer={<button type="button" className="btn" onClick={onClose}>Close</button>}>
      <div className="lobby-unbound-dialog">
      {policies == null ? <p className="faint">Loading…</p> : null}
      {policies != null && !enabled ? (
        <p>
          There are no blocklist policies defined. You can create them <a href="#/ui/unbound/dnsbl/index">here</a>
        </p>
      ) : null}
      {policies != null && enabled ? (
        <>
          {listName ? <p>Blocklist match: {category ? `${listName} - ${category}` : listName}</p> : null}
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th>Policy</th>
                  <th>Source net(s)</th>
                  <th className="actions">Action</th>
                </tr>
              </thead>
              <tbody>
                {rows.map(([policyUuid, policy]) => {
                  const split = (text) => new Set(String(text ?? "").split(",").map((item) => item.trim()));
                  const allowed = split(policy.allowlists).has(cleanDomain);
                  const blocked = split(policy.blocklists).has(cleanDomain);
                  let action = "block";
                  if (appliedAction === "Pass") action = blocked ? "allow" : "block";
                  else if (appliedAction === "Block") {
                    if (allowed) action = "block";
                    else if (blocked || uuid === policyUuid) action = "allow";
                    else if (listName !== "" && String(policy.type ?? "").split(",").map((item) => item.trim()).includes(listName)) action = "allow";
                    else action = "block";
                  }
                  return (
                    <tr key={policyUuid}>
                      <td>{uuid === policyUuid ? `${policy.description} (matched)` : policy.description}</td>
                      <td>{policy.source_nets}</td>
                      <td className="actions">
                        <button
                          type="button"
                          className={action === "allow" ? "btn small" : "btn small danger"}
                          disabled={busy}
                          onClick={() => update(policyUuid, action === "block" ? "blocklists" : "allowlists")}
                        >
                          {action === "allow" ? "Allow" : "Block"}
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </>
      ) : null}
      </div>
    </Modal>
  );
}

// ---------- Details (grid-queries) ----------
const COLUMNS = [
  { id: "uuid", label: "ID", hidden: true },
  { id: "status", label: "status", hidden: true },
  { id: "time", label: "Time" },
  { id: "client", label: "Client" },
  { id: "family", label: "Family", hidden: true },
  { id: "type", label: "Type" },
  { id: "domain", label: "Domain" },
  { id: "action", label: "Action" },
  { id: "source", label: "Source" },
  { id: "rcode", label: "Return Code" },
  { id: "resolve_time_ms", label: "Resolve time" },
  { id: "ttl", label: "TTL" },
  { id: "blocklist", label: "Blocklist" },
  { id: "policy", label: "Policy" },
];
const STATUS_CLASS = ["success", "info", "warning", "danger", "error"];
const pad2 = (n) => String(n).padStart(2, "0");
function stamp(seconds) {
  const d = new Date(Number(seconds) * 1000);
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())} ${pad2(d.getHours())}:${pad2(d.getMinutes())}:${pad2(d.getSeconds())}`;
}
function cell(column, row) {
  switch (column) {
    case "time":
      return stamp(row.time);
    case "resolve_time_ms":
      return `${row.resolve_time_ms}ms`;
    case "blocklist":
      return row.category ? `${row.blocklist} - ${row.category}` : row.blocklist ?? "";
    default:
      return row[column] == null ? "" : String(row[column]);
  }
}

function DetailsTab({ drill, clearDrill }) {
  const [rowCount, setRowCount] = useState(20);
  const [current, setCurrent] = useState(1);
  const [phrase, setPhrase] = useState("");
  const [sort, setSort] = useState(null);
  const [shown, setShown] = useState(() => new Set(COLUMNS.filter((column) => !column.hidden).map((column) => column.id)));
  const [data, setData] = useState(null);
  const [loading, setLoading] = useState(false);
  const [dialog, setDialog] = useState(null);

  useEffect(() => {
    let alive = true;
    const request = { current, rowCount, searchPhrase: phrase, sort: sort ? { [sort.id]: sort.dir } : {} };
    if (drill) {
      const start = drill.time / 1000;
      request.client = drill.client;
      request.timeStart = start;
      request.timeEnd = start + drill.interval;
    }
    setLoading(true);
    const timer = setTimeout(() => {
      postJson(`${API}/search_queries`, request)
        .then((body) => alive && setData(body))
        .finally(() => alive && setLoading(false));
    }, 150);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [current, rowCount, phrase, sort, drill]);

  const columns = COLUMNS.filter((column) => shown.has(column.id));
  const total = Number(data?.total ?? 0);
  const pages = rowCount > 0 ? Math.max(1, Math.ceil(total / rowCount)) : 1;
  const drillLabel = drill
    ? (() => {
        const fmt = (t) => {
          const d = new Date(t);
          return `${pad2(d.getMonth() + 1)}-${pad2(d.getDate())} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
        };
        return `${drill.label ?? drill.client} (${fmt(drill.time)} - ${fmt(drill.time + drill.interval * 1000)})`;
      })()
    : "";

  return (
    <div className="lobby-unbound-details">
      <div className="lobby-unbound-gridbar">
        {drill ? (
          <span className="chip lobby-unbound-filter">
            {drillLabel}
            <button type="button" aria-label="Remove client filter" onClick={clearDrill}>
              <X size={13} />
            </button>
          </span>
        ) : null}
        <div className="grow" />
        <label className="search-box">
          <Search size={15} />
          <input
            type="search"
            placeholder="Search"
            value={phrase}
            onChange={(event) => {
              setPhrase(event.target.value);
              setCurrent(1);
            }}
          />
        </label>
        <details className="lobby-unbound-columns">
          <summary className="btn small">Columns</summary>
          <div>
            {COLUMNS.map((column) => (
              <label key={column.id}>
                <input
                  type="checkbox"
                  checked={shown.has(column.id)}
                  onChange={() =>
                    setShown((current) => {
                      const next = new Set(current);
                      if (next.has(column.id)) next.delete(column.id);
                      else next.add(column.id);
                      return next;
                    })
                  }
                />
                {column.label}
              </label>
            ))}
          </div>
        </details>
      </div>
      <div className={loading ? "table-wrap stale" : "table-wrap"}>
        <table className="lobby-unbound-queries">
          <thead>
            <tr>
              {columns.map((column) => (
                <th key={column.id}>
                  <button
                    type="button"
                    className="sort"
                    onClick={() => setSort((current) => (current?.id === column.id && current.dir === "asc" ? { id: column.id, dir: "desc" } : { id: column.id, dir: "asc" }))}
                  >
                    {column.label}
                    {sort?.id === column.id ? sort.dir === "asc" ? <ChevronUp size={13} /> : <ChevronDown size={13} /> : null}
                  </button>
                </th>
              ))}
              <th className="actions">Commands</th>
            </tr>
          </thead>
          <tbody>
            {(data?.rows ?? []).map((row, index) => (
              <tr key={`${row.time}-${index}`} className={`lobby-unbound-q-${STATUS_CLASS[row.status] ?? "success"}`}>
                {columns.map((column) => (
                  <td key={column.id} className={column.id === "domain" ? "mono" : ""} title={column.id === "domain" ? row.domain : undefined}>
                    {cell(column.id, row)}
                  </td>
                ))}
                <td className="actions">
                  {row.action === "Pass" || row.action === "Block" ? (
                    <button type="button" className="icon" title="Quick action" aria-label={`Quick action for ${row.domain}`} onClick={() => setDialog({ domain: row.domain, uuid: row.uuid, appliedAction: row.action, blocklist: row })}>
                      <Settings2 size={15} />
                    </button>
                  ) : null}
                </td>
              </tr>
            ))}
            {data && !data.rows?.length ? (
              <tr>
                <td colSpan={columns.length + 1} className="empty">
                  No results found!
                </td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <div className="grid-foot">
        <span className="faint small">
          {total ? `Showing ${(current - 1) * (rowCount > 0 ? rowCount : total) + 1} to ${Math.min(total, rowCount > 0 ? current * rowCount : total)} of ${total} entries` : "Showing 0 entries"}
        </span>
        <div className="grow" />
        <button type="button" className="btn small" disabled={current <= 1} onClick={() => setCurrent(current - 1)}>
          Previous
        </button>
        <span className="small">
          {current} / {pages}
        </span>
        <button type="button" className="btn small" disabled={current >= pages} onClick={() => setCurrent(current + 1)}>
          Next
        </button>
        <select
          aria-label="Rows per page"
          value={rowCount}
          onChange={(event) => {
            setRowCount(Number(event.target.value));
            setCurrent(1);
          }}
        >
          {[20, 50, 100, 500, -1].map((value) => (
            <option key={value} value={value}>
              {value === -1 ? "All" : value}
            </option>
          ))}
        </select>
      </div>
      {dialog ? <PolicyDialog {...dialog} onClose={() => setDialog(null)} /> : null}
    </div>
  );
}

// ---------- Settings (frm_UnboundReportingSettings) ----------
// Read when rendered: lib/meta.js imports the area registry, so its exports
// are not initialised yet while this module loads.
const reportingForm = () =>
  forms["Unbound/dnsreporting"] ?? [{ id: "unbound.general.stats", label: "Enabled", type: "checkbox", help: "Enable Unbound statistics.", model: "BooleanField" }];

function SettingsTab({ onApplied }) {
  const toast = useToast();
  const REPORTING_FORM = useMemo(reportingForm, []);
  const [values, setValues] = useState(null);
  const [baseline, setBaseline] = useState(null);
  const [errors, setErrors] = useState({});
  const [busy, setBusy] = useState("");
  const [confirm, setConfirm] = useState(false);

  useEffect(() => {
    getJson("/api/unbound/settings/get").then((data) => {
      const loaded = Object.fromEntries(
        REPORTING_FORM.map((field) => {
          const path = field.id.split(".").slice(1);
          const value = path.reduce((node, key) => node?.[key], data?.unbound);
          return [field.id, value == null ? "" : String(value)];
        }),
      );
      setValues(loaded);
      setBaseline(loaded);
    });
  }, [REPORTING_FORM]);

  // SimpleActionButton: save the form first, then post the apply endpoint.
  async function apply() {
    setBusy("apply");
    try {
      const body = { unbound: {} };
      for (const [id, value] of Object.entries(values)) {
        const path = id.split(".").slice(1);
        let node = body.unbound;
        for (const key of path.slice(0, -1)) node = node[key] ??= {};
        node[path.at(-1)] = value;
      }
      const result = await postJson("/api/unbound/settings/set", body);
      if (!saved(result)) {
        setErrors(result?.validations ?? {});
        toast(failure(result, "Save failed."), "bad");
        return;
      }
      setErrors({});
      setBaseline(values);
      const applied = await postJson("/api/unbound/service/reconfigure_general", {});
      if (!saved(applied)) toast(failure(applied, "Apply failed."), "bad");
      onApplied();
    } finally {
      setBusy("");
    }
  }

  async function resetData() {
    setConfirm(false);
    setBusy("reset");
    try {
      await postJson(`${API}/reset`, {});
      onApplied();
    } finally {
      setBusy("");
    }
  }

  if (!values) return <p className="faint pad">Loading…</p>;
  return (
    <div className="lobby-unbound-settings">
      <fieldset>
        {REPORTING_FORM.map((field) => (
          <Field
            key={field.id}
            field={field}
            value={values[field.id]}
            onChange={(value) => setValues((current) => ({ ...current, [field.id]: value }))}
            error={Object.entries(errors).find(([key]) => field.id.endsWith(key))?.[1] ?? ""}
            changed={values[field.id] !== baseline[field.id]}
          />
        ))}
      </fieldset>
      <div className="lobby-unbound-actions">
        <button type="button" className="btn primary" disabled={!!busy} onClick={apply}>
          {busy === "apply" ? <LoaderCircle size={15} className="spin" /> : null}
          Apply
        </button>
        <button type="button" className="btn" disabled={!!busy} onClick={() => setConfirm(true)}>
          {busy === "reset" ? <LoaderCircle size={15} className="spin" /> : null}
          Reset DNS Data
        </button>
      </div>
      {confirm ? (
        <Modal
          title="Remove"
          onClose={() => setConfirm(false)}
          footer={
            <>
              <button type="button" className="btn" onClick={() => setConfirm(false)}>
                No
              </button>
              <button type="button" className="btn primary" onClick={resetData}>
                Yes
              </button>
            </>
          }
        >
          <p>Do you really want to reset the Unbound statistics data?</p>
        </Modal>
      ) : null}
    </div>
  );
}

export const pages = {
  "/ui/unbound/overview": { feature: null, parts: [{ type: "unboundOverview" }] },
};

export const parts = { unboundOverview: UnboundOverview };
