// Lobby: Dashboard, ported from the 26.7 widget dashboard (opnsense_widget_manager.js
// and www/js/widgets/*.js). The widget list and the layout come from
// GET /api/core/dashboard/get_dashboard; Save posts the gridstack-shaped layout
// ({ options, widgets: [{ id, x, y, w, h, widget }], layouts }) to save_widgets,
// so a layout saved here is the one PHP shows, and the other way round.
// Every widget reads the same endpoints, at the same tick, as its PHP module.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Check, LoaderCircle, Pencil, Plus, RotateCcw, Settings2, X, Minus, ExternalLink, GripVertical, RefreshCw, Play, Square, Lock, LockOpen, Plug } from "lucide-react";
import { getJson, postJson } from "../../lib/api.js";
import { Modal, SampleTag, useToast } from "../../components/ui.jsx";
import { TimeSeriesChart, bits, slotColor } from "../../components/charts.jsx";
import { isFixture, pageList } from "../../lib/meta.js";
import { toRoute } from "../../lib/router.js";
import { ConfirmPower } from "./power.jsx";
import { License } from "./license.jsx";
import { PasswordPage } from "./password.jsx";
import { HealthPage, TrafficPage } from "./reporting.jsx";

// ---------------------------------------------------------------- small helpers

const href = (url) => (url ? `#${toRoute(url)}` : undefined);
const num = (value) => Number.parseInt(value, 10) || 0;

/** BaseWidget._formatBytes. */
export function formatBytes(value, decimals = 2) {
  if (!Number.isFinite(value) || value === 0) return "";
  const k = 1000;
  const sizes = ["B", "KB", "MB", "GB", "TB", "PB"];
  const i = Math.floor(Math.log(value) / Math.log(k));
  return `${Number.parseFloat((value / k ** i).toFixed(decimals))} ${sizes[i]}`;
}

/** Run `fn` now and every `seconds` while the page is visible (BaseWidget tickTimeout). */
function useTick(fn, seconds, deps = []) {
  const saved = useRef(fn);
  saved.current = fn;
  useEffect(() => {
    let alive = true;
    const run = () => alive && Promise.resolve(saved.current()).catch(() => {});
    run();
    const timer = setInterval(() => document.visibilityState === "visible" && run(), seconds * 1000);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  }, [seconds, ...deps]);
}

/** BaseWidget.openEventSource: an EventSource with PHP's retry limit of 5. */
function useEventSource(url, onMessage, events = []) {
  const saved = useRef(onMessage);
  saved.current = onMessage;
  const [state, setState] = useState("connecting");
  useEffect(() => {
    if (!url) return undefined;
    let source = null;
    let retries = 0;
    let closed = false;
    const open = () => {
      source = new EventSource(url);
      source.onopen = () => {
        retries = 0;
        setState("open");
      };
      const handler = (event) => saved.current(event);
      source.onmessage = handler;
      for (const name of events) source.addEventListener(name, handler);
      source.onerror = () => {
        if (closed) return;
        source.close();
        if (retries++ < 5) setTimeout(() => !closed && open(), 1000);
        else setState("failed");
      };
    };
    open();
    return () => {
      closed = true;
      source?.close();
    };
  }, [url]);
  return state;
}

function ErrorLine({ children, link }) {
  return <p className="lobby-widget-error">{link ? <a href={href(link)}>{children}</a> : children}</p>;
}

function Dot({ tone, title }) {
  return <span className={`lobby-dot ${tone}`} title={title} aria-label={title} role="img" />;
}

// ---------------------------------------------------------------- charts

/** BaseGaugeWidget: a half doughnut with a primary and secondary caption. */
function Gauge({ data, labels, primary, secondary, tooltip }) {
  const total = data.reduce((sum, value) => sum + Math.max(0, value), 0);
  const radius = 40;
  const arc = Math.PI * radius;
  let offset = 0;
  return (
    <figure className="lobby-gauge">
      <svg viewBox="0 0 100 56" role="img" aria-label={labels.map((label, index) => `${label}: ${tooltip ? tooltip(data[index]) : data[index]}`).join(", ")}>
        <path d="M10 50 A40 40 0 0 1 90 50" className="lobby-gauge-track" />
        {total > 0
          ? data.map((value, index) => {
              const length = (Math.max(0, value) / total) * arc;
              const piece = (
                <path
                  key={labels[index]}
                  d="M10 50 A40 40 0 0 1 90 50"
                  className="lobby-gauge-part"
                  style={{ stroke: index === data.length - 1 ? "transparent" : slotColor(index === 0 ? 1 : 0), strokeDasharray: `${length} ${arc}`, strokeDashoffset: -offset }}
                >
                  <title>{`${labels[index]}: ${tooltip ? tooltip(value) : value}`}</title>
                </path>
              );
              offset += length;
              return piece;
            })
          : null}
        <text x="50" y="44" textAnchor="middle" className="lobby-gauge-primary">
          {total > 0 ? primary(data) : "–"}
        </text>
      </svg>
      {total > 0 && secondary ? <figcaption>{secondary(data)}</figcaption> : null}
    </figure>
  );
}

const percentOfFirst = (data) => `${((data[0] / data.reduce((a, b) => a + b, 0)) * 100).toFixed(2)}%`;

/** A doughnut with a legend, for the interface statistics and firewall widgets. */
function Doughnut({ rows, empty, onPick }) {
  const total = rows.reduce((sum, row) => sum + row.value, 0);
  if (!rows.length || total === 0) return <p className="faint lobby-center">{empty}</p>;
  const radius = 30;
  const circumference = 2 * Math.PI * radius;
  let offset = 0;
  return (
    <div className="lobby-doughnut">
      <svg viewBox="0 0 80 80" role="img" aria-label={rows.map((row) => `${row.label}: ${row.value}`).join(", ")}>
        {rows.map((row, index) => {
          const length = (row.value / total) * circumference;
          const part = (
            <circle
              key={row.key ?? row.label}
              cx="40"
              cy="40"
              r={radius}
              className="lobby-doughnut-part"
              style={{ stroke: row.color ?? slotColor(index), strokeDasharray: `${length} ${circumference}`, strokeDashoffset: -offset, cursor: onPick ? "pointer" : undefined }}
              onClick={onPick ? () => onPick(row) : undefined}
            >
              <title>{`${row.label}: ${row.value.toLocaleString()}`}</title>
            </circle>
          );
          offset += length;
          return part;
        })}
      </svg>
      <ul className="lobby-legend">
        {[...rows]
          .sort((a, b) => b.value - a.value)
          .slice(0, 10)
          .map((row) => (
            <li key={row.key ?? row.label}>
              <span className="lobby-swatch" style={{ background: row.color ?? slotColor(rows.indexOf(row)) }} />
              {row.label}
            </li>
          ))}
      </ul>
    </div>
  );
}

/** Smoothie-style rolling line (CPU widget): the last minute, 0 to 100. */
function Spark({ values, label }) {
  const width = 300;
  const height = 50;
  const last = values.at(-1)?.[1];
  const now = values.at(-1)?.[0] ?? 0;
  const points = values
    .filter(([t]) => now - t <= 60000)
    .map(([t, v]) => `${(width - ((now - t) / 60000) * width).toFixed(1)},${(height - (Math.min(100, v) / 100) * height).toFixed(1)}`)
    .join(" ");
  return (
    <div className="lobby-spark">
      <b>{label}</b>
      <svg viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none" role="img" aria-label={`${label}: ${last ?? "–"}%`}>
        {[1, 2, 3].map((line) => (
          <line key={line} x1="0" x2={width} y1={(height / 4) * line} y2={(height / 4) * line} className="lobby-spark-grid" />
        ))}
        {points ? <polyline points={points} className="lobby-spark-line" /> : null}
      </svg>
      <span className="lobby-spark-value">{last == null ? "–" : `${last}%`}</span>
    </div>
  );
}

// ---------------------------------------------------------------- widgets

