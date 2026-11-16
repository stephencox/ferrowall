// Reporting: NetFlow (netflow.volt) and Reporting: Insight (networkinsight.volt),
// drawn from the same API calls the stock pages make.
import { useEffect, useMemo, useState } from "react";
import { Download, LoaderCircle, RefreshCw, TriangleAlert } from "lucide-react";
import { Field } from "../../components/Field.jsx";
import { Modal, Switch, useToast } from "../../components/ui.jsx";
import { TimeSeriesChart, si, slotColor } from "../../components/charts.jsx";
import { failure, getJson, postJson, saved } from "../../lib/api.js";
import { forms } from "../../lib/meta.js";
import { toRoute } from "../../lib/router.js";
import { useView } from "../../lib/view.js";

const NF = "/api/diagnostics/netflow";
const NI = "/api/diagnostics/networkinsight";

function Tabs({ tabs, tab, setTab, children }) {
  return (
    <header className="panel-head">
      <div className="segmented-tabs" role="tablist">
        {tabs.map(([id, label]) => (
          <button key={id} type="button" role="tab" aria-selected={tab === id} onClick={() => setTab(id)}>
            {label}
          </button>
        ))}
      </div>
      <div className="grow" />
      {children}
    </header>
  );
}

// ---------------------------------------------------------------- NetFlow

const isOptionMap = (node) => node && typeof node === "object" && !Array.isArray(node) && Object.values(node).every((entry) => entry && typeof entry === "object" && "selected" in entry);

/** getNodes() option maps to the comma-separated value the form posts back. */
function flatValue(node) {
  if (isOptionMap(node)) {
    return Object.entries(node)
      .filter(([key, entry]) => key !== "" && String(entry.selected) === "1")
      .map(([key]) => key)
      .join(",");
  }
  return node == null ? "" : String(node);
}

const nodeAt = (root, path) => path.split(".").reduce((node, part) => (node == null ? undefined : node[part]), root);

function nest(values) {
  const root = {};
  for (const [path, value] of Object.entries(values)) {
    const parts = path.split(".");
    let cursor = root;
    for (const part of parts.slice(0, -1)) cursor = cursor[part] ??= {};
    cursor[parts.at(-1)] = value;
  }
  return root;
}

function NetflowPage() {
  const [tab, setTab] = useState("capture");
  return (
    <section className="panel">
      <Tabs tabs={[["capture", "Capture"], ["cache", "Cache"]]} tab={tab} setTab={setTab} />
      {tab === "capture" ? <CaptureForm /> : <CacheStats />}
    </section>
  );
}

