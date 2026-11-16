// Reporting: Traffic, Reporting: Health and Firewall: Log Files: Overview,
// drawn from the same API calls the stock Volt pages make.
import { use, useEffect, useRef, useState } from "react";
import { getJson, useRead } from "../lib/api.js";
import { isFixture } from "../lib/meta.js";
import { BarList, TimeSeriesChart, bits, si } from "./charts.jsx";
import { SampleTag, Switch } from "./ui.jsx";

const WINDOW = 150;

/** Polls interface counters and turns byte deltas into bits per second. */
export function useTrafficRates(intervalMs) {
  const [samples, setSamples] = useState([]);
  const [names, setNames] = useState([]);
  const [error, setError] = useState("");
  const previous = useRef(null);

  useEffect(() => {
    let alive = true;
    previous.current = null;
    setSamples([]);
    async function tick() {
      try {
        const data = await getJson("/api/diagnostics/traffic/interface");
        if (!alive) return;
        const interfaces = data?.interfaces;
        if (!interfaces || typeof interfaces !== "object" || Array.isArray(interfaces)) {
          setError("This API does not return interface counters yet.");
          return;
        }
        const now = Date.now();
        const counters = Object.fromEntries(
          Object.entries(interfaces).map(([key, row]) => [key, { rx: Number(row["bytes received"]), tx: Number(row["bytes transmitted"]), name: row.name || key }]),
        );
        setNames(Object.entries(counters).map(([key, row]) => ({ key, label: row.name })));
        const prev = previous.current;
        previous.current = { t: now, counters };
        if (!prev) return;
        const seconds = (now - prev.t) / 1000;
        const rates = {};
        for (const [key, row] of Object.entries(counters)) {
          const before = prev.counters[key];
          if (!before) continue;
          // A counter reset (interface re-created) shows as a gap, not a spike.
          const rx = row.rx >= before.rx ? ((row.rx - before.rx) * 8) / seconds : null;
          const tx = row.tx >= before.tx ? ((row.tx - before.tx) * 8) / seconds : null;
          rates[key] = { in: rx, out: tx };
        }
        setSamples((current) => [...current.slice(-(WINDOW - 1)), { t: now, rates }]);
        setError("");
      } catch (err) {
        if (alive) setError(String(err.message || err));
      }
    }
    tick();
    const timer = setInterval(() => document.visibilityState === "visible" && tick(), intervalMs);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  }, [intervalMs]);

  return { samples, names, error };
}

function seriesFor(samples, names, picked, direction) {
  return names
    .map((name, slot) => ({ ...name, slot }))
    .filter((name) => picked.includes(name.key))
    .map((name) => ({
      key: name.key,
      label: name.label,
      slot: name.slot,
      values: samples.map((sample) => [sample.t, sample.rates[name.key]?.[direction] ?? null]),
    }));
}

export function TrafficReport() {
  const [intervalMs, setIntervalMs] = useState(2000);
  const [tab, setTab] = useState("graph");
  const { samples, names, error } = useTrafficRates(intervalMs);
  const [picked, setPicked] = useState(null);
  const chosen = picked ?? names.map((name) => name.key).slice(0, 4);
  const toggle = (key) => setPicked(chosen.includes(key) ? chosen.filter((k) => k !== key) : [...chosen, key]);

  return (
    <section className="panel">
      <header className="panel-head">
        <div className="segmented-tabs" role="tablist">
          {[["graph", "Graph"], ["top", "Top talkers"]].map(([id, label]) => (
            <button key={id} type="button" role="tab" aria-selected={tab === id} onClick={() => setTab(id)}>
              {label}
            </button>
          ))}
        </div>
        <div className="grow" />
        <label className="inline-field">
          Refresh
          <select value={intervalMs} onChange={(event) => setIntervalMs(Number(event.target.value))}>
            {[1, 2, 5, 10].map((s) => (
              <option key={s} value={s * 1000}>
                {s} {s === 1 ? "second" : "seconds"}
              </option>
            ))}
          </select>
        </label>
      </header>
      <div className="chips picker" role="group" aria-label="Interfaces">
        {names.map((name, slot) => (
          <button key={name.key} type="button" className={chosen.includes(name.key) ? "chip on" : "chip"} aria-pressed={chosen.includes(name.key)} onClick={() => toggle(name.key)}>
            <i style={{ background: `var(--series-${(slot % 8) + 1})` }} />
            {name.label}
          </button>
        ))}
      </div>
      {error ? <p className="field-error pad">{error}</p> : null}
      {tab === "graph" ? (
        <div className="chart-grid">
          <TimeSeriesChart title="In" series={seriesFor(samples, names, chosen, "in")} format={bits} />
          <TimeSeriesChart title="Out" series={seriesFor(samples, names, chosen, "out")} format={bits} />
        </div>
      ) : (
        <TopTalkers interfaces={chosen} names={names} intervalMs={intervalMs} />
      )}
    </section>
  );
}