function Announcements({ t }) {
  const [items, setItems] = useState(null);
  useTick(async () => setItems((await getJson("/api/core/dashboard/product_info_feed"))?.items ?? []), 3600);
  if (items === null) return <p className="faint">…</p>;
  if (!items.length) return <ErrorLine>{t.no_feed}</ErrorLine>;
  return (
    <ul className="lobby-rows">
      {items.map((item) => (
        <li key={item.guid || item.link}>
          <strong className="lobby-accent">{item.title}</strong>
          <div>
            <small>
              <em>
                <a href={item.link} target="_blank" rel="noopener noreferrer" className="faint">
                  {item.pubDate}
                </a>
              </em>
            </small>
          </div>
          <div className="small">{new DOMParser().parseFromString(item.description, "text/html").body.textContent}</div>
        </li>
      ))}
    </ul>
  );
}

function SystemInformation({ t }) {
  const [info, setInfo] = useState(null);
  const [time, setTime] = useState({});
  useEffect(() => {
    getJson("/api/diagnostics/system/system_information").then(setInfo).catch(() => setInfo({}));
  }, []);
  useTick(async () => setTime(await getJson("/api/diagnostics/system/system_time")), 10);
  const rows = Object.entries(info ?? {}).map(([key, value]) => [
    t[key] ?? key,
    key === "updates" ? <a href={href("/ui/core/firmware#checkupdate")}>{value}</a> : Array.isArray(value) ? value.map((line) => <div key={line}>{line}</div>) : String(value),
  ]);
  rows.push([t.uptime, time.uptime], [t.loadavg, time.loadavg], [t.datetime, time.datetime], [t.config, time.config]);
  return (
    <dl className="lobby-kv">
      {rows.map(([label, value]) => (
        <div key={label}>
          <dt>{label}</dt>
          <dd>{value ?? ""}</dd>
        </div>
      ))}
    </dl>
  );
}