function CaptureForm() {
  const toast = useToast();
  const view = useView();
  const [data, setData] = useState(null);
  const [error, setError] = useState("");
  const [values, setValues] = useState({});
  const [baseline, setBaseline] = useState({});
  const [validations, setValidations] = useState({});
  const [busy, setBusy] = useState(false);
  const [fullHelp, setFullHelp] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);

  const fields = useMemo(() => (forms["Diagnostics/netflow_capture"] ?? []).filter((field) => field.id), []);
  const advancedCount = fields.filter((field) => field.advanced).length;
  useEffect(() => view.setAdvancedCount?.("netflow-capture", advancedCount), [advancedCount]);

  async function load() {
    try {
      const body = await getJson(`${NF}/getconfig`);
      if (!body?.netflow) throw new Error(failure(body, "The firewall did not return the NetFlow settings."));
      const flat = Object.fromEntries(fields.map((field) => [field.id, flatValue(nodeAt(body, field.id))]));
      setData(body);
      setValues(flat);
      setBaseline(flat);
      setError("");
    } catch (err) {
      setError(String(err.message || err));
    }
  }
  useEffect(() => {
    load();
  }, []);

  const rows = fields.map((field) => {
    const node = nodeAt(data, field.id);
    // Option maps carry the live choices (interfaces); "Destinations" is a free list.
    const options = isOptionMap(node) && field.type !== "select_multiple" ? Object.entries(node).map(([key, entry]) => [key, entry.value]) : undefined;
    const listOptions = isOptionMap(node) && field.type === "select_multiple" && field.model === "InterfaceField" ? Object.entries(node).map(([key, entry]) => [key, entry.value]) : undefined;
    return { ...field, options: options ?? listOptions };
  });
  const changed = Object.keys(values).filter((key) => values[key] !== baseline[key]);

  // PHP: SimpleActionButton saves the form (setconfig), then posts reconfigure.
  async function apply() {
    setBusy(true);
    try {
      const posted = nest(Object.fromEntries(Object.entries(values).map(([id, value]) => [id.replace(/^netflow\./, ""), value])));
      const result = await postJson(`${NF}/setconfig`, { netflow: posted });
      if (!saved(result)) {
        setValidations(result?.validations ?? {});
        toast(failure(result, "Save failed."), "bad");
        return;
      }
      setValidations({});
      const applied = await postJson(`${NF}/reconfigure`, {});
      if (applied?.status === "ok") toast("NetFlow settings applied.");
      else toast(failure(applied, "Apply failed."), "bad");
      await load();
    } catch (err) {
      toast(String(err.message || err), "bad");
    } finally {
      setBusy(false);
    }
  }

  async function reset() {
    setConfirmReset(false);
    const result = await postJson(`${NF}/reset`, {});
    if (result?.status === "failed") toast("Resetting the NetFlow data failed.", "bad");
    else toast("NetFlow data reset.");
  }

  if (error) return <p className="field-error pad">{error}</p>;
  if (!data) return <p className="faint pad">Loading…</p>;
  const visible = rows.filter((row) => !row.advanced || view.advanced);
  return (
    <div className="settings lobby-netflow-form">
      <div className="lobby-netflow-switches">
        <label className="inline-switch">
          <Switch checked={fullHelp} onChange={setFullHelp} label="Full help" /> Full help
        </label>
      </div>
      <fieldset>
        {visible.map((row) => (
          <Field
            key={row.id}
            field={row}
            value={values[row.id]}
            onChange={(value) => setValues((current) => ({ ...current, [row.id]: value }))}
            error={[].concat(validations[row.id] ?? []).join(" ")}
            changed={changed.includes(row.id)}
            help={fullHelp}
          />
        ))}
      </fieldset>
      <div className={changed.length ? "savebar dirty" : "savebar"}>
        <span>{changed.length ? `${changed.length} unsaved ${changed.length === 1 ? "change" : "changes"}` : "Apply saves and restarts NetFlow."}</span>
        <button type="button" className="btn primary" onClick={apply} disabled={busy}>
          {busy ? <LoaderCircle size={15} className="spin" /> : null} Apply
        </button>
        <button type="button" className="btn danger" onClick={() => setConfirmReset(true)} disabled={busy}>
          Reset Netflow Data
        </button>
      </div>
      {confirmReset ? (
        <Modal
          title="Reset NetFlow data"
          onClose={() => setConfirmReset(false)}
          footer={
            <>
              <button type="button" className="btn" onClick={() => setConfirmReset(false)}>
                Cancel
              </button>
              <button type="button" className="btn danger" onClick={reset}>
                Reset
              </button>
            </>
          }
        >
          <p>Do you really want to reset the netflow data? This will erase all Insight graph data.</p>
        </Modal>
      ) : null}
    </div>
  );
}