function TopTalkers({ interfaces, names, intervalMs }) {
  const [rows, setRows] = useState(null);
  const [error, setError] = useState("");
  const list = interfaces.join(",");
  useEffect(() => {
    if (!list) return undefined;
    let alive = true;
    const abort = new AbortController();
    async function tick() {
      try {
        const data = await getJson(`/api/diagnostics/traffic/top/${encodeURIComponent(list)}`, abort.signal);
        if (!alive) return;
        const next = [];
        for (const [name, block] of Object.entries(data ?? {})) {
          for (const record of block?.records ?? []) next.push({ ...record, interface: name });
        }
        next.sort((a, b) => (b.rate_bits ?? 0) - (a.rate_bits ?? 0));
        setRows(next);
        setError(data?.errorMessage ?? "");
      } catch (err) {
        if (alive) setError(String(err.message || err));
      }
    }
    tick();
    const timer = setInterval(() => document.visibilityState === "visible" && tick(), Math.max(intervalMs, 2000));
    return () => {
      alive = false;
      clearInterval(timer);
      abort.abort();
    };
  }, [list, intervalMs]);

  if (error) return <p className="field-error pad">{error}</p>;
  if (!rows) return <p className="faint pad">Collecting the first sample…</p>;
  return (
    <div className="table-wrap">
      <table>
        <thead>
          <tr>
            <th>Interface</th>
            <th>Host</th>
            <th className="num">In</th>
            <th className="num">Out</th>
            <th className="num">Total in</th>
            <th className="num">Total out</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={`${row.interface}-${row.address}`}>
              <td>{names.find((name) => name.key === row.interface)?.label ?? row.interface}</td>
              <td className="mono">
                {row.address}
                {row.rname && row.rname !== row.address ? <span className="faint"> {row.rname}</span> : null}
              </td>
              <td className="num">{bits(row.rate_bits_in)}</td>
              <td className="num">{bits(row.rate_bits_out)}</td>
              <td className="num">{si(row.cumulative_bytes_in, "B", 1024)}</td>
              <td className="num">{si(row.cumulative_bytes_out, "B", 1024)}</td>
            </tr>
          ))}
          {!rows.length ? (
            <tr>
              <td colSpan={6} className="empty">No hosts are sending or receiving on these interfaces right now.</td>
            </tr>
          ) : null}
        </tbody>
      </table>
    </div>
  );
}

// ---------- Reporting: Health ----------
const GRANULARITY = [
  [0, "1 minute"],
  [1, "5 minutes"],
  [2, "1 hour"],
  [3, "24 hours"],
];

function unitFor(label = "") {
  if (/bytes/i.test(label)) return (v) => si(v, "B/s");
  if (/bits/i.test(label)) return (v) => si(v, "b/s");
  if (/packets/i.test(label)) return (v) => si(v, "p/s");
  return (v) => si(v);
}