function Interfaces() {
  const [rows, setRows] = useState(null);
  useTick(async () => setRows((await getJson("/api/interfaces/overview/interfaces_info"))?.rows ?? []), 10);
  if (rows === null) return <p className="faint">…</p>;
  const shown = rows.filter((row) => row.config && row.enabled != false && !(row.config.virtual == "1"));
  return (
    <table className="lobby-table">
      <tbody>
        {shown.map((row) => (
          <tr key={row.identifier}>
            <td>
              <span className="lobby-inline">
                <Plug size={14} className={row.status === "up" ? "lobby-ok" : "lobby-bad"} aria-label={row.status} />
                <a href={href(`/ui/interfaces/overview`)}>
                  <b>{row.description}</b>
                </a>
              </span>
            </td>
            <td className="lobby-wide-only">{row.media ?? row.cell_mode ?? ""}</td>
            <td>
              <div>{row.addr4}</div>
              <div>{row.addr6}</div>
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

const CPU_GRAPHS = ["total", "intr", "user", "sys"];

function Cpu({ t, config }) {
  const [type, setType] = useState("");
  const [series, setSeries] = useState({ total: [], intr: [], user: [], sys: [] });
  useEffect(() => {
    getJson("/api/diagnostics/cpu_usage/getcputype").then((data) => setType(Array.isArray(data) ? data.join(" ") : String(data ?? ""))).catch(() => {});
  }, []);
  useEventSource("/api/diagnostics/cpu_usage/stream", (event) => {
    const data = JSON.parse(event.data);
    const now = Date.now();
    setSeries((current) => Object.fromEntries(CPU_GRAPHS.map((graph) => [graph, [...current[graph].filter(([at]) => now - at < 61000), [now, data[graph]]]])));
  });
  const graphs = config.graphs ?? ["total"];
  return (
    <div>
      <p className="lobby-center">{type}</p>
      <div className="lobby-sparks">
        {CPU_GRAPHS.filter((graph) => graphs.includes(graph)).map((graph) => (
          <Spark key={graph} label={t[graph]} values={series[graph]} />
        ))}
      </div>
    </div>
  );
}

function InterfaceStatistics({ t }) {
  const [data, setData] = useState(null);
  useTick(async () => setData((await getJson("/api/diagnostics/traffic/interface"))?.interfaces ?? {}), 10);
  if (data === null) return <p className="faint">…</p>;
  const entries = Object.entries(data);
  const chart = entries.map(([key, row], index) => ({ key, label: row.name, value: num(row["packets received"]) + num(row["packets transmitted"]), color: slotColor(index) }));
  return (
    <div>
      <Doughnut rows={chart} empty="" />
      <div className="lobby-scroll">
        <table className="lobby-table lobby-numbers">
          <thead>
            <tr>
              {[t.interface, t.bytesin, t.bytesout, t.packetsin, t.packetsout, t.errorsin, t.errorsout, t.collisions].map((head) => (
                <th key={head}>{head}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {entries.map(([key, row]) => (
              <tr key={key}>
                <td title={row.name}>
                  <a href={href(`/interfaces.php?if=${key}`)}>{row.name}</a>
                </td>
                <td>{formatBytes(num(row["bytes received"])) || "0"}</td>
                <td>{formatBytes(num(row["bytes transmitted"])) || "0"}</td>
                <td>{num(row["packets received"]).toLocaleString()}</td>
                <td>{num(row["packets transmitted"]).toLocaleString()}</td>
                <td>{num(row["input errors"]).toLocaleString()}</td>
                <td>{num(row["output errors"]).toLocaleString()}</td>
                <td>{num(row.collisions).toLocaleString()}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

const TRAFFIC_WINDOW = 50;

function Traffic({ t, config }) {
  const [names, setNames] = useState([]);
  const [samples, setSamples] = useState([]);
  const last = useRef(null);
  useEventSource("/api/diagnostics/traffic/stream/1", (event) => {
    const data = JSON.parse(event.data);
    const keys = Object.keys(data.interfaces ?? {});
    setNames((current) => (current.length === keys.length ? current : keys.map((key) => ({ key, label: data.interfaces[key].name || key }))));
    const previous = last.current;
    last.current = data.time;
    if (previous == null) return;
    const elapsed = data.time - previous || 1;
    const rates = Object.fromEntries(keys.map((key) => [key, { in: Math.round((data.interfaces[key].inbytes / elapsed) * 8), out: Math.round((data.interfaces[key].outbytes / elapsed) * 8) }]));
    setSamples((current) => [...current.slice(-(TRAFFIC_WINDOW - 1)), { t: Date.now(), rates }]);
  });
  const picked = config.interfaces ?? names.filter(({ key }) => key === "lan" || key === "wan").map(({ key }) => key);
  const series = (direction) =>
    names
      .map((name, slot) => ({ ...name, slot }))
      .filter((name) => picked.includes(name.key))
      .map((name) => ({ key: name.key, label: name.label, slot: name.slot, values: samples.map((sample) => [sample.t, sample.rates[name.key]?.[direction] ?? null]) }));
  return (
    <div className="lobby-traffic">
      <h3>{t.trafficin}</h3>
      <TimeSeriesChart series={series("in")} format={bits} height={170} />
      <h3>{t.trafficout}</h3>
      <TimeSeriesChart series={series("out")} format={bits} height={170} />
    </div>
  );
}

function Memory({ t }) {
  const [data, setData] = useState(null);
  useTick(async () => {
    const body = await getJson("/api/diagnostics/system/system_resources");
    if (body?.memory?.total !== undefined) {
      const used = num(body.memory.used_frmt);
      const arc = "arc" in body.memory ? num(body.memory.arc_frmt) : 0;
      const total = num(body.memory.total_frmt);
      setData([used - arc, arc, total - used]);
    }
  }, 60);
  return data ? (
    <Gauge
      data={data}
      labels={[t.used, t.arc, t.free]}
      tooltip={(value) => `${value} MB`}
      primary={(d) => `${((d[0] / (d[0] + d[1] + d[2])) * 100).toFixed(2)}%`}
      secondary={(d) => `${d[0]} / ${d[0] + d[1] + d[2]} MB`}
    />
  ) : (
    <p className="faint">…</p>
  );
}

/** Disk._convertToBytes (powers of 1000, as PHP keeps the df format). */
function toBytes(text) {
  const match = String(text ?? "").match(/^(\d+(?:\.\d+)?)([BKMGT])$/i);
  if (!match) return 0;
  return Number.parseFloat(match[1]) * { B: 1, K: 1e3, M: 1e6, G: 1e9, T: 1e12 }[match[2].toUpperCase()];
}

function Disk({ t, w }) {
  const [devices, setDevices] = useState(null);
  useTick(async () => {
    const body = await getJson("/api/diagnostics/system/system_disk");
    if (body?.devices !== undefined) setDevices(body.devices);
  }, 300);
  if (!devices) return <p className="faint">…</p>;
  const root = devices.find((device) => device.mountpoint === "/");
  if (num(w) >= 3) {
    const max = Math.max(1, ...devices.map((device) => toBytes(device.blocks)));
    return (
      <ul className="lobby-bars">
        {devices.map((device) => {
          const used = toBytes(device.used);
          const total = toBytes(device.blocks);
          return (
            <li key={device.mountpoint} title={`${device.mountpoint} [${device.type}]`}>
              <span className="lobby-bar-label">
                {device.mountpoint} <span className="faint">[{device.type}]</span>
              </span>
              <span className="lobby-bar-track">
                <span className="lobby-bar-used" style={{ width: `${(used / max) * 100}%` }} title={`${t.used}: ${formatBytes(used)}`} />
                <span className="lobby-bar-free" style={{ width: `${((total - used) / max) * 100}%` }} title={`${t.free}: ${formatBytes(total - used)}`} />
              </span>
            </li>
          );
        })}
      </ul>
    );
  }
  if (!root) return <p className="faint">…</p>;
  const used = toBytes(root.used);
  const free = toBytes(root.blocks) - used;
  return (
    <Gauge
      data={[used, free]}
      labels={[t.used, t.free]}
      tooltip={(value) => formatBytes(value)}
      primary={() => `${root.used_pct}%`}
      secondary={() => `${formatBytes(used)} / ${formatBytes(used + free)}`}
    />
  );
}

function SimpleGauge({ t, url, tick, read, unit }) {
  const [data, setData] = useState(null);
  useTick(async () => setData(read(await getJson(url))), tick);
  return data ? (
    <Gauge data={data} labels={[t.used, t.free]} primary={percentOfFirst} secondary={(d) => `(${Math.round(d[0])} / ${Math.round(d[0] + d[1])})${unit ?? ""}`} />
  ) : (
    <p className="faint">…</p>
  );
}

const FirewallStates = ({ t }) => <SimpleGauge t={t} url="/api/diagnostics/firewall/pf_states" tick={10} read={(d) => [num(d.current), num(d.limit) - num(d.current)]} />;
const Mbuf = ({ t }) => (
  <SimpleGauge t={t} url="/api/diagnostics/system/system_mbuf" tick={60} read={(d) => [num(d["mbuf-statistics"]["cluster-total"]), num(d["mbuf-statistics"]["cluster-max"]) - num(d["mbuf-statistics"]["cluster-total"])]} />
);
const Swap = ({ t }) => (
  <SimpleGauge
    t={t}
    url="/api/diagnostics/system/system_swap"
    tick={60}
    unit=" MB"
    read={(d) => {
      let total = 0;
      let used = 0;
      for (const device of d.swap ?? []) {
        total += num(device.total);
        used += num(device.used);
      }
      return [used / 1024, (total - used) / 1024];
    }}
  />
);

// Firewall: Classic10 indices like the PHP widget (red block, green pass, blue nat).
const ACTION_SLOT = { block: 7, pass: 2, rdr: 0, nat: 0, binat: 0 };

function Firewall({ t, config }) {
  const [names, setNames] = useState({});
  const [rows, setRows] = useState([]);
  const [counters, setCounters] = useState({});
  useEffect(() => {
    getJson("/api/diagnostics/interface/get_interface_names").then((data) => setNames(data && !Array.isArray(data) ? data : {})).catch(() => {});
  }, []);
  useEventSource("/api/diagnostics/firewall/stream_log", (event) => {
    if (!event.data) return;
    const data = JSON.parse(event.data);
    setRows((current) => [data, ...current].slice(0, 5));
    setCounters((current) => ({ ...current, [data.rid]: { count: data.counter, label: data.label ?? "", action: data.action, iface: data.interface } }));
  });
  const semantic = config.colorscheme === "semantic";
  const chart = Object.entries(counters).map(([rid, item], index) => ({
    key: rid,
    label: names[item.iface] ? `${item.label} (${names[item.iface]})` : item.label,
    value: item.count,
    color: semantic ? slotColor(ACTION_SLOT[item.action] ?? 4) : slotColor(index),
  }));
  const actionIcon = { pass: <Play size={13} className="lobby-ok" />, block: <Minus size={13} className="lobby-bad" />, rdr: <RefreshCw size={13} />, nat: <RefreshCw size={13} /> };
  return (
    <div className="lobby-firewall">
      <div>
        <b>{t.livelog}</b>
        <table className="lobby-table">
          <thead>
            <tr>
              {[t.action, t.time, t.interface, t.source, t.destination, t.port].map((head) => (
                <th key={head}>{head}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.__digest__ ?? `${row.__timestamp__}-${row.src}-${row.srcport}`}>
                <td>
                  <a href={href(`/ui/diagnostics/firewall/log`)} title={`${t.matchedrule}: @${row.rulenr}${row.label ? ` Label: ${row.label}` : ""}. ${t.click}`}>
                    {actionIcon[row.action] ?? row.action}
                  </a>
                </td>
                <td>{new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "numeric" }).format(new Date(row.__timestamp__))}</td>
                <td>{names[row.interface] ?? row.interface}</td>
                <td title={row.src}>{row.src}</td>
                <td title={row.dst}>{row.dst}</td>
                <td>{row.dstport ?? ""}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <b className="lobby-gap">{t.events}</b>
        <table className="lobby-table">
          <thead>
            <tr>
              <th>{t.label}</th>
              <th>{t.count}</th>
            </tr>
          </thead>
          <tbody>
            {Object.entries(counters)
              .sort((a, b) => b[1].count - a[1].count)
              .slice(0, 5)
              .map(([rid, item]) => (
                <tr key={rid}>
                  <td>
                    <a href={href(`/ui/diagnostics/firewall/log`)}>{item.label}</a>
                  </td>
                  <td>{item.count}</td>
                </tr>
              ))}
          </tbody>
        </table>
      </div>
      <Doughnut rows={chart} empty={`${t.nodata}...`} />
    </div>
  );
}

function Carp({ t }) {
  const [rows, setRows] = useState(null);
  useTick(async () => setRows((await getJson("/api/diagnostics/interface/get_vip_status"))?.rows ?? []), 10);
  if (rows === null) return <p className="faint">…</p>;
  if (!rows.length) return <ErrorLine link="/ui/interfaces/vip">{t.unconfigured}</ErrorLine>;
  const groups = {};
  for (const row of rows) {
    const key = `${row.interface}_${row.vhid}`;
    groups[key] ??= { primary: null, aliases: [] };
    if (row.mode === "carp") groups[key].primary = row;
    else groups[key].aliases.push(row);
  }
  return (
    <dl className="lobby-kv">
      {Object.entries(groups)
        .filter(([, group]) => group.primary)
        .map(([key, { primary, aliases }]) => (
          <div key={key}>
            <dt>
              <a href={href("/ui/interfaces/vip")}>
                {primary.interface} @ VHID {primary.vhid}
              </a>
            </dt>
            <dd>
              {[primary, ...aliases].map((vip) => (
                <div key={`${vip.subnet}-${vip.mode}`}>
                  <span className={vip.status === "MASTER" ? "lobby-pill ok" : "lobby-pill"} title={primary.vhid_txt}>
                    {vip.status_txt ?? vip.status}
                  </span>{" "}
                  {vip.subnet ?? ""} ({vip === primary ? t.carp : t.alias})
                </div>
              ))}
            </dd>
          </div>
        ))}
    </dl>
  );
}

// The widget's options and its first refresh both want the gateway list on
// load; the stock widget fetches it once, so concurrent callers share one request.
let gatewayRequest = null;
function searchGateways() {
  if (!gatewayRequest) {
    gatewayRequest = getJson("/api/routing/settings/search_gateway").finally(() => setTimeout(() => (gatewayRequest = null), 1000));
  }
  return gatewayRequest;
}

function Gateways({ t, config }) {
  const [rows, setRows] = useState(null);
  useTick(async () => setRows((await searchGateways())?.rows ?? []), 10);
  if (rows === null) return <p className="faint">…</p>;
  if (!rows.length) return <ErrorLine link="/ui/routing/configuration">{t.unconfigured}</ErrorLine>;
  const picked = config.gateways ?? rows.map((row) => row.uuid);
  return (
    <table className="lobby-table">
      <tbody>
        {rows
          .filter((row) => picked.includes(row.uuid))
          .map((row) => {
            const status = String(row.status ?? "").toLowerCase();
            const tone = status.includes("offline") ? "bad" : status !== "online" ? "warn" : "ok";
            return (
              <tr key={row.uuid}>
                <td>
                  <Dot tone={tone} title={row.status} /> <a href={href("/ui/routing/configuration")}>{row.name}</a> {row.defaultgw ? `(${t.active})` : ""}
                  <div className="lobby-address">{row.gateway}</div>
                </td>
                <td>
                  {row.delay === "~" ? null : (
                    <div>
                      <b>{t.rtt}</b>: {row.delay}
                    </div>
                  )}
                  {row.stddev === "~" ? null : (
                    <div>
                      <b>{t.rttd}</b>: {row.stddev}
                    </div>
                  )}
                  {row.loss === "~" ? null : (
                    <div>
                      <b>{t.loss}</b>: {row.loss}
                    </div>
                  )}
                </td>
              </tr>
            );
          })}
      </tbody>
    </table>
  );
}

function ThermalSensors({ t, config }) {
  const [rows, setRows] = useState(null);
  useTick(async () => {
    const data = await getJson("/api/diagnostics/system/system_temperature");
    setRows(Array.isArray(data) ? data : []);
  }, 10);
  if (rows === null) return <p className="faint">…</p>;
  if (!rows.length) return <ErrorLine>{t.unconfigured}</ErrorLine>;
  const picked = config.sensors ?? rows.map((row) => row.device);
  return (
    <div>
      <ul className="lobby-bars">
        {rows
          .filter((row) => picked.includes(row.device))
          .map((row) => (
            <li key={row.device} title={row.device}>
              <span className="lobby-bar-label">
                {row.type_translated} {row.device_seq}
              </span>
              <span className="lobby-bar-track">
                <span className="lobby-bar-used" style={{ width: `${Math.min(100, Number.parseFloat(row.temperature))}%` }} />
              </span>
              <span className="lobby-bar-value">{row.temperature} °C</span>
            </li>
          ))}
      </ul>
      <p className="faint small">{t.help}</p>
    </div>
  );
}

function Monit({ t }) {
  const [services, setServices] = useState(null);
  useTick(async () => {
    const data = await getJson("/api/monit/status/get/xml");
    const list = data?.status?.service;
    setServices(list ? (Array.isArray(list) ? list : [list]) : []);
  }, 10);
  if (services === null) return <p className="faint">…</p>;
  if (!services.length) return <ErrorLine link="/ui/monit">{t.unconfigured}</ErrorLine>;
  const types = [t.filesystem, t.directory, t.file, t.process, t.host, t.system, t.fifo, t.custom, t.network];
  return (
    <table className="lobby-table">
      <tbody>
        {services.map((service) => (
          <tr key={service.name}>
            <td>
              <Dot tone={service.status === "0" ? "ok" : "bad"} title={service.status === "0" ? t.ok : t.failed} /> <a href={href("/ui/monit/status")}>{service.name}</a>
            </td>
            <td>
              <b>{t.type}</b>: {types[num(service["@attributes"]?.type ?? service.type)] ?? ""}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

const SEVERITIES = ["Emergency", "Alert", "Critical", "Error", "Warning", "Notice", "Informational", "Debug"];

/** LiveLog._fetchSources: every Log Files menu entry under /ui/diagnostics/log/core/. */
function logSources() {
  const prefix = "/ui/diagnostics/log/core/";
  const sources = {};
  for (const page of pageList) {
    if (!page.url.startsWith(prefix)) continue;
    const scope = page.url.slice(prefix.length).split("/")[0];
    const parts = page.trail;
    sources[scope] = parts.length > 2 && parts.at(-2) === "Log Files" ? `${parts[0]}: ${parts.at(-1)}` : `${parts[0]}: ${parts.at(-2) ?? parts.at(-1)}`;
  }
  return sources;
}

function LiveLog({ t, config }) {
  const sources = useMemo(logSources, []);
  const source = config.source && sources[config.source] ? config.source : sources.system ? "system" : (Object.keys(sources)[0] ?? null);
  const lineCount = num(config.lineCount ?? 10) || 10;
  const severity = config.severity ?? "Notice";
  const filter = config.searchFilter ?? "";
  const severities = SEVERITIES.slice(0, SEVERITIES.indexOf(severity) + 1).join(",");
  const [lines, setLines] = useState([]);
  const [failed, setFailed] = useState(false);
  const url = source ? `/api/diagnostics/log/core/${source}/live?offset=${lineCount}&searchPhrase=${encodeURIComponent(filter)}&severity=${encodeURIComponent(severities)}` : null;
  useEffect(() => setLines([]), [url]);
  const state = useEventSource(
    url,
    (event) => {
      if (event.type !== "log" && event.type !== "message") return;
      try {
        const entry = JSON.parse(event.data);
        setLines((current) => [entry, ...current].slice(0, lineCount));
      } catch {
        setFailed(true);
      }
    },
    ["log", "keepalive"],
  );
  if (!source || failed || state === "failed") return <ErrorLine>{t.noaccess}</ErrorLine>;
  return (
    <div>
      <p className="lobby-center small">
        <b>{t.sourcelabel}:</b> {sources[source]} | <b>{t.thresholdlabel}:</b> {t[`severity${severity.toLowerCase()}`] ?? severity} | <b>{t.lineslabel}:</b> {lineCount}
        {filter ? (
          <>
            {" "}
            | <b>{t.filterlabel}:</b> {filter}
          </>
        ) : null}
      </p>
      <ul className="lobby-rows lobby-log">
        {lines.map((entry, index) => (
          <li key={`${entry.timestamp}-${index}`}>
            <span className="faint small">{[entry.timestamp, entry.severity, entry.process_name].filter((v) => v && v !== "null").join(" · ")} · </span>
            {entry.line}
          </li>
        ))}
      </ul>
    </div>
  );
}

function IpsecLeases({ t }) {
  const [state, setState] = useState(null);
  useTick(async () => {
    const status = await getJson("/api/ipsec/connections/is_enabled");
    if (!status?.enabled) return setState({ error: t.unconfigured });
    const data = await getJson("/api/ipsec/leases/pools");
    if (!data?.leases?.length) return setState({ error: t.noleases });
    const users = {};
    for (const lease of data.leases) {
      users[lease.user] ??= { addresses: [], online: false };
      users[lease.user].addresses.push(lease.address);
      if (lease.online) users[lease.user].online = true;
    }
    setState({ users });
  }, 4);
  if (state === null) return <p className="faint">…</p>;
  if (state.error) return <ErrorLine link="/ui/ipsec/connections">{state.error}</ErrorLine>;
  const users = Object.entries(state.users).sort(([a, x], [b, y]) => Number(y.online) - Number(x.online) || a.localeCompare(b));
  const online = users.filter(([, user]) => user.online).length;
  return (
    <div>
      <p className="lobby-center">
        {t.users}: {users.length} | {t.online}: {online} | {t.offline}: {users.length - online}
      </p>
      <table className="lobby-table">
        <tbody>
          {users.map(([name, user]) => (
            <tr key={name}>
              <td>
                <Dot tone={user.online ? "ok" : "bad"} title={user.online ? t.online : t.offline} /> {name}
              </td>
              <td>
                {user.addresses.map((address) => (
                  <div key={address}>{address}</div>
                ))}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function IpsecTunnels({ t }) {
  const [state, setState] = useState(null);
  const load = useCallback(async () => {
    const status = await getJson("/api/ipsec/connections/is_enabled");
    if (!status?.enabled) return setState({ error: t.unconfigured });
    const data = await getJson("/api/ipsec/sessions/search_phase1");
    if (!data?.rows?.length) return setState({ error: t.notunnels });
    setState({ rows: data.rows });
  }, [t]);
  useTick(load, 10);
  if (state === null) return <p className="faint">…</p>;
  if (state.error) return <ErrorLine link="/ui/ipsec/connections">{state.error}</ErrorLine>;
  const online = state.rows.filter((row) => row.connected).length;
  const act = async (row, action) => {
    await postJson(`/api/ipsec/sessions/${action}/${row.ikeid}`, { ikeid: row.ikeid });
    await load();
  };
  return (
    <div>
      <p className="lobby-center">
        {t.total}: {state.rows.length} | {t.online}: {online} | {t.offline}: {state.rows.length - online}
      </p>
      <table className="lobby-table">
        <tbody>
          {state.rows.map((row) => (
            <tr key={row.ikeid ?? row.name}>
              <td>
                <Dot tone={row.connected ? "ok" : "bad"} title={row.connected ? t.online : t.offline} /> <a href={href("/ui/ipsec/sessions")}>{row.phase1desc || t.notavailable}</a>
                <div className="small">
                  {row["local-addrs"] || t.notavailable} ↔ {row["remote-addrs"] || t.notavailable}
                </div>
              </td>
              <td className="small">
                {row["install-time"] ? `${t.installtime}: ${row["install-time"]}s` : t.nophase2connected}
                <div>
                  ↓ {row["bytes-in"] ? formatBytes(row["bytes-in"]) : t.notavailable} ↑ {row["bytes-out"] ? formatBytes(row["bytes-out"]) : t.notavailable}
                </div>
              </td>
              <td>
                <button type="button" className="icon" title={row.connected ? t.disconnect : t.connect} onClick={() => act(row, row.connected ? "disconnect" : "connect")}>
                  {row.connected ? <Square size={14} /> : <Play size={14} />}
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function Wireguard({ t }) {
  const [state, setState] = useState(null);
  useTick(async () => {
    const general = await getJson("/api/wireguard/general/get");
    if (general?.general?.enabled !== "1") return setState({ error: t.unconfigured });
    const data = await getJson("/api/wireguard/service/show");
    const peers = (data?.rows ?? []).filter((row) => row.type == "peer");
    if (!peers.length) return setState({ error: t.notunnels });
    setState({ peers });
  }, 10);
  if (state === null) return <p className="faint">…</p>;
  if (state.error) return <ErrorLine link="/ui/wireguard/general">{state.error}</ErrorLine>;
  return (
    <table className="lobby-table">
      <tbody>
        {state.peers.map((peer) => {
          const tone = peer["peer-status"] === "online" ? "ok" : peer["peer-status"] === "stale" ? "warn" : "bad";
          return (
            <tr key={`${peer.if}${peer["public-key"]}`}>
              <td>
                <Dot tone={tone} title={t[peer["peer-status"]] ?? t.offline} /> {peer.if} ({peer.ifname}) ↔ {peer.name}
                <div className="small">{peer["allowed-ips"] || t.notavailable}</div>
              </td>
              <td className="small">
                {peer["latest-handshake"] ? new Date(peer["latest-handshake"] * 1000).toLocaleString() : t.notavailable}
                <div>
                  ↓ {peer["transfer-rx"] ? formatBytes(peer["transfer-rx"]) : t.notavailable} ↑ {peer["transfer-tx"] ? formatBytes(peer["transfer-tx"]) : t.notavailable}
                </div>
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

function Services({ t }) {
  const [rows, setRows] = useState(null);
  const [busy, setBusy] = useState(null);
  const locked = useRef(false);
  const load = useCallback(async () => {
    const data = await getJson("/api/core/service/search");
    setRows([...(data?.rows ?? [])].sort((a, b) => String(a.description).localeCompare(String(b.description))));
  }, []);
  useTick(() => !locked.current && load(), 10);
  if (rows === null) return <p className="faint">…</p>;
  if (!rows.length) return <ErrorLine>{t.noservices}</ErrorLine>;
  const control = async (service, action) => {
    locked.current = true;
    setBusy(service.id);
    try {
      await postJson(`/api/core/service/${action}/${service.id}`, {});
      await load();
    } finally {
      setBusy(null);
      locked.current = false;
    }
  };
  return (
    <div className="lobby-services">
      {rows.map((service) => {
        const actions = service.locked ? ["restart"] : service.running ? ["restart", "stop"] : ["start"];
        const icon = { restart: RefreshCw, stop: Square, start: Play };
        return (
          <div key={service.id} className={service.running ? "lobby-service ok" : "lobby-service bad"} title={`${service.description} (${service.running ? t.running : t.stopped})`}>
            <span className="lobby-service-name">{service.description}</span>
            {actions.map((action) => {
              const Icon = icon[action];
              return (
                <button key={action} type="button" className="icon" title={t[action]} aria-label={`${t[action]} ${service.description}`} disabled={busy === service.id} onClick={() => control(service, action)}>
                  {busy === service.id ? <LoaderCircle size={13} className="spin" /> : <Icon size={13} />}
                </button>
              );
            })}
          </div>
        );
      })}
    </div>
  );
}

function OpenVPNClients({ t }) {
  const [servers, setServers] = useState(null);
  const load = useCallback(async () => {
    const sessions = await postJson("/api/openvpn/service/search_sessions", { type: ["server"] });
    const grouped = {};
    for (const session of sessions?.rows ?? []) {
      const server = (grouped[session.id] ??= { id: session.id, description: session.description, clients: [] });
      if (session.is_client) server.clients.push(session);
      else if (session.common_name || session.real_address) server.clients.push(session);
    }
    setServers(Object.values(grouped));
  }, []);
  useTick(load, 10);
  if (servers === null) return <p className="faint">…</p>;
  if (!servers.length) return <ErrorLine link="/ui/openvpn/instances">{t.noclients}</ErrorLine>;
  const kill = async (server, client) => {
    const params = { server_id: server.id, session_id: client.id ?? client.real_address };
    const data = await postJson("/api/openvpn/service/kill_session", params);
    if (data?.status === "not_found") await postJson("/api/openvpn/service/kill_session", params);
    await load();
  };
  return (
    <dl className="lobby-kv">
      {servers.map((server) => (
        <div key={server.id}>
          <dt>
            <a href={href("/ui/openvpn/status")}>
              {t.server} {server.description}
            </a>
            <div className="small faint">
              {t.clients}: {server.clients.length}
            </div>
          </dt>
          <dd>
            {server.clients.length
              ? server.clients.map((client) => (
                  <div key={`${client.common_name}-${client.real_address}`}>
                    <Dot tone={client.status === "failed" ? "bad" : "ok"} title={client.status} /> {client.common_name} <span className="faint small">{client.real_address}</span>{" "}
                    <button type="button" className="icon" title={t.kill} aria-label={t.kill} onClick={() => kill(server, client)}>
                      <X size={13} />
                    </button>
                  </div>
                ))
              : t.noclients}
          </dd>
        </div>
      ))}
    </dl>
  );
}

function OpenVPNServers({ t }) {
  const [rows, setRows] = useState(null);
  useTick(async () => setRows((await postJson("/api/openvpn/service/search_sessions", { type: ["client"] }))?.rows ?? []), 10);
  if (rows === null) return <p className="faint">…</p>;
  if (!rows.length) return <ErrorLine link="/ui/openvpn/instances">{t.noservers}</ErrorLine>;
  return (
    <table className="lobby-table">
      <tbody>
        {rows.map((server) => (
          <tr key={server.id}>
            <td>
              <Dot tone={!server.status ? "warn" : server.status === "connected" || server.status === "ok" ? "ok" : "bad"} title={server.status || t.stopped} />{" "}
              <a href={href("/ui/openvpn/status")}>{server.description || t.client}</a>
            </td>
            <td className="small">
              {server.real_address ?? ""} {server.virtual_address ? `(${server.virtual_address})` : ""}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Picture({ t }) {
  const [state, setState] = useState(null);
  useEffect(() => {
    getJson("/api/core/dashboard/picture").then(setState).catch(() => setState({ result: "failed" }));
  }, []);
  if (state === null) return <p className="faint">…</p>;
  if (state.result !== "ok") return <ErrorLine link="/system_general.php">{t.nopicture}</ErrorLine>;
  return <img className="lobby-picture" alt={t.title} src={`data:${state.mime};base64,${state.picture}`} onError={() => setState({ result: "failed" })} />;
}

function Certificates({ t, config }) {
  const [state, setState] = useState(null);
  useTick(async () => {
    const cas = (await getJson("/api/trust/ca/search"))?.rows ?? [];
    const certs = (await getJson("/api/trust/cert/search"))?.rows ?? [];
    setState({ cas, certs });
  }, 180);
  if (state === null) return <p className="faint">…</p>;
  if (!state.cas.length && !state.certs.length) return <ErrorLine>{t.noitems}</ErrorLine>;
  const hidden = config.hiddenItems ?? [];
  const items = [...state.cas.map((item) => ({ ...item, type: "ca" })), ...state.certs.map((item) => ({ ...item, type: "cert" }))]
    .filter((item) => !hidden.includes(item.uuid))
    .map((item) => {
      const validTo = new Date(num(item.valid_to) * 1000);
      const days = Math.max(0, Math.floor((validTo - new Date()) / 86400000));
      return { ...item, validTo, days };
    })
    .sort((a, b) => a.days - b.days);
  return (
    <ul className="lobby-rows">
      {items.map((item) => (
        <li key={`${item.type}-${item.uuid}`}>
          {item.days === 0 ? <LockOpen size={13} className="lobby-bad" aria-label={t.expired} /> : <Lock size={13} className={item.days < 14 ? "lobby-warn" : "lobby-ok"} aria-label={t.valid} />}{" "}
          <a href={href(`/ui/trust/${item.type}`)}>{item.descr}</a>
          {item.commonname ? <div className="small">{item.commonname}</div> : null}
          <div className="small faint">
            {item.days === 0 ? `${t.expiredon} ${item.validTo.toLocaleDateString()}` : `${t.expiresin} ${item.days} ${t.days}, ${item.validTo.toLocaleDateString()}`}
          </div>
        </li>
      ))}
    </ul>
  );
}

function Leases({ t, config, family }) {
  const [state, setState] = useState(null);
  const limit = num(config.leasesToShow ?? "2") || 2;
  useTick(async () => {
    if (family === "dnsmasq") {
      const settings = await getJson("/api/dnsmasq/settings/get");
      if (settings?.dnsmasq?.enable !== "1") return setState({ error: t.unconfigured, link: "/ui/dnsmasq/settings#general" });
      const leases = await postJson("/api/dnsmasq/leases/search", { current: 1, rowCount: Math.max(1, limit), sort: {}, searchPhrase: "" });
      const rows = leases?.rows ?? [];
      if (!rows.length) return setState({ error: t.noleases, link: "/ui/dnsmasq/leases" });
      return setState({ rows, total: leases.total ?? rows.length, max: 1000 });
    }
    const [v4, v6] = await Promise.all([getJson("/api/kea/dhcpv4/get"), getJson("/api/kea/dhcpv6/get")]);
    if (v4?.dhcpv4?.general?.enabled !== "1" && v6?.dhcpv6?.general?.enabled !== "1") return setState({ error: t.unconfigured, link: "/ui/kea/dhcp/v4#settings" });
    const body = { current: 1, rowCount: limit, sort: {}, searchPhrase: "" };
    const [l4, l6] = await Promise.all([postJson("/api/kea/leases4/search", body), postJson("/api/kea/leases6/search", body)]);
    const rows = [...(l4?.rows ?? []).map((row) => ({ ...row, family: "v4" })), ...(l6?.rows ?? []).map((row) => ({ ...row, family: "v6" }))].sort((a, b) => b.expire - a.expire).slice(0, limit);
    if (!rows.length) return setState({ error: t.noleases, link: "/ui/kea/dhcp/leases4" });
    setState({ rows });
  }, 10, [limit]);
  if (state === null) return <p className="faint">…</p>;
  if (state.error) return <ErrorLine link={state.link}>{state.error}</ErrorLine>;
  return (
    <div>
      {state.max ? (
        <p className="lobby-center small">
          {((state.total / state.max) * 100).toFixed(1)}% ({state.total} / {state.max} {t.leases})
        </p>
      ) : null}
      <table className="lobby-table">
        <tbody>
          {state.rows.map((row) => (
            <tr key={`${row.address}-${row.hwaddr}`}>
              <td title={row.hwaddr}>{row.hostname && row.hostname !== "*" ? row.hostname : t.notavailable}</td>
              <td>
                <a href={href(family === "dnsmasq" ? "/ui/dnsmasq/leases" : `/ui/kea/dhcp/leases${row.family === "v6" ? "6" : "4"}`)}>{row.address || t.notavailable}</a>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function Notes({ config }) {
  const note = config.note ?? "";
  return note ? <div className="lobby-note">{note}</div> : <p className="faint">…</p>;
}

// ---------------------------------------------------------------- registry

const leaseOptions = (t) => ({
  leasesToShow: { title: t.leasesselect, type: "select", options: ["2", "5", "10", "20"].map((value) => ({ value, label: value })), default: "2" },
});

/** id -> { body, options?(t) -> option spec like getWidgetOptions, w? } */
const WIDGETS = {
  announcements: { body: Announcements },
  systeminformation: { body: SystemInformation },
  interfaces: { body: Interfaces, sample: "/api/interfaces/overview/interfaces_info" },
  cpu: {
    body: Cpu,
    options: async (t) => ({ graphs: { title: t.graphs, type: "select_multiple", options: CPU_GRAPHS.map((value) => ({ value, label: t[value] })), default: ["total"] } }),
  },
  interfacestatistics: { body: InterfaceStatistics },
  traffic: {
    body: Traffic,
    options: async (t) => {
      const data = await getJson("/api/diagnostics/traffic/interface");
      const interfaces = Object.entries(data?.interfaces ?? {}).map(([key, row]) => ({ value: key, label: row.name }));
      return { interfaces: { title: t.interfaces, type: "select_multiple", options: interfaces, default: interfaces.filter(({ value }) => value === "lan" || value === "wan").map(({ value }) => value) } };
    },
  },
  memory: { body: Memory },
  disk: { body: Disk },
  firewall: {
    body: Firewall,
    options: async (t) => ({
      colorscheme: {
        title: t.colorscheme,
        type: "select",
        options: [
          { value: "contrast", label: t.contrast },
          { value: "semantic", label: t.semantic },
        ],
        default: "contrast",
      },
    }),
  },
  firewallstates: { body: FirewallStates },
  mbuf: { body: Mbuf },
  swap: { body: Swap },
  carp: { body: Carp },
  gateways: {
    body: Gateways,
    options: async (t) => {
      const rows = (await searchGateways())?.rows ?? [];
      return { gateways: { title: t.title, type: "select_multiple", options: rows.map(({ name, uuid }) => ({ value: uuid, label: name })), default: rows.map(({ uuid }) => uuid) } };
    },
  },
  thermalsensors: {
    body: ThermalSensors,
    options: async (t) => {
      const rows = await getJson("/api/diagnostics/system/system_temperature");
      const list = Array.isArray(rows) ? rows : [];
      return { sensors: { title: t.title, type: "select_multiple", options: list.map((row) => ({ value: row.device, label: `${row.type_translated} ${row.device_seq}` })), default: list.map((row) => row.device) } };
    },
  },
  monit: { body: Monit, sample: "/api/monit/status/get" },
  livelog: {
    body: LiveLog,
    options: async (t) => {
      const sources = logSources();
      const keys = Object.keys(sources);
      return {
        source: { title: t.source, type: "select", options: keys.length ? keys.map((value) => ({ value, label: sources[value] })) : [{ value: "", label: t.nosources }], default: sources.system ? "system" : (keys[0] ?? "") },
        severity: { title: t.severity, type: "select", options: SEVERITIES.map((value) => ({ value, label: t[`severity${value.toLowerCase()}`] ?? value })), default: "Notice" },
        lineCount: { title: t.linecount, type: "select", options: ["5", "10", "20", "50"].map((value) => ({ value, label: value })), default: "10" },
        searchFilter: { title: t.searchfilter, type: "text", placeholder: t.searchfilterplaceholder, default: "" },
      };
    },
  },
  ipsecleases: { body: IpsecLeases },
  ipsectunnels: { body: IpsecTunnels, sample: "/api/ipsec/sessions/search_phase1" },
  Wireguard: { body: Wireguard },
  services: { body: Services, sample: "/api/core/service/search" },
  openvpnclients: { body: OpenVPNClients, sample: "/api/openvpn/service/search_sessions" },
  openvpnservers: { body: OpenVPNServers, sample: "/api/openvpn/service/search_sessions" },
  picture: { body: Picture },
  certificates: {
    body: Certificates,
    options: async (t) => {
      const cas = (await getJson("/api/trust/ca/search"))?.rows ?? [];
      const certs = (await getJson("/api/trust/cert/search"))?.rows ?? [];
      return {
        hiddenItems: {
          title: t.hiddenitems,
          type: "select_multiple",
          options: [...cas.map((ca) => ({ value: ca.uuid, label: ca.descr })), ...certs.map((cert) => ({ value: cert.uuid, label: cert.commonname || cert.descr }))],
          default: [],
        },
      };
    },
  },
  dnsmasqleases: { sample: "/api/dnsmasq/leases/search", body: (props) => <Leases {...props} family="dnsmasq" />, options: async (t) => leaseOptions(t) },
  kealeases: { sample: "/api/kea/leases4/search", body: (props) => <Leases {...props} family="kea" />, options: async (t) => leaseOptions(t) },
  notes: { body: Notes, options: async (t) => ({ note: { title: t.title, type: "textarea", default: "" } }) },
};

// ---------------------------------------------------------------- layout

function useColumns(ref) {
  const [columns, setColumns] = useState(12);
  useEffect(() => {
    if (!ref.current) return undefined;
    // gridstack columnOpts breakpoints: up to 500px one column, up to 900px three.
    const observer = new ResizeObserver(([entry]) => {
      const width = entry.contentRect.width;
      setColumns(width <= 500 ? 1 : width <= 900 ? 3 : 12);
    });
    observer.observe(ref.current);
    return () => observer.disconnect();
  }, [ref]);
  return columns;
}

/** gridstack's column scaling from the 12-column layout. */
function placed(item, columns) {
  const x = num(item.x);
  const w = Math.max(1, num(item.w) || 1);
  if (columns === 12) return { col: x + 1, span: Math.min(w, 12 - Math.min(x, 11)) };
  if (columns === 1) return { col: 1, span: 1 };
  const span = Math.max(1, Math.min(3, Math.round((w * 3) / 12)));
  return { col: Math.min(Math.floor((x * 3) / 12), 3 - span) + 1, span };
}

/** Measures a widget's content so sizeToContent rows can be reserved. */
function Cell({ item, columns, children, onHeight }) {
  const ref = useRef(null);
  const [rows, setRows] = useState(20);
  useEffect(() => {
    if (!ref.current) return undefined;
    const observer = new ResizeObserver(([entry]) => {
      const height = Math.ceil(entry.borderBoxSize?.[0]?.blockSize ?? entry.contentRect.height);
      setRows(Math.max(4, Math.ceil(height / 6)));
      onHeight?.(height);
    });
    observer.observe(ref.current);
    return () => observer.disconnect();
  }, []);
  const { col, span } = placed(item, columns);
  return (
    <div className="lobby-cell" style={{ gridColumn: `${col} / span ${span}`, gridRowEnd: `span ${rows}` }}>
      <div ref={ref}>{children}</div>
    </div>
  );
}

/** BaseWidget.getWidgetConfig: stored values over the option defaults. */
function useOptionDefaults(id, translations, stored) {
  const [defaults, setDefaults] = useState({});
  useEffect(() => {
    const options = WIDGETS[id]?.options;
    if (!options) return;
    options(translations ?? {})
      .then((spec) => setDefaults(Object.fromEntries(Object.entries(spec).map(([key, value]) => [key, value.default]))))
      .catch(() => {});
  }, [id, translations]);
  return { ...defaults, ...(stored ?? {}) };
}

function WidgetFrame({ item, module, editing, onClose, onOptions, onResize, onDragStart, onDrop, dragging }) {
  const definition = WIDGETS[item.id];
  const t = module?.translations && !Array.isArray(module.translations) ? module.translations : {};
  const config = useOptionDefaults(item.id, t, item.widget);
  const Body = definition?.body;
  return (
    <section
      className={["lobby-widget", dragging ? "dragging" : "", editing ? "editing" : ""].join(" ")}
      aria-label={t.title ?? item.id}
      draggable={editing}
      onDragStart={onDragStart}
      onDragOver={(event) => editing && event.preventDefault()}
      onDrop={onDrop}
    >
      <header>
        {editing ? <GripVertical size={15} className="faint" aria-hidden="true" /> : null}
        <h2>{t.title ?? item.id}</h2>
        {definition?.sample && isFixture(definition.sample) ? <SampleTag /> : null}
        <div className="grow" />
        {module?.link && !editing ? (
          <a className="icon" href={href(module.link)} title={t.title} aria-label={`Open ${t.title ?? item.id}`}>
            <ExternalLink size={14} />
          </a>
        ) : null}
        {editing ? (
          <>
            <button type="button" className="icon" aria-label={`Narrower ${t.title ?? item.id}`} title="Narrower" onClick={() => onResize(-1)}>
              <Minus size={14} />
            </button>
            <button type="button" className="icon" aria-label={`Wider ${t.title ?? item.id}`} title="Wider" onClick={() => onResize(1)}>
              <Plus size={14} />
            </button>
            {definition?.options ? (
              <button type="button" className="icon" aria-label={`Options for ${t.title ?? item.id}`} title="Options" onClick={() => onOptions(config)}>
                <Settings2 size={14} />
              </button>
            ) : null}
            <button type="button" className="icon" aria-label={`Remove ${t.title ?? item.id}`} title="Remove" onClick={onClose}>
              <X size={14} />
            </button>
          </>
        ) : null}
      </header>
      <div className="lobby-widget-body">{Body ? <Body t={t} config={config} w={item.w} /> : <ErrorLine>Failed to load widget</ErrorLine>}</div>
    </section>
  );
}

function OptionsDialog({ id, module, current, onClose, onSave }) {
  const t = module?.translations && !Array.isArray(module.translations) ? module.translations : {};
  const [spec, setSpec] = useState(null);
  const [values, setValues] = useState(current);
  useEffect(() => {
    WIDGETS[id].options(t).then(setSpec);
  }, [id]);
  const set = (key, value) => setValues((old) => ({ ...old, [key]: value }));
  return (
    <Modal
      title={`${t.title ?? id}: Options`}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn primary" onClick={() => onSave(values)}>
            OK
          </button>
        </>
      }
    >
      {spec === null ? (
        <p className="faint">…</p>
      ) : (
        <div className="lobby-options">
          {Object.entries(spec).map(([key, option]) => (
            <label key={key} className="lobby-option">
              <span>{option.title}</span>
              {option.type === "select_multiple" ? (
                <select multiple value={values[key] ?? option.default ?? []} onChange={(event) => set(key, [...event.target.selectedOptions].map((o) => o.value))}>
                  {option.options.map((choice) => (
                    <option key={choice.value} value={choice.value}>
                      {choice.label}
                    </option>
                  ))}
                </select>
              ) : option.type === "select" ? (
                <select value={values[key] ?? option.default ?? ""} onChange={(event) => set(key, event.target.value)}>
                  {option.options.map((choice) => (
                    <option key={choice.value} value={choice.value}>
                      {choice.label}
                    </option>
                  ))}
                </select>
              ) : option.type === "textarea" ? (
                <textarea rows={8} value={values[key] ?? option.default ?? ""} onChange={(event) => set(key, event.target.value)} />
              ) : (
                <input type="text" placeholder={option.placeholder} value={values[key] ?? option.default ?? ""} onChange={(event) => set(key, event.target.value)} />
              )}
            </label>
          ))}
        </div>
      )}
    </Modal>
  );
}

export function LobbyDashboard() {
  const toast = useToast();
  const box = useRef(null);
  const columns = useColumns(box);
  const [state, setState] = useState(null);
  const [items, setItems] = useState([]);
  const [editing, setEditing] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState("");
  const [adding, setAdding] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [options, setOptions] = useState(null);
  const [dragged, setDragged] = useState(null);
  const heights = useRef({});

  const load = useCallback(async () => {
    const data = await getJson("/api/core/dashboard/get_dashboard");
    setState(data);
    setItems((data?.dashboard?.widgets ?? []).map((widget) => ({ ...widget })));
    setDirty(false);
  }, []);
  useEffect(() => {
    load().catch(() => setState({ modules: [], dashboard: { widgets: [] } }));
  }, [load]);

  const modules = useMemo(() => Object.fromEntries((state?.modules ?? []).map((module) => [module.id, module])), [state]);
  const ordered = useMemo(() => [...items].sort((a, b) => num(a.y) - num(b.y) || num(a.x) - num(b.x)), [items]);
  const missing = (state?.modules ?? []).filter((module) => !items.some((item) => item.id === module.id));

  const change = (next) => {
    setItems(next);
    setDirty(true);
  };

  async function save() {
    setSaving("busy");
    const widgets = ordered.map((item) => {
      const row = { id: item.id, x: num(item.x), y: num(item.y), w: Math.max(1, num(item.w) || 1), h: Math.ceil(heights.current[item.id] ?? num(item.h) ?? 1) };
      if (item.widget) row.widget = item.widget;
      return row;
    });
    const layouts = { ...(state?.dashboard?.layouts ?? {}) };
    layouts[columns] = Object.fromEntries(widgets.map(({ id, x, y, w, h }) => [id, { id, x, y, w, h }]));
    const payload = { options: state?.dashboard?.options ?? [], widgets, layouts };
    const data = await postJson("/api/core/dashboard/save_widgets", payload);
    if (data?.result === "saved") {
      setSaving("done");
      setDirty(false);
      setState((current) => ({ ...current, dashboard: payload }));
      setTimeout(() => {
        setSaving("");
        setEditing(false);
      }, 800);
    } else {
      setSaving("");
      toast(data?.errorMessage ?? (data?.status_msg === "privilege denied" ? "Your account can open this page but not change it." : "Failed to save widgets"), "bad");
    }
  }

  async function restore() {
    const data = await postJson("/api/core/dashboard/restore_defaults", {});
    setRestoring(false);
    if (data?.result === "failed" || data?.status === "failed") toast("Failed to restore default widgets", "bad");
    else await load();
  }

  function resize(id, step) {
    change(items.map((item) => (item.id === id ? { ...item, w: Math.max(1, Math.min(12 - num(item.x), (num(item.w) || 1) + step)) } : item)));
  }

  function swap(from, to) {
    if (!from || from === to) return;
    const a = items.find((item) => item.id === from);
    const b = items.find((item) => item.id === to);
    if (!a || !b) return;
    change(items.map((item) => (item.id === from ? { ...item, x: b.x, y: b.y } : item.id === to ? { ...item, x: a.x, y: a.y } : item)));
  }

  function add(id) {
    const bottom = Math.max(0, ...items.map((item) => num(item.y) + 1));
    change([...items, { id, x: 0, y: bottom, w: 2 }]);
    setAdding(false);
  }

  if (state === null) return <section className="panel"><p className="faint">…</p></section>;

  return (
    <div className="lobby-dashboard">
      <div className="lobby-dash-tools">
        <div className="grow" />
        {dirty || saving ? (
          <button type="button" className="btn primary" onClick={save} disabled={saving === "busy"}>
            {saving === "busy" ? <LoaderCircle size={15} className="spin" /> : saving === "done" ? <Check size={15} /> : null} Save
          </button>
        ) : null}
        {editing ? (
          <>
            <button type="button" className="btn" onClick={() => setAdding(true)} disabled={!missing.length} title="Add Widget">
              <Plus size={15} /> Add Widget
            </button>
            <button type="button" className="btn" onClick={() => setRestoring(true)} title="Restore default layout">
              <RotateCcw size={15} /> Restore default layout
            </button>
          </>
        ) : null}
        <button type="button" className={editing ? "btn primary" : "btn"} aria-pressed={editing} onClick={() => setEditing(!editing)} title="Edit Dashboard">
          <Pencil size={15} /> Edit Dashboard
        </button>
      </div>
      <div ref={box} className={`lobby-grid cols-${columns}`}>
        {ordered.map((item) => (
          <Cell key={item.id} item={item} columns={columns} onHeight={(height) => (heights.current[item.id] = height)}>
            <WidgetFrame
              item={item}
              module={modules[item.id]}
              editing={editing}
              dragging={dragged === item.id}
              onClose={() => change(items.filter((other) => other.id !== item.id))}
              onResize={(step) => resize(item.id, step)}
              onOptions={(config) => setOptions({ id: item.id, config })}
              onDragStart={(event) => {
                setDragged(item.id);
                event.dataTransfer.effectAllowed = "move";
              }}
              onDrop={(event) => {
                event.preventDefault();
                swap(dragged, item.id);
                setDragged(null);
              }}
            />
          </Cell>
        ))}
      </div>
      {!items.length ? <p className="faint">No widgets on this dashboard. Use Edit Dashboard, then Add Widget.</p> : null}
      {adding ? (
        <Modal title="Add Widget" onClose={() => setAdding(false)}>
          <ul className="lobby-pick">
            {missing
              .map((module) => ({ id: module.id, title: (!Array.isArray(module.translations) && module.translations?.title) || module.id }))
              .sort((a, b) => a.title.localeCompare(b.title))
              .map((module) => (
                <li key={module.id}>
                  <button type="button" className="btn wide" onClick={() => add(module.id)}>
                    {module.title}
                  </button>
                </li>
              ))}
          </ul>
        </Modal>
      ) : null}
      {restoring ? (
        <Modal
          title="Restore default layout"
          onClose={() => setRestoring(false)}
          footer={
            <>
              <button type="button" className="btn" onClick={() => setRestoring(false)}>
                Cancel
              </button>
              <button type="button" className="btn primary" onClick={restore}>
                OK
              </button>
            </>
          }
        >
          <p>Are you sure you want to restore the default widget layout?</p>
        </Modal>
      ) : null}
      {options ? (
        <OptionsDialog
          id={options.id}
          module={modules[options.id]}
          current={options.config}
          onClose={() => setOptions(null)}
          onSave={(values) => {
            change(items.map((item) => (item.id === options.id ? { ...item, widget: { ...(item.widget ?? {}), ...values } } : item)));
            setOptions(null);
          }}
        />
      ) : null}
    </div>
  );
}

// ---------------------------------------------------------------- registration

export const pages = {
  "/ui/core/dashboard": { feature: null, parts: ["lobbyDashboard"] },
  "/ui/core/license": { feature: null, parts: ["lobbyLicense"] },
  "/system_usermanager_passwordmg.php": { feature: null, parts: ["lobbyPassword"] },
  "/ui/core/reboot": { feature: null, parts: [{ type: "lobbyPower", action: "reboot" }] },
  "/ui/core/halt": { feature: null, parts: [{ type: "lobbyPower", action: "halt" }] },
  "/ui/diagnostics/systemhealth": { feature: null, parts: ["lobbyHealth"] },
  "/ui/diagnostics/traffic": { feature: null, parts: ["lobbyTraffic"] },
};

export const parts = {
  lobbyDashboard: LobbyDashboard,
  lobbyLicense: License,
  lobbyPassword: PasswordPage,
  lobbyPower: ConfirmPower,
  lobbyHealth: HealthPage,
  lobbyTraffic: TrafficPage,
};