function CacheStats() {
  const [rows, setRows] = useState(null);
  const [error, setError] = useState("");
  async function refresh() {
    try {
      const data = await getJson(`${NF}/cache_stats`);
      const stats = data && typeof data === "object" && !Array.isArray(data) ? data : {};
      setRows(Object.keys(stats).sort().map((flow) => ({ flow, ...stats[flow] })));
      setError("");
    } catch (err) {
      setError(String(err.message || err));
    }
  }
  useEffect(() => {
    refresh();
  }, []);
  return (
    <>
      {error ? <p className="field-error pad">{error}</p> : null}
      <div className="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Flow</th>
              <th>Interface</th>
              <th className="num">Destinations</th>
              <th className="num">Sources</th>
              <th className="num">Pkts</th>
            </tr>
          </thead>
          <tbody>
            {(rows ?? []).map((row) => (
              <tr key={row.flow}>
                <td className="mono">{row.flow}</td>
                <td>{row.if ?? ""}</td>
                <td className="num">{row.DstIPaddresses ?? ""}</td>
                <td className="num">{row.SrcIPaddresses ?? ""}</td>
                <td className="num">{row.Pkts ?? ""}</td>
              </tr>
            ))}
            {rows && !rows.length ? (
              <tr>
                <td colSpan={5} className="empty">
                  No NetFlow cache: capture is not running on any interface.
                </td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <div className="lobby-netflow-foot">
        <button type="button" className="btn" onClick={refresh}>
          <RefreshCw size={15} /> Refresh
        </button>
      </div>
    </>
  );
}

// ---------------------------------------------------------------- Insight

const PERIODS = [
  ["2h", 7200, 30, "Last 2 hours, 30 second average"],
  ["8h", 28800, 300, "Last 8 hours, 5 minute average"],
  ["24h", 86400, 300, "Last 24 hours, 5 minute average"],
  ["7d", 604800, 3600, "7 days, 1 hour average"],
  ["14d", 1209600, 3600, "14 days, 1 hour average"],
  ["30d", 2592000, 86400, "30 days, 24 hour average"],
  ["60d", 5184000, 86400, "60 days, 24 hour average"],
  ["90d", 7776000, 86400, "90 days, 24 hour average"],
  ["182d", 15724800, 86400, "182 days, 24 hour average"],
  ["1y", 31536000, 86400, "Last year, 24 hour average"],
];

/** networkinsight.volt get_time_select(): the start rounds down to the hour. */
function timeSelect(period) {
  const [, duration, resolution] = PERIODS.find(([id]) => id === period);
  const now = Math.round(Date.now() / 1000);
  return { resolution, from: Math.floor((now - duration) / 3600) * 3600, to: now };
}

/** The 62 UTC days the Details and Export tabs offer, newest first. */
function dayOptions() {
  const now = new Date();
  const begin = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate(), 0, 0, 0, 0);
  const end = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate(), 23, 59, 59, 0);
  return Array.from({ length: 62 }, (_, i) => {
    const from = (begin - 86400000 * i) / 1000;
    return { from, to: Math.trunc((end - 86400000 * i) / 1000), label: new Date(from * 1000).toISOString().slice(0, 10) };
  });
}

const withFilter = (url, fields, values) => `${url}?${new URLSearchParams({ filter_field: fields, filter_value: values })}`;

/** The volt's totals formatting: two decimals and K/M/G steps of 1024 (bytes) or 1000 (packets). */
function totalFormat(value, base) {
  if (!value) return "";
  const types = ["", "K", "M", "G", "T", "P", "E", "Z", "Y"];
  const index = Math.floor(Math.log(value) / Math.log(base));
  return `${(value / base ** index).toFixed(2)} ${types[index]}`;
}
const byteFormat = (value) => si(Number(value) || 0, "B", 1024);

function InsightPage() {
  const [enabled, setEnabled] = useState(null);
  const [interfaces, setInterfaces] = useState({});
  const [metadata, setMetadata] = useState(null);
  const [tab, setTab] = useState("totals");
  const [detail, setDetail] = useState(null);

  useEffect(() => {
    (async () => {
      const state = await getJson(`${NF}/is_enabled`).catch(() => ({}));
      if (String(state?.local) !== "1") {
        setEnabled(false);
        setTab("info");
        return;
      }
      // The volt fills the interface pickers first, then starts the charts and fetches the aggregators.
      setInterfaces((await getJson(`${NI}/get_interfaces`).catch(() => ({}))) ?? {});
      setEnabled(true);
      setMetadata((await getJson(`${NI}/get_metadata`).catch(() => ({}))) ?? {});
    })();
  }, []);

  const tabs = [...(enabled === false ? [["info", "Info"]] : []), ["totals", "Totals"], ["details", "Details"], ["export", "Export"]];
  const showDetail = (query) => {
    setDetail({ ...query, nonce: Date.now() });
    setTab("details");
  };
  return (
    <section className="panel">
      <Tabs tabs={tabs} tab={tab} setTab={setTab} />
      {enabled === null ? <p className="faint pad">Loading…</p> : null}
      {tab === "info" ? (
        <div className="notice lobby-netflow-warn" role="alert">
          <TriangleAlert size={18} />
          <div>
            Local data collection is not enabled at the moment, please configure netflow first
            <p>
              <a href={`#${toRoute("/ui/diagnostics/netflow")}`}>Go to netflow configuration</a>
            </p>
          </div>
        </div>
      ) : null}
      {enabled && tab === "totals" ? <Totals interfaces={interfaces} onDetail={showDetail} /> : null}
      {enabled === false && tab !== "info" ? <p className="faint pad">Local data collection is not enabled, so there is nothing to show.</p> : null}
      {enabled && tab === "details" ? <Details interfaces={interfaces} preset={detail} /> : null}
      {enabled && tab === "export" ? <Export metadata={metadata} /> : null}
    </section>
  );
}

