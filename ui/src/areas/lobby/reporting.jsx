// Reporting: Traffic and Reporting: Health, following traffic.volt and
// health.volt. Traffic polls traffic/interface and traffic/top like PHP (with
// its interval, interface and Auto in/out choices, the top-host charts and
// the top talkers table). Health adds the Settings tab (systemhealth get/set
// + reconfigure), Show Collected Reports, Reset RRD Data and CSV export.
import { useEffect, useRef, useState } from "react";
import { Download, LoaderCircle, RotateCcw, Trash2 } from "lucide-react";
import { getJson, postJson } from "../../lib/api.js";
import { Modal, Switch, useToast } from "../../components/ui.jsx";
import { SettingsForm } from "../../components/SettingsForm.jsx";
import { TimeSeriesChart, bits, si } from "../../components/charts.jsx";

// ---------------------------------------------------------------- per-viewer choices

function stored(key, fallback) {
  try {
    return window.localStorage.getItem(key) ?? fallback;
  } catch {
    return fallback;
  }
}
function store(key, value) {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // a preference only
  }
}

const INTERVALS = [
  [500, "500 Milliseconds"],
  [1000, "1 Second"],
  [2000, "2 Seconds"],
  [5000, "5 Seconds"],
  [10000, "10 Seconds"],
];
const LIMITS = [
  [10000000, "10 Mbps"],
  [50000000, "50 Mbps"],
  [100000000, "100 Mbps"],
  [250000000, "250 Mbps"],
  [500000000, "500 Mbps"],
  [1000000000, "1 Gbps"],
  [2500000000, "2.5 Gbps"],
  [5000000000, "5 Gbps"],
  [10000000000, "10 Gbps"],
  [25000000000, "25 Gbps"],
  [50000000000, "50 Gbps"],
  [100000000000, "100 Gbps"],
];
const WINDOW = 150;
const TOP_WINDOW = 60;

// ---------------------------------------------------------------- Traffic