export function HealthReport() {
  const list = use(useRead("/api/diagnostics/systemhealth/get_rrd_list"));
  const categories = list?.data && typeof list.data === "object" ? Object.keys(list.data) : [];
  const [category, setCategory] = useState(() => (categories.includes("system") ? "system" : categories[0]));
  const subjects = list?.data?.[category] ?? [];
  const [subject, setSubject] = useState(subjects.includes("processor") ? "processor" : subjects[0]);
  const [detail, setDetail] = useState(0);
  const [stacked, setStacked] = useState(false);
  const [data, setData] = useState(null);
  const [error, setError] = useState("");

  // PHP's getSystemHealthAction takes "<item>-<topic>" (processor-system,
  // lan-traffic), not the file key that get_rrd_list lists (system-processor).
  const key = subject && category ? `${subject}-${category}` : null;

  useEffect(() => {
    if (!key) return undefined;
    let alive = true;
    setError("");
    getJson(`/api/diagnostics/systemhealth/get_system_health/${encodeURIComponent(key)}/${detail}`)
      .then((body) => {
        if (!alive) return;
        if (!body?.set?.data) {
          setData(null);
          setError(body?.title === "error" ? "The firewall has no data for this graph yet." : "This API does not return health data yet.");
          return;
        }
        setData(body);
      })
      .catch((err) => alive && setError(String(err.message || err)));
    return () => {
      alive = false;
    };
  }, [key, detail]);

  if (!categories.length) {
    return (
      <section className="panel">
        <div className="notice bad">
          <p>The firewall did not list any health graphs.</p>
        </div>
      </section>
    );
  }

  const series = (data?.set?.data ?? []).map((item, slot) => ({
    key: item.key,
    label: item.key,
    slot,
    values: item.values.map(([t, v]) => [t, v == null ? null : Number(v)]),
  }));
  const format = unitFor(data?.["y-axis_label"]);

  return (
    <section className="panel">
      <header className="panel-head health-controls">
        <label className="inline-field">
          Category
          <select value={category} onChange={(event) => {
            setCategory(event.target.value);
            setSubject(list.data[event.target.value]?.[0]);
          }}>
            {categories.map((name) => (
              <option key={name} value={name}>
                {name.charAt(0).toUpperCase() + name.slice(1)}
              </option>
            ))}
          </select>
        </label>
        <label className="inline-field">
          Subject
          <select value={subject} onChange={(event) => setSubject(event.target.value)}>
            {subjects.map((name) => (
              <option key={name} value={name}>
                {list.interfaces?.[name]?.descr ?? name}
              </option>
            ))}
          </select>
        </label>
        <label className="inline-field">
          Granularity
          <select value={detail} onChange={(event) => setDetail(Number(event.target.value))}>
            {GRANULARITY.map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </label>
        <label className="inline-switch">
          <Switch checked={stacked} onChange={setStacked} label="Stacked" /> Stacked
        </label>
        <div className="grow" />
        {isFixture("/api/diagnostics/systemhealth/get_system_health") ? <SampleTag /> : null}
      </header>
      {error ? <p className="faint pad">{error}</p> : null}
      {data ? (
        <>
          <p className="chart-sub">
            {String(data.title ?? "").trim()}
            <span className="faint">{data["y-axis_label"] ? ` · ${data["y-axis_label"]}` : ""} · drag across the chart to zoom</span>
          </p>
          <TimeSeriesChart series={series} format={format} height={340} stacked={stacked} zoomable area={stacked} />
        </>
      ) : null}
    </section>
  );
}

// ---------- Firewall: Log Files: Overview ----------
const GROUPS = [
  ["action", "Actions"],
  ["interface", "Interfaces"],
  ["protoname", "Protocols"],
  ["src", "Source IPs"],
  ["dst", "Destination IPs"],
  ["srcport", "Source ports"],
  ["dstport", "Destination ports"],
];

export function FirewallStats() {
  const [group, setGroup] = useState("action");
  const [rows, setRows] = useState(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let alive = true;
    setRows(null);
    getJson(`/api/diagnostics/firewall/stats?group_by=${group}`)
      .then((body) => {
        if (!alive) return;
        if (!Array.isArray(body)) {
          setError(body?.errorMessage || "The firewall did not return log statistics.");
          return;
        }
        setError("");
        setRows(body.map((row) => ({ label: String(row.label), value: Number(row.value) || 0 })));
      })
      .catch((err) => alive && setError(String(err.message || err)));
    return () => {
      alive = false;
    };
  }, [group]);

  const label = GROUPS.find(([id]) => id === group)?.[1] ?? "Label";
  return (
    <section className="panel">
      <header className="panel-head">
        <div className="segmented-tabs wrap" role="tablist">
          {GROUPS.map(([id, text]) => (
            <button key={id} type="button" role="tab" aria-selected={group === id} onClick={() => setGroup(id)}>
              {text}
            </button>
          ))}
        </div>
        <div className="grow" />
        {isFixture("/api/diagnostics/firewall/stats") ? <SampleTag /> : null}
      </header>
      <p className="chart-sub faint">The most recent 5,000 firewall log entries, top ten {label.toLowerCase()} and the rest as other.</p>
      {error ? <p className="field-error pad">{error}</p> : rows ? <BarList rows={rows} label={label.replace(/s$/, "")} format={(v) => v.toLocaleString()} /> : <p className="faint pad">Counting log entries…</p>}
    </section>
  );
}