function Totals({ interfaces, onDetail }) {
  const [period, setPeriod] = useState("2h");
  const devices = Object.keys(interfaces);
  const [device, setDevice] = useState(devices[0] ?? "");
  const [reverse, setReverse] = useState(false);
  const [series, setSeries] = useState({ in: [], out: [] });
  const [ports, setPorts] = useState([]);
  const [sources, setSources] = useState([]);
  const [totals, setTotals] = useState({});
  const [stamp, setStamp] = useState(0);

  // Interface totals: only the period drives them.
  useEffect(() => {
    const { from, to, resolution } = timeSelect(period);
    getJson(`${NI}/timeserie/FlowInterfaceTotals/bps/${from}/${to}/${resolution}/if,direction`)
      .then((data) => {
        const list = Array.isArray(data) ? data : [];
        const names = [...new Set(list.map((item) => item.interface ?? "-"))];
        const pick = (direction) =>
          list
            .filter((item) => item.direction === direction)
            .map((item) => ({
              key: `${item.key}`,
              label: item.interface ?? "-",
              slot: names.indexOf(item.interface ?? "-"),
              values: item.values.map(([x, y]) => [x, Math.trunc(y)]),
            }));
        setSeries({ in: pick("in"), out: pick("out") });
      })
      .catch(() => setSeries({ in: [], out: [] }));
  }, [period, stamp]);

  // Top ports, top sources and the totals table follow the period and interface.
  useEffect(() => {
    if (!device) return;
    const { from, to } = timeSelect(period);
    const time = `${from}/${to}`;
    getJson(withFilter(`${NI}/top/FlowDstPortTotals/${time}/dst_port,protocol/octets/25/`, "if", device))
      .then((data) => setPorts(Array.isArray(data) ? data : []))
      .catch(() => setPorts([]));
    (async () => {
      const data = await getJson(withFilter(`${NI}/top/FlowSourceAddrTotals/${time}/src_addr/octets/25/`, "if", device)).catch(() => []);
      const rows = Array.isArray(data) ? data : [];
      if (reverse) {
        const query = new URLSearchParams();
        rows.filter((row) => row.src_addr !== "").forEach((row) => query.append("address[]", row.src_addr));
        const names = await getJson(`/api/diagnostics/dns/reverse_lookup?${query}`).catch(() => ({}));
        rows.forEach((row) => {
          if (names?.[row.src_addr] !== undefined) row.hostname = names[row.src_addr];
        });
      }
      setSources(rows);
    })();
    for (const [measure, base] of [["octets", 1024], ["packets", 1000]]) {
      getJson(withFilter(`${NI}/top/FlowInterfaceTotals/${time}/direction/${measure}/25/`, "if", device))
        .then((data) => {
          let total = 0;
          const row = { in: "", out: "", total: "" };
          for (const item of Array.isArray(data) ? data : []) {
            row[item.direction === "in" ? "in" : "out"] = totalFormat(item.total, base);
            total += item.total;
          }
          row.total = totalFormat(total, base);
          setTotals((current) => ({ ...current, [measure]: row }));
        })
        .catch(() => {});
    }
  }, [period, device, reverse, stamp]);

  const portRows = ports.map((item) => ({ label: String(item.label ?? item.dst_port ?? ""), value: item.total, item }));
  const sourceRows = sources.map((item) => ({ label: item.hostname ?? (item.src_addr !== "" ? item.src_addr : "(other)"), value: item.total, item }));
  return (
    <>
      <div className="lobby-netflow-controls">
        <label className="inline-field">
          Period
          <select value={period} onChange={(event) => setPeriod(event.target.value)}>
            {PERIODS.map(([id, , , label]) => (
              <option key={id} value={id}>
                {label}
              </option>
            ))}
          </select>
        </label>
        <button type="button" className="btn small" onClick={() => setStamp(Date.now())}>
          <RefreshCw size={14} /> Refresh
        </button>
      </div>
      <h3 className="lobby-netflow-heading">Interface totals (bits/sec)</h3>
      <div className="chart-grid">
        <TimeSeriesChart title="IN" series={series.in} format={(v) => si(v)} height={180} empty="No flow data for this period." />
        <TimeSeriesChart title="OUT" series={series.out} format={(v) => si(v)} height={180} empty="No flow data for this period." />
      </div>
      <h3 className="lobby-netflow-heading">Top usage ports / sources (bytes)</h3>
      <div className="lobby-netflow-controls">
        <label className="inline-field">
          Interface
          <select value={device} onChange={(event) => setDevice(event.target.value)}>
            {devices.map((key) => (
              <option key={key} value={key}>
                {interfaces[key]}
              </option>
            ))}
          </select>
        </label>
        <label className="inline-switch">
          <Switch checked={reverse} onChange={setReverse} label="Reverse lookup" /> Reverse lookup
        </label>
      </div>
      <div className={reverse ? "lobby-netflow-pies wide" : "lobby-netflow-pies"}>
        <Donut
          title="Top ports"
          rows={portRows}
          onPick={(row) => row.item.dst_port !== "" && onDetail({ device, port: String(row.item.dst_port), src: "", dst: "" })}
        />
        <Donut title="Top sources" rows={sourceRows} onPick={(row) => row.item.src_addr !== "" && onDetail({ device, port: "", src: row.item.src_addr, dst: "" })} />
      </div>
      <p className="faint small pad">Click on a slice for details.</p>
      <div className="table-wrap lobby-netflow-totals">
        <table>
          <thead>
            <tr>
              <th />
              <th className="num">In</th>
              <th className="num">Out</th>
              <th className="num">Total</th>
            </tr>
          </thead>
          <tbody>
            {[["packets", "Packets"], ["octets", "Bytes"]].map(([measure, label]) => (
              <tr key={measure}>
                <td>{label}</td>
                <td className="num">{totals[measure]?.in}</td>
                <td className="num">{totals[measure]?.out}</td>
                <td className="num">{totals[measure]?.total}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}

/** A donut of shares with a legend; a slice or legend row opens Details. */
function Donut({ title, rows, onPick }) {
  const [hover, setHover] = useState(null);
  const total = rows.reduce((sum, row) => sum + (Number(row.value) || 0), 0);
  const radius = 70;
  const inner = radius * 0.35;
  let angle = -Math.PI / 2;
  const arcs = rows.map((row, index) => {
    const share = total ? (Number(row.value) || 0) / total : 0;
    const start = angle;
    angle += share * Math.PI * 2;
    const end = angle;
    const large = end - start > Math.PI ? 1 : 0;
    const point = (r, a) => `${(radius + r * Math.cos(a)).toFixed(2)} ${(radius + r * Math.sin(a)).toFixed(2)}`;
    const path =
      share >= 0.9999
        ? `M ${point(radius, 0)} A ${radius} ${radius} 0 1 1 ${point(radius, Math.PI)} A ${radius} ${radius} 0 1 1 ${point(radius, 0)} M ${point(inner, 0)} A ${inner} ${inner} 0 1 0 ${point(inner, Math.PI)} A ${inner} ${inner} 0 1 0 ${point(inner, 0)} Z`
        : `M ${point(radius, start)} A ${radius} ${radius} 0 ${large} 1 ${point(radius, end)} L ${point(inner, end)} A ${inner} ${inner} 0 ${large} 0 ${point(inner, start)} Z`;
    return { row, index, share, path };
  });
  return (
    <figure className="lobby-netflow-donut">
      <figcaption>{title}</figcaption>
      {rows.length ? (
        <div className="lobby-netflow-donut-body">
          <svg viewBox={`0 0 ${radius * 2} ${radius * 2}`} role="img" aria-label={title}>
            {arcs.map(({ row, index, path, share }) => (
              <path
                key={`${row.label}-${index}`}
                d={path}
                fill={slotColor(index)}
                fillRule="evenodd"
                opacity={hover === null || hover === index ? 1 : 0.45}
                onPointerEnter={() => setHover(index)}
                onPointerLeave={() => setHover(null)}
                onClick={() => onPick(row)}
              >
                <title>{`${row.label}: ${byteFormat(row.value)} (${(share * 100).toFixed(1)}%)`}</title>
              </path>
            ))}
          </svg>
          <ul className="lobby-netflow-legend">
            {arcs.map(({ row, index, share }) => (
              <li key={`${row.label}-${index}`} className={hover === index ? "on" : ""} onPointerEnter={() => setHover(index)} onPointerLeave={() => setHover(null)}>
                <button type="button" onClick={() => onPick(row)}>
                  <i style={{ background: slotColor(index) }} />
                  <span>{row.label}</span>
                  <span className="num faint">
                    {si(Number(row.value) || 0, "B", 1000)} · {(share * 100).toFixed(0)}%
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      ) : (
        <p className="faint">No data for this period.</p>
      )}
    </figure>
  );
}

function Details({ interfaces, preset }) {
  const days = useMemo(dayOptions, []);
  const devices = Object.keys(interfaces);
  const [from, setFrom] = useState(0);
  const [to, setTo] = useState(0);
  const [device, setDevice] = useState(preset?.device ?? devices[0] ?? "");
  const [port, setPort] = useState(preset?.port ?? "");
  const [dst, setDst] = useState(preset?.dst ?? "");
  const [src, setSrc] = useState(preset?.src ?? "");
  const [rows, setRows] = useState(null);

  async function search() {
    const fields = [];
    const values = [];
    for (const [field, value] of [["if", device], ["service_port", port], ["src_addr", src], ["dst_addr", dst]]) {
      if (value !== "") {
        fields.push(field);
        values.push(value);
      }
    }
    const time = `${days[from].from}/${days[to].to}`;
    const data = await getJson(withFilter(`${NI}/top/FlowSourceAddrDetails/${time}/service_port,protocol,if,src_addr,dst_addr/octets/100/`, fields.join(","), values.join(","))).catch(() => []);
    setRows(Array.isArray(data) ? data : []);
  }
  // A pie click on Totals opens this tab with its selection and queries at once.
  useEffect(() => {
    if (preset) search();
  }, [preset?.nonce]);

  const grand = (rows ?? []).reduce((sum, row) => sum + row.total, 0);
  const onEnter = (event) => event.key === "Enter" && search();
  return (
    <>
      <div className="lobby-netflow-controls">
        <label className="inline-field">
          Date from
          <select value={from} onChange={(event) => {
            const next = Number(event.target.value);
            setFrom(next);
            if (to > next) setTo(next);
          }}>
            {days.map((day, index) => (
              <option key={day.from} value={index}>
                {day.label}
              </option>
            ))}
          </select>
        </label>
        <label className="inline-field">
          Date to
          <select value={to} onChange={(event) => setTo(Number(event.target.value))}>
            {days.map((day, index) => (
              <option key={day.to} value={index}>
                {day.label}
              </option>
            ))}
          </select>
        </label>
        <label className="inline-field">
          Interface
          <select value={device} onChange={(event) => setDevice(event.target.value)}>
            {devices.map((key) => (
              <option key={key} value={key}>
                {interfaces[key]}
              </option>
            ))}
          </select>
        </label>
        <label className="inline-field">
          (dst) Port
          <input className="lobby-netflow-port" value={port} onChange={(event) => setPort(event.target.value)} onKeyDown={onEnter} />
        </label>
        <label className="inline-field">
          (dst) Address
          <input value={dst} onChange={(event) => setDst(event.target.value)} onKeyDown={onEnter} />
        </label>
        <label className="inline-field">
          (src) Address
          <input value={src} onChange={(event) => setSrc(event.target.value)} onKeyDown={onEnter} />
        </label>
        <button type="button" className="btn" onClick={search} aria-label="Refresh details">
          <RefreshCw size={15} />
        </button>
      </div>
      <div className="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Service</th>
              <th>Source</th>
              <th>Destination</th>
              <th className="num">Bytes</th>
              <th>Last seen</th>
              <th>%</th>
            </tr>
          </thead>
          <tbody>
            {(rows ?? []).map((row, index) => {
              const share = grand ? (row.total / grand) * 100 : 0;
              return (
                <tr key={index}>
                  <td>{row.label}</td>
                  <td className="mono">{row.src_addr}</td>
                  <td className="mono">{row.dst_addr}</td>
                  <td className="num">{byteFormat(row.total)}</td>
                  <td>{row.last_seen_str}</td>
                  <td>
                    <span className="lobby-netflow-share">
                      <span style={{ width: `${Math.trunc(share)}%` }} />
                      <em>{share.toFixed(2)} %</em>
                    </span>
                  </td>
                </tr>
              );
            })}
            {rows && !rows.length ? (
              <tr>
                <td colSpan={6} className="empty">
                  No flows match this selection.
                </td>
              </tr>
            ) : null}
            {!rows ? (
              <tr>
                <td colSpan={6} className="empty">
                  Pick a day range and press refresh.
                </td>
              </tr>
            ) : null}
          </tbody>
          <tfoot>
            <tr>
              <td colSpan={3}>Total (selection)</td>
              <td className="num">{rows ? byteFormat(grand) : ""}</td>
              <td colSpan={2} />
            </tr>
          </tfoot>
        </table>
      </div>
    </>
  );
}

function Export({ metadata }) {
  const days = useMemo(dayOptions, []);
  const collections = Object.entries(metadata?.aggregators ?? {});
  const [collection, setCollection] = useState(collections[0]?.[0] ?? "");
  const resolutions = (metadata?.aggregators?.[collection]?.resolutions ?? []).map(String);
  const [resolution, setResolution] = useState("");
  const [from, setFrom] = useState(0);
  const [to, setTo] = useState(0);
  useEffect(() => {
    if (!collection && collections.length) setCollection(collections[0][0]);
  }, [collections.length]);
  useEffect(() => setResolution(resolutions[0] ?? ""), [collection, resolutions.join(",")]);

  const url = `${NI}/export/${collection}/${days[from].from}/${days[to].to}/${resolution}`;
  return (
    <div className="table-wrap">
      <table className="lobby-netflow-export">
        <thead>
          <tr>
            <th>Attribute</th>
            <th>Value</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <td>Collection</td>
            <td>
              <select value={collection} onChange={(event) => setCollection(event.target.value)}>
                {collections.map(([name]) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
              </select>
            </td>
          </tr>
          <tr>
            <td>Resolution (seconds)</td>
            <td>
              <select value={resolution} onChange={(event) => setResolution(event.target.value)}>
                {resolutions.map((item) => (
                  <option key={item} value={item}>
                    {item}
                  </option>
                ))}
              </select>
            </td>
          </tr>
          <tr>
            <td>From date</td>
            <td>
              <select value={from} onChange={(event) => setFrom(Number(event.target.value))}>
                {days.map((day, index) => (
                  <option key={day.from} value={index}>
                    {day.label}
                  </option>
                ))}
              </select>
            </td>
          </tr>
          <tr>
            <td>To date</td>
            <td>
              <select value={to} onChange={(event) => setTo(Number(event.target.value))}>
                {days.map((day, index) => (
                  <option key={day.to} value={index}>
                    {day.label}
                  </option>
                ))}
              </select>
            </td>
          </tr>
          <tr>
            <td />
            <td>
              <button type="button" className="btn small" disabled={!collection || !resolution} onClick={() => (window.location.href = url)}>
                <Download size={14} /> Export
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  );
}

export const pages = {
  "/ui/diagnostics/netflow": { feature: null, parts: [{ type: "lobbyNetflow" }] },
  "/ui/diagnostics/networkinsight": { feature: null, parts: [{ type: "lobbyInsight" }] },
};

export const parts = {
  lobbyNetflow: NetflowPage,
  lobbyInsight: InsightPage,
};