export function TrafficPage() {
  const [tab, setTab] = useState("graph");
  const [interval, setIntervalMs] = useState(() => Math.min(10000, Math.max(500, Number(stored("api.diagnostics.traffic.interval", "2000")) || 2000)));
  const [maxIn, setMaxIn] = useState(() => stored("api.diagnostics.traffic.max_in_bps", ""));
  const [maxOut, setMaxOut] = useState(() => stored("api.diagnostics.traffic.max_out_bps", ""));
  const [names, setNames] = useState([]);
  const [picked, setPicked] = useState(() => stored("api.diagnostics.traffic.interface", "lan,wan").split(",").filter(Boolean));
  const [samples, setSamples] = useState([]);
  const [top, setTop] = useState({ samples: [], table: {} });
  const previous = useRef(null);

  useEffect(() => store("api.diagnostics.traffic.interface", picked.join(",")), [picked]);
  useEffect(() => store("api.diagnostics.traffic.interval", String(interval)), [interval]);
  useEffect(() => store("api.diagnostics.traffic.max_in_bps", maxIn), [maxIn]);
  useEffect(() => store("api.diagnostics.traffic.max_out_bps", maxOut), [maxOut]);

  // traffic_poller: interface counters, plotted as bits per second.
  useEffect(() => {
    let alive = true;
    const abort = new AbortController();
    async function tick() {
      const data = await getJson("/api/diagnostics/traffic/interface", abort.signal).catch(() => null);
      if (!alive || !data?.interfaces) return;
      const now = Date.now();
      const counters = Object.fromEntries(Object.entries(data.interfaces).map(([key, row]) => [key, { rx: Number(row["bytes received"]), tx: Number(row["bytes transmitted"]) }]));
      setNames(Object.entries(data.interfaces).map(([key, row]) => ({ key, label: row.name || key })));
      const before = previous.current;
      previous.current = { t: now, counters };
      if (!before) return;
      const seconds = (now - before.t) / 1000;
      const rates = {};
      for (const [key, row] of Object.entries(counters)) {
        const old = before.counters[key];
        if (!old) continue;
        rates[key] = { in: row.rx >= old.rx ? ((row.rx - old.rx) * 8) / seconds : null, out: row.tx >= old.tx ? ((row.tx - old.tx) * 8) / seconds : null };
      }
      setSamples((current) => [...current.slice(-(WINDOW - 1)), { t: now, rates }]);
    }
    tick();
    const timer = setInterval(tick, interval);
    return () => {
      alive = false;
      clearInterval(timer);
      abort.abort();
    };
  }, [interval]);

  // top_traffic_poller: hosts on the chosen interfaces.
  const list = picked.filter((key) => names.some((name) => name.key === key)).join(",");
  useEffect(() => {
    if (!list) return undefined;
    let alive = true;
    let timer = null;
    const abort = new AbortController();
    async function tick() {
      const data = await getJson(`/api/diagnostics/traffic/top/${list}`, abort.signal).catch(() => null);
      if (!alive) return;
      if (data && typeof data === "object") {
        const stamp = Date.now();
        setTop((current) => {
          const table = { ...current.table };
          const sample = { t: stamp, rates: {} };
          for (const [intf, entry] of Object.entries(data)) {
            for (const item of entry?.records ?? []) {
              const row = (table[item.address] ??= { intf, address: item.address, rname: item.rname, maxIn: 0, maxOut: 0, totalIn: 0, totalOut: 0 });
              row.in = item.rate_bits_in;
              row.out = item.rate_bits_out;
              row.maxIn = Math.max(row.maxIn, item.rate_bits_in ?? 0);
              row.maxOut = Math.max(row.maxOut, item.rate_bits_out ?? 0);
              row.totalIn += item.cumulative_bytes_in ?? 0;
              row.totalOut += item.cumulative_bytes_out ?? 0;
              row.seen = stamp;
              sample.rates[item.address] = { in: item.rate_bits_in, out: item.rate_bits_out };
            }
          }
          for (const [address, row] of Object.entries(table)) {
            if (row.seen < stamp - 120000) delete table[address];
            else if (row.seen !== stamp) table[address] = { ...row, in: 0, out: 0 };
          }
          return { samples: [...current.samples.slice(-(TOP_WINDOW - 1)), sample], table };
        });
      }
      timer = setTimeout(tick, data ? 0 : interval);
    }
    tick();
    return () => {
      alive = false;
      clearTimeout(timer);
      abort.abort();
    };
  }, [list, interval]);

  const series = (direction) =>
    names
      .map((name, slot) => ({ ...name, slot }))
      .filter((name) => picked.includes(name.key))
      .map((name) => ({ key: name.key, label: name.label, slot: name.slot, values: samples.map((sample) => [sample.t, sample.rates[name.key]?.[direction] ?? null]) }));
  const topSeries = (direction) => {
    const ranked = Object.values(top.table)
      .sort((a, b) => (b[direction] ?? 0) - (a[direction] ?? 0))
      .slice(0, 10);
    return ranked.map((row, slot) => ({ key: row.address, label: row.rname || row.address, slot, values: top.samples.map((sample) => [sample.t, sample.rates[row.address]?.[direction] ?? 0]) }));
  };
  const toggle = (key) => setPicked((current) => (current.includes(key) ? current.filter((item) => item !== key) : [...current, key]));
  const capped = (limit) => (value) => (limit ? bits(Math.min(value, Number(limit))) : bits(value));
  const rows = Object.values(top.table).sort((a, b) => (b.in ?? 0) + (b.out ?? 0) - ((a.in ?? 0) + (a.out ?? 0)) || b.seen - a.seen);

  return (
    <section className="panel">
      <header className="panel-head lobby-wrap">
        <div className="segmented-tabs" role="tablist">
          {[
            ["graph", "Graph"],
            ["top", "Top talkers"],
          ].map(([id, label]) => (
            <button key={id} type="button" role="tab" aria-selected={tab === id} onClick={() => setTab(id)}>
              {label}
            </button>
          ))}
        </div>
        <div className="grow" />
        <div className="chips picker" role="group" aria-label="Interfaces">
          {names.map((name, slot) => (
            <button key={name.key} type="button" className={picked.includes(name.key) ? "chip on" : "chip"} aria-pressed={picked.includes(name.key)} onClick={() => toggle(name.key)}>
              <i style={{ background: `var(--series-${(slot % 8) + 1})` }} />
              {name.label}
            </button>
          ))}
        </div>
        <select aria-label="Interval" value={interval} onChange={(event) => setIntervalMs(Number(event.target.value))}>
          {INTERVALS.map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
        <select aria-label="Maximum in" value={maxIn} onChange={(event) => setMaxIn(event.target.value)}>
          <option value="">Auto in</option>
          {LIMITS.map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
        <select aria-label="Maximum out" value={maxOut} onChange={(event) => setMaxOut(event.target.value)}>
          <option value="">Auto out</option>
          {LIMITS.map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
      </header>
      {tab === "graph" ? (
        <div className="lobby-chart-grid">
          <TimeSeriesChart title="In (bps)" series={series("in")} format={capped(maxIn)} />
          <TimeSeriesChart title="Out (bps)" series={series("out")} format={capped(maxOut)} />
          <TimeSeriesChart title="Top hosts in (bps)" series={topSeries("in")} format={bits} area={false} empty="Waiting for host samples…" />
          <TimeSeriesChart title="Top hosts out (bps)" series={topSeries("out")} format={bits} area={false} empty="Waiting for host samples…" />
        </div>
      ) : (
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th />
                <th>Address</th>
                <th className="num">In (bps)</th>
                <th className="num">Out (bps)</th>
                <th className="num">In max(bps)</th>
                <th className="num">Out max(bps)</th>
                <th className="num">Total In</th>
                <th className="num">Total Out</th>
                <th>Timestamp</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <tr key={row.address}>
                  <td>
                    <span className="tag quiet">{names.find((name) => name.key === row.intf)?.label ?? row.intf}</span>
                  </td>
                  <td className="mono">
                    {row.rname ? (
                      <>
                        {row.rname} <small className="faint">({row.address})</small>
                      </>
                    ) : (
                      row.address
                    )}
                  </td>
                  <td className="num">{bits(row.in ?? 0)}</td>
                  <td className="num">{bits(row.out ?? 0)}</td>
                  <td className="num">{bits(row.maxIn)}</td>
                  <td className="num">{bits(row.maxOut)}</td>
                  <td className="num">{si(row.totalIn, "B", 1024)}</td>
                  <td className="num">{si(row.totalOut, "B", 1024)}</td>
                  <td className="mono small">{new Date(row.seen).toISOString()}</td>
                </tr>
              ))}
              {!rows.length ? (
                <tr>
                  <td colSpan={9} className="empty">
                    {list ? "No hosts are sending or receiving on these interfaces right now." : "Choose an interface."}
                  </td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

// ---------------------------------------------------------------- Health

const GRANULARITY = [
  [0, "1 minute (Default)"],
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

export function HealthPage() {
  const [tab, setTab] = useState("health");
  const [generation, setGeneration] = useState(0);
  return (
    <>
      <nav className="tabs" aria-label="Health sections">
        {[
          ["health", "Health"],
          ["settings", "Settings"],
        ].map(([id, label]) => (
          <a
            key={id}
            href={`#${id}`}
            aria-current={tab === id ? "page" : undefined}
            onClick={(event) => {
              event.preventDefault();
              setTab(id);
            }}
          >
            {label}
          </a>
        ))}
      </nav>
      {/* Both tabs mount on load, as in health.volt (the settings form is read with the page). */}
      <div hidden={tab !== "health"}>
        <HealthGraph key={generation} />
      </div>
      <div hidden={tab !== "settings"}>
        <HealthSettings onReset={() => setGeneration((value) => value + 1)} />
      </div>
    </>
  );
}

function HealthGraph() {
  const [list, setList] = useState(undefined);
  const [category, setCategory] = useState(null);
  const [subject, setSubject] = useState(null);
  const [detail, setDetail] = useState(0);
  const [stacked, setStacked] = useState(false);
  const [data, setData] = useState(null);
  const [loading, setLoading] = useState(false);
  const [zoomKey, setZoomKey] = useState(0);

  useEffect(() => {
    getJson("/api/diagnostics/systemhealth/get_rrd_list")
      .then((body) => {
        const categories = body?.data && typeof body.data === "object" && !Array.isArray(body.data) ? Object.keys(body.data) : [];
        setList(categories.length ? body : null);
        if (categories.length) {
          setCategory(categories[0]);
          setSubject(body.data[categories[0]]?.[0] ?? null);
        }
      })
      .catch(() => setList(null));
  }, []);

  const key = subject && category ? `${subject}-${category}` : null;
  useEffect(() => {
    if (!key) return undefined;
    let alive = true;
    setLoading(true);
    getJson(`/api/diagnostics/systemhealth/get_system_health/${encodeURIComponent(key)}/${detail}`)
      .then((body) => alive && setData(body?.set?.data ? body : null))
      .finally(() => alive && setLoading(false));
    return () => {
      alive = false;
    };
  }, [key, detail]);

  if (list === undefined) return <section className="panel"><p className="faint pad">…</p></section>;
  if (list === null) {
    return (
      <section className="panel">
        <div className="lobby-warning" role="alert">
          No local data available.
        </div>
      </section>
    );
  }
  const categories = Object.keys(list.data);
  const subjects = list.data[category] ?? [];
  const series = (data?.set?.data ?? []).map((item, slot) => ({ key: item.key, label: item.key, slot, values: item.values.map(([t, v]) => [t, v == null ? null : Number(v)]) }));
  const exportUrl = key ? `/api/diagnostics/systemhealth/export_as_c_s_v/${encodeURIComponent(key)}/${detail}` : null;

  return (
    <section className="panel">
      <header className="panel-head lobby-wrap">
        <button type="button" className="btn primary" onClick={() => setZoomKey((value) => value + 1)}>
          <RotateCcw size={15} /> Reset zoom
        </button>
        <label className="inline-field">
          Category
          <select
            value={category ?? ""}
            onChange={(event) => {
              setCategory(event.target.value);
              setSubject(list.data[event.target.value]?.[0] ?? null);
            }}
          >
            {categories.map((name) => (
              <option key={name} value={name}>
                {name.charAt(0).toUpperCase() + name.slice(1)}
              </option>
            ))}
          </select>
        </label>
        <label className="inline-field">
          Subject
          <select value={subject ?? ""} onChange={(event) => setSubject(event.target.value)}>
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
        {loading ? <LoaderCircle size={16} className="spin" /> : null}
        {exportUrl ? (
          <a className="btn" href={exportUrl} download title="Export current selection as CSV">
            <Download size={15} /> Export
          </a>
        ) : null}
      </header>
      {data ? (
        <>
          <p className="chart-sub">
            {String(data.title ?? "").trim()}
            <span className="faint">{data["y-axis_label"] ? ` · ${data["y-axis_label"]}` : ""}</span>
          </p>
          <TimeSeriesChart key={zoomKey} series={series} format={unitFor(data["y-axis_label"])} height={340} stacked={stacked} zoomable area={stacked} />
        </>
      ) : loading ? null : (
        <p className="faint pad">The firewall has no data for this graph yet.</p>
      )}
    </section>
  );
}

const settingsForm = {
  title: "Settings",
  get: "/api/diagnostics/systemhealth/get",
  set: "/api/diagnostics/systemhealth/set",
  root: "systemhealth",
  apply: "/api/diagnostics/systemhealth/reconfigure",
};

export function HealthSettings({ onReset }) {
  const toast = useToast();
  const [reports, setReports] = useState(null);
  const [confirmReset, setConfirmReset] = useState(false);
  const [search, setSearch] = useState("");

  async function showReports() {
    const body = await getJson("/api/diagnostics/systemhealth/get_rrd_list");
    setReports(body?.files ?? []);
  }
  async function remove(file) {
    const data = await postJson(`/api/diagnostics/systemhealth/del_rrd/${encodeURIComponent(file.filename)}`, {});
    if (data?.status === "OK") {
      setReports((current) => current.filter((item) => item.filename !== file.filename));
      onReset?.();
    } else toast(data?.errorMessage ?? "failed to flush RRD data", "bad");
  }
  async function resetAll() {
    setConfirmReset(false);
    const data = await postJson("/api/diagnostics/systemhealth/del_rrd", {});
    if (data?.status === "OK") {
      toast("RRD data reset.");
      onReset?.();
    } else toast(data?.errorMessage ?? "failed to flush RRD data", "bad");
  }

  return (
    <>
      <SettingsForm form={settingsForm} />
      <section className="panel lobby-actions">
        <button type="button" className="btn" onClick={showReports}>
          Show Collected Reports
        </button>
        <button type="button" className="btn" onClick={() => setConfirmReset(true)}>
          Reset RRD Data
        </button>
      </section>
      {reports ? (
        <Modal title="Collected Reports" onClose={() => setReports(null)} footer={<button type="button" className="btn" onClick={() => setReports(null)}>Close</button>}>
          <input type="text" placeholder="Search..." value={search} onChange={(event) => setSearch(event.target.value)} aria-label="Search reports" />
          <ul className="lobby-reports">
            {reports
              .filter((file) => String(file.key).toLowerCase().includes(search.toLowerCase()))
              .map((file) => (
                <li key={file.filename}>
                  <button type="button" className="btn danger" title="Delete report" aria-label={`Delete report ${file.key}`} onClick={() => remove(file)}>
                    <Trash2 size={14} />
                  </button>
                  <span>{file.key}</span>
                </li>
              ))}
          </ul>
        </Modal>
      ) : null}
      {confirmReset ? (
        <Modal
          title="Reset RRD Data"
          onClose={() => setConfirmReset(false)}
          footer={
            <>
              <button type="button" className="btn" onClick={() => setConfirmReset(false)}>
                No
              </button>
              <button type="button" className="btn primary" onClick={resetAll}>
                Yes
              </button>
            </>
          }
        >
          <p>Do you really want to reset the RRD graphs? This will erase all graph data.</p>
        </Modal>
      ) : null}
    </>
  );
}
